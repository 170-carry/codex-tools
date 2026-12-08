use super::{native_status, oauth, quota, store, AntigravityState};
use futures_util::{stream, StreamExt};
use serde_json::Value;
use tauri::{AppHandle, State};

#[tauri::command]
pub async fn antigravity_refresh_quota(
    app: AppHandle,
    state: State<'_, AntigravityState>,
    force: bool,
) -> Result<Value, String> {
    let accounts = {
        let _guard = state.operations.lock().await;
        store::read(&app)?
            .accounts
            .into_iter()
            .filter(|account| {
                force
                    || account.quota.as_ref().map_or(true, |q| {
                        crate::utils::now_unix_seconds() - q.updated_at >= 300
                    })
            })
            .collect::<Vec<_>>()
    };
    if accounts.is_empty() {
        let _guard = state.operations.lock().await;
        let mut data = store::read(&app)?;
        if let Ok(Some(probe)) = native_status::read().await {
            native_status::apply(&mut data, probe);
        }
        return data.summary();
    }
    let client = &state.client;
    let results = stream::iter(accounts)
        .map(|account| async move {
            let original_refresh_token = account.credentials.token.refresh_token.clone();
            let mut credentials = account.credentials;
            let result = async {
                if credentials.expires_at()? <= crate::utils::now_unix_seconds() + 60 {
                    credentials = oauth::refresh(client, &credentials).await?;
                }
                quota::fetch(client, &credentials.token.access_token).await
            }
            .await;
            (account.id, original_refresh_token, credentials, result)
        })
        .buffer_unordered(3)
        .collect::<Vec<_>>()
        .await;
    let _guard = state.operations.lock().await;
    let mut data = store::read(&app)?;
    for (id, refresh, credentials, result) in results {
        if let Some(account) = data
            .accounts
            .iter_mut()
            .find(|a| a.id == id && a.credentials.token.refresh_token == refresh)
        {
            account.credentials = credentials;
            match result {
                Ok(quota) => {
                    account.quota = Some(quota);
                    account.quota_error = None;
                }
                Err(error) => {
                    if let Some(kind) = error.auth_kind {
                        account.quota = None;
                        account.native_auth = Some(native_status::AuthStatus {
                            kind,
                            message: Some(error.message.clone()),
                            checked_at: crate::utils::now_unix_seconds(),
                        });
                    }
                    account.quota_error = Some(error.message);
                }
            }
        }
    }
    if let Ok(Some(probe)) = native_status::read().await {
        native_status::apply(&mut data, probe);
    }
    store::save(&app, &data)?;
    data.summary()
}
