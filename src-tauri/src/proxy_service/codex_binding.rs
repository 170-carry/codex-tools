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
        profile_files::bind_codex_to_api_proxy(base_url, api_key, &catalog)?;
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

/// HTTP and WebSocket Responses both arrive here before key policy and usage
/// accounting. Keep other keys and explicit non-standard tiers independent.
pub(super) async fn apply_fast_mode(
    context: &ProxyContext,
    key: &ApiProxyKey,
    payload: &mut Value,
) {
    let _guard = context.storage.store_lock.lock().await;
    if let Ok(Some((binding, config))) = profile_files::bound_proxy_config() {
        apply_bound_tier(key, &binding, profile_files::fast_mode(&config), payload);
    }
}

fn apply_bound_tier(key: &ApiProxyKey, binding: &str, mode: Option<bool>, payload: &mut Value) {
    if key.key != binding
        || !matches!(
            payload["service_tier"].as_str(),
            Some("default" | "priority")
        )
    {
        return;
    }
    if let Some(enabled) = mode {
        payload["service_tier"] = json!(if enabled { "priority" } else { "default" });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fast_mode_changes_the_next_http_and_websocket_turn_in_both_directions() {
        let mut key = ApiProxyKey {
            key: "bound".into(),
            ..Default::default()
        };
        for enabled in [true, false] {
            let stale = if enabled { "default" } else { "priority" };
            let (http, _) = normalize_openai_responses_request(json!({
                "model":"gpt-6.3-astra","input":"test","service_tier":stale
            }))
            .unwrap();
            let ws = normalize_responses_websocket_create(json!({
                "type":"response.create", "model":"gpt-6.3-astra","input":"test","service_tier":stale
            }).to_string().as_bytes()).unwrap();
            for mut payload in [http, ws] {
                let original = payload.clone();
                apply_bound_tier(&key, "other", Some(enabled), &mut payload);
                assert_eq!(payload, original);
                apply_bound_tier(&key, "bound", None, &mut payload);
                assert_eq!(payload, original);
                apply_bound_tier(&key, "bound", Some(enabled), &mut payload);
                let wire = payload_for_upstream(&payload);
                assert_eq!(
                    wire.get("service_tier").and_then(Value::as_str),
                    enabled.then_some("priority")
                );
                let metadata = api_proxy_usage_metadata(&key, "/v1/responses", &payload);
                assert_eq!(
                    metadata.service_tier.as_deref(),
                    Some(if enabled { "fast" } else { "default" })
                );
                key.allowed_service_tiers = vec![if enabled { "default" } else { "fast" }.into()];
                assert!(ensure_api_proxy_key_allows_payload(&key, &payload).is_err());
                key.allowed_service_tiers.clear();
            }
        }
        for tier in ["auto", "flex"] {
            let mut request = json!({"service_tier":tier});
            apply_bound_tier(&key, "bound", Some(true), &mut request);
            assert_eq!(request["service_tier"], tier);
        }
    }
}
