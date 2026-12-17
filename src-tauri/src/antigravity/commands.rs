use super::{desktop, keychain, native_status, oauth, store, AntigravityState};
use serde_json::{json, Value};
use tauri::{AppHandle, State};

#[tauri::command]
pub async fn antigravity_list_accounts(
    app: AppHandle,
    state: State<'_, AntigravityState>,
) -> Result<Value, String> {
    let _guard = state.operations.lock().await;
    let mut data = store::read(&app)?;
    if let Ok(Some(probe)) = native_status::read().await {
        native_status::apply(&mut data, probe);
    }
    data.summary()
}

#[tauri::command]
pub async fn antigravity_prepare_oauth(
    state: State<'_, AntigravityState>,
) -> Result<Value, String> {
    let mut pending = state.pending.lock().await;
    if let Some(previous) = pending.take() {
        previous.cancel();
    }
    let (login, url) = oauth::prepare().await?;
    let response = json!({"sessionId": login.id, "url": url});
    *pending = Some(login);
    Ok(response)
}

#[tauri::command]
pub async fn antigravity_cancel_oauth(
    state: State<'_, AntigravityState>,
    session_id: String,
) -> Result<(), String> {
    let mut pending = state.pending.lock().await;
    if pending.as_ref().is_some_and(|login| login.id == session_id) {
        pending.take().unwrap().cancel();
    }
    Ok(())
}

#[tauri::command]
pub async fn antigravity_complete_oauth(
    app: AppHandle,
    state: State<'_, AntigravityState>,
    session_id: String,
    label: Option<String>,
) -> Result<Value, String> {
    let mut login = state
        .pending
        .lock()
        .await
        .as_ref()
        .filter(|p| p.id == session_id)
        .cloned()
        .ok_or("请先生成 Antigravity 授权链接")?;
    let result = login.complete(&state.client).await;
    if result.is_ok() {
        crate::restore_main_window(&app);
    }
    let mut pending = state.pending.lock().await;
    if pending.as_ref().is_some_and(|p| p.id == session_id) {
        pending.take().unwrap().cancel();
    } else {
        return Err("Antigravity 授权已取消".into());
    }
    let credentials = result?;
    let _guard = state.operations.lock().await;
    let mut data = store::read(&app)?;
    data.upsert(credentials, label);
    store::save(&app, &data)?;
    data.summary()
}

#[tauri::command]
pub async fn antigravity_import_current(
    app: AppHandle,
    state: State<'_, AntigravityState>,
    label: Option<String>,
) -> Result<Value, String> {
    let _guard = state.operations.lock().await;
    let mut credentials = tauri::async_runtime::spawn_blocking(keychain::read)
        .await
        .map_err(|e| e.to_string())??
        .ok_or("请先在 Antigravity 桌面 App 登录，或使用浏览器授权添加账号")?;
    if credentials.expires_at()? <= crate::utils::now_unix_seconds() + 60 {
        credentials = oauth::refresh(&state.client, &credentials).await?;
    }
    if credentials.id_token_email.is_empty() {
        credentials.id_token_email =
            oauth::user_email(&state.client, &credentials.token.access_token).await?;
    }
    let mut data = store::read(&app)?;
    let id = data.upsert(credentials, label);
    data.current_id = Some(id.clone());
    data.record_active(&id);
    store::save(&app, &data)?;
    data.summary()
}

#[tauri::command]
pub async fn antigravity_switch_account(
    app: AppHandle,
    state: State<'_, AntigravityState>,
    account_id: String,
) -> Result<Value, String> {
    let _guard = state.operations.lock().await;
    let mut data = store::read(&app)?;
    let index = data
        .accounts
        .iter()
        .position(|a| a.id == account_id)
        .ok_or("Antigravity 账号不存在")?;
    let account = &mut data.accounts[index];
    if account.credentials.expires_at()? <= crate::utils::now_unix_seconds() + 60 {
        account.credentials = oauth::refresh(&state.client, &account.credentials).await?;
        store::save(&app, &data)?;
    }
    let credentials = data.accounts[index].credentials.clone();
    let backup = crate::app_paths::app_data_dir(&app)?
        .join("antigravity-backups")
        .join(format!("{}.json", uuid::Uuid::new_v4()));
    tauri::async_runtime::spawn_blocking(move || desktop::switch(&credentials, &backup))
        .await
        .map_err(|e| e.to_string())??;
    data.accounts[index].native_auth =
        Some(native_status::wait_for(&data.accounts[index].credentials.id_token_email).await);
    data.current_id = Some(account_id.clone());
    data.record_active(&account_id);
    store::save(&app, &data)?;
    data.summary()
}

#[tauri::command]
pub async fn antigravity_delete_account(
    app: AppHandle,
    state: State<'_, AntigravityState>,
    account_id: String,
) -> Result<Value, String> {
    let _guard = state.operations.lock().await;
    let mut data = store::read(&app)?;
    data.accounts.retain(|a| a.id != account_id);
    if data.current_id.as_ref() == Some(&account_id) {
        data.current_id = None;
    }
    store::save(&app, &data)?;
    data.summary()
}
