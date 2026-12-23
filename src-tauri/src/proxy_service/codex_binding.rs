//! Sync only on binding, startup, or policy changes, never on status polling.
use super::*;

/// The active Codex profile owns the tier. Never copy it into shared account settings.
pub(crate) async fn codex_fast_mode_internal(
    state: &AppState,
    enabled: Option<bool>,
) -> Result<Option<bool>, String> {
    let _guard = state.store_lock.lock().await;
    let Some((binding, mut config)) = profile_files::bound_proxy_config()? else {
        return Ok(None);
    };
    if let Some(enabled) = enabled {
        let runtime = state.api_proxy.lock().await;
        let handle = runtime.as_ref().ok_or("请先启动本机 API 反代")?;
        let keys = handle.api_keys.read().map_err(|e| e.to_string())?;
        let key = keys
            .iter()
            .find(|key| key.enabled && key.key == binding)
            .ok_or("当前绑定的反代 Key 已失效")?;
        let tier = if enabled { "fast" } else { "default" };
        if !key.allowed_service_tiers.is_empty()
            && !key.allowed_service_tiers.iter().any(|v| v == tier)
        {
            return Err(format!("当前反代 Key 未允许服务等级 {tier}"));
        }
        profile_files::set_fast_mode(&mut config, enabled)?;
    }
    Ok(Some(profile_files::fast_mode(&config).unwrap_or(false)))
}

pub(crate) async fn bind_codex_to_api_proxy_internal(
    app: &AppHandle,
    state: &AppState,
) -> Result<ApiProxyStatus, String> {
    let status = get_api_proxy_status_internal(app, state).await?;
    let base_url = status
        .agy_base_url
        .as_deref()
        .or(status.base_url.as_deref())
        .ok_or_else(|| "请先启动 API 反代，再绑定 Codex App/CLI。".to_string())?;
    let api_key = status
        .api_key
        .as_deref()
        .ok_or_else(|| "请先生成 API 反代 API Key，再绑定 Codex App/CLI。".to_string())?;

    let storage = app_proxy_storage_context(app, state)?;
    {
        let _guard = storage.store_lock.lock().await;
        let settings =
            load_store_from_path(&account_store_path_from_data_dir(&storage.data_dir))?.settings;
        let key = load_api_proxy_key_store_from_path(&api_proxy_keys_path(&storage)?)?
            .keys
            .into_iter()
            .find(|key| key.enabled && key.key == api_key)
            .ok_or_else(|| "当前反代 API Key 已失效，请重新生成后绑定。".to_string())?;
        let catalog =
            codex_catalog::catalog_for_key(&settings, &key, status.agy_base_url.is_some());
        profile_files::bind_codex_to_api_proxy(
            base_url,
            api_key,
            &catalog,
            key.default_reasoning_effort.as_deref(),
        )?;
    }
    get_api_proxy_status_internal(app, state).await
}

pub(crate) async fn sync_bound_codex_catalog(storage: &ProxyStorageContext) -> Result<(), String> {
    // Account switching and policy writes use this same lock. Read and write
    // the binding without yielding so a stale sync cannot undo a switch.
    let _guard = storage.store_lock.lock().await;
    let Some(api_key) = profile_files::bound_proxy_key()? else {
        return Ok(());
    };
    let settings =
        load_store_from_path(&account_store_path_from_data_dir(&storage.data_dir))?.settings;
    let keys = load_api_proxy_key_store_from_path(&api_proxy_keys_path(storage)?)?.keys;
    let key = keys
        .into_iter()
        .find(|key| key.key == api_key)
        .unwrap_or_else(|| ApiProxyKey {
            enabled: false,
            ..ApiProxyKey::default()
        });
    let agy_bound = agy::saved_base_url(&storage.data_dir)
        .and_then(|url| profile_files::codex_proxy_binding_state(Some(&url)).ok())
        .is_some_and(|binding| binding.bound);
    let catalog = codex_catalog::catalog_for_key(&settings, &key, agy_bound);
    profile_files::sync_proxy_catalog(&catalog)
}

#[cfg(feature = "desktop")]
pub(crate) async fn sync_bound_codex_catalog_internal(
    app: &AppHandle,
    state: &AppState,
) -> Result<(), String> {
    sync_bound_codex_catalog(&app_proxy_storage_context(app, state)?).await
}
