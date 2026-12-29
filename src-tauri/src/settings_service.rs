use tauri::AppHandle;
use tauri_plugin_autostart::ManagerExt as _;

use crate::cli;
use crate::models::normalize_api_proxy_sequential_five_hour_limit_percent;
use crate::models::AccountSourceKind;
use crate::models::AppSettings;
use crate::models::AppSettingsPatch;
use crate::models::StoredAccount;
use crate::proxy_service::sanitize_api_proxy_disabled_models_for_settings;
use crate::state::AppState;
use crate::store::load_store;
use crate::store::save_store;

/// 读取应用设置（前端设置页使用）。
pub(crate) async fn get_app_settings_internal(
    app: &AppHandle,
    state: &AppState,
) -> Result<AppSettings, String> {
    let _guard = state.store_lock.lock().await;
    let mut store = load_store(app)?;
    if store
        .settings
        .codex_launch_path
        .as_deref()
        .is_some_and(should_discard_codex_launch_path)
    {
        store.settings.codex_launch_path = None;
        save_store(app, &store)?;
    }
    let warmup_ids = sanitize_chatgpt_account_ids(
        store.settings.auto_account_warmup_account_ids.clone(),
        &store.accounts,
    );
    if warmup_ids != store.settings.auto_account_warmup_account_ids {
        store.settings.auto_account_warmup_account_ids = warmup_ids;
        save_store(app, &store)?;
    }
    Ok(store.settings)
}

/// 更新应用设置并持久化：
/// - 存储到 `accounts.json.settings`
/// - 若涉及开机启动开关，立即同步到系统。
pub(crate) async fn update_app_settings_internal(
    app: &AppHandle,
    state: &AppState,
    patch: AppSettingsPatch,
) -> Result<AppSettings, String> {
    let mut launch_at_startup_to_apply = None;
    let models_changed = patch.api_proxy_disabled_models.is_some();
    let mut previous_launch_at_startup = None;
    let settings = {
        let _guard = state.store_lock.lock().await;
        let mut store = load_store(app)?;

        if let Some(value) = patch.launch_at_startup {
            previous_launch_at_startup = Some(store.settings.launch_at_startup);
            store.settings.launch_at_startup = value;
            launch_at_startup_to_apply = Some(value);
        }
        if let Some(value) = patch.tray_usage_display_mode {
            store.settings.tray_usage_display_mode = value;
        }
        if let Some(value) = patch.macos_tray_proxy_pool {
            store.settings.macos_tray_proxy_pool = value;
        }
        if let Some(value) = patch.tray_usage_title_show_window_labels {
            store.settings.tray_usage_title_show_window_labels = value;
        }
        if let Some(value) = patch.macos_tray_text_icon_style {
            store.settings.macos_tray_text_icon_style = value;
        }
        if let Some(value) = patch.windows_tray_icon_style {
            store.settings.windows_tray_icon_style = value;
        }
        if let Some(value) = patch.tray_quota_icon_visible {
            store.settings.tray_quota_icon_visible = value;
        }
        if let Some(value) = patch.macos_tray_logo_ring_show_percentage {
            store.settings.macos_tray_logo_ring_show_percentage = value;
        }
        if let Some(value) = patch.windows_taskbar_widget_placement {
            store.settings.windows_taskbar_widget_placement = value;
        }
        if let Some(value) = patch.windows_quota_onboarding_completed {
            store.settings.windows_quota_onboarding_completed = value;
        }
        if let Some(value) = patch.macos_quota_onboarding_completed {
            store.settings.macos_quota_onboarding_completed = value;
        }
        if let Some(value) = patch.preserve_local_projects {
            store.settings.preserve_local_projects = value;
        }
        if let Some(value) = patch.launch_codex_after_switch {
            store.settings.launch_codex_after_switch = value;
        }
        if let Some(value) = patch.smart_switch_include_api {
            store.settings.smart_switch_include_api = value;
        }
        if let Some(value) = patch.launch_codex_as_admin {
            store.settings.launch_codex_as_admin = value;
        }
        if let Some(value) = patch.codex_launch_path {
            store.settings.codex_launch_path = normalize_codex_launch_path_for_storage(value)?;
        }
        if let Some(value) = patch.sync_opencode_openai_auth {
            store.settings.sync_opencode_openai_auth = value;
        }
        if let Some(value) = patch.restart_opencode_desktop_on_switch {
            store.settings.restart_opencode_desktop_on_switch = value;
        }
        if let Some(value) = patch.restart_editors_on_switch {
            store.settings.restart_editors_on_switch = value;
        }
        if let Some(value) = patch.restart_editor_targets {
            store.settings.restart_editor_targets = value;
        }
        if let Some(value) = patch.auto_start_api_proxy {
            store.settings.auto_start_api_proxy = value;
        }
        if let Some(value) = patch.api_proxy_port {
            store.settings.api_proxy_port = value;
        }
        if let Some(value) = patch.api_proxy_load_balance_mode {
            store.settings.api_proxy_load_balance_mode = value;
        }
        if let Some(order) = patch.account_order {
            let mut keys = Vec::new();
            for key in order {
                if !keys.contains(&key)
                    && store
                        .accounts
                        .iter()
                        .any(|account| account.account_key() == key)
                {
                    keys.push(key);
                }
            }
            store.settings.account_order = keys;
        }
        if let Some(value) = patch.api_proxy_sequential_five_hour_limit_percent {
            store.settings.api_proxy_sequential_five_hour_limit_percent =
                normalize_api_proxy_sequential_five_hour_limit_percent(value);
        }
        if let Some(value) = patch.api_proxy_disabled_models {
            store.settings.api_proxy_disabled_models =
                sanitize_api_proxy_disabled_models_for_settings(value);
        }
        if let Some(mut detection) = patch.model_detection {
            if detection.interval_hours == 0 || !(1..=100).contains(&detection.min_confidence) {
                return Err("检测周期和置信度必须有效".into());
            }
            detection.account_ids =
                sanitize_chatgpt_account_ids(detection.account_ids, &store.accounts);
            store.settings.model_detection = detection;
        }
        if let Some(model) = patch.account_warmup_model {
            store.settings.account_warmup_model = model;
        }
        if let Some(value) = patch.auto_account_warmup_enabled {
            store.settings.auto_account_warmup_enabled = value;
        }
        if let Some(value) = patch.auto_account_warmup_schedule_enabled {
            store.settings.auto_account_warmup_schedule_enabled = value;
        }
        if let Some(value) = patch.auto_account_warmup_start_minute {
            store.settings.auto_account_warmup_start_minute = value;
        }
        if let Some(value) = patch.auto_account_warmup_end_minute {
            store.settings.auto_account_warmup_end_minute = value;
        }
        if store.settings.auto_account_warmup_start_minute >= 1440
            || store.settings.auto_account_warmup_end_minute >= 1440
            || (store.settings.auto_account_warmup_schedule_enabled
                && store.settings.auto_account_warmup_start_minute
                    == store.settings.auto_account_warmup_end_minute)
        {
            return Err("预热时段必须为有效时间，且开始与结束时间不能相同".to_string());
        }
        if let Some(value) = patch.auto_account_warmup_account_ids {
            store.settings.auto_account_warmup_account_ids =
                sanitize_chatgpt_account_ids(value, &store.accounts);
        }
        if let Some(value) = patch.codex_analytics_weekly_budget_usd {
            store.settings.codex_analytics_weekly_budget_usd = normalize_weekly_budget(value);
        }
        if let Some(value) = patch.remote_servers {
            store.settings.remote_servers = value;
        }
        if let Some(value) = patch.locale {
            store.settings.locale = value;
        }
        if let Some(value) = patch.skipped_update_version {
            store.settings.skipped_update_version = value;
        }

        let settings = store.settings.clone();
        save_store(app, &store)?;
        settings
    };

    if let Some(value) = launch_at_startup_to_apply {
        if let Err(error) = set_system_autostart(app, value) {
            let _guard = state.store_lock.lock().await;
            let mut store = load_store(app)?;
            store.settings.launch_at_startup = previous_launch_at_startup.unwrap_or(!value);
            save_store(app, &store)?;
            return Err(error);
        }
    }

    if models_changed {
        crate::proxy_service::sync_bound_codex_catalog_internal(app, state).await?;
    }
    Ok(settings)
}

fn sanitize_chatgpt_account_ids(
    account_ids: Vec<String>,
    accounts: &[StoredAccount],
) -> Vec<String> {
    let mut sanitized = Vec::new();
    for account_id in account_ids {
        let Some(account) = accounts.iter().find(|account| {
            account.id == account_id && matches!(account.source_kind, AccountSourceKind::Chatgpt)
        }) else {
            continue;
        };
        if sanitized.iter().any(|existing_id| {
            accounts
                .iter()
                .find(|existing| existing.id == *existing_id)
                .is_some_and(|existing| existing.account_key() == account.account_key())
        }) {
            continue;
        }
        sanitized.push(account_id);
    }
    sanitized
}

pub(crate) async fn replace_app_settings_internal(
    app: &AppHandle,
    state: &AppState,
    settings: AppSettings,
) -> Result<(), String> {
    let (launch_at_startup_changed, models_changed) = {
        let _guard = state.store_lock.lock().await;
        let mut store = load_store(app)?;
        let changed = store.settings.launch_at_startup != settings.launch_at_startup;
        let models_changed =
            store.settings.api_proxy_disabled_models != settings.api_proxy_disabled_models;
        store.settings = settings.clone();
        save_store(app, &store)?;
        (changed, models_changed)
    };

    if launch_at_startup_changed {
        set_system_autostart(app, settings.launch_at_startup)?;
    }
    if models_changed {
        crate::proxy_service::sync_bound_codex_catalog_internal(app, state).await?;
    }

    Ok(())
}

/// 启动时根据本地设置校准系统开机启动状态，避免“设置与系统实际状态不一致”。
pub(crate) fn sync_autostart_from_store(app: &AppHandle) -> Result<(), String> {
    let settings = load_store(app)?.settings;
    let current_enabled = app
        .autolaunch()
        .is_enabled()
        .map_err(|e| format!("读取开机启动状态失败: {e}"))?;

    if current_enabled != settings.launch_at_startup {
        set_system_autostart(app, settings.launch_at_startup)?;
    }

    Ok(())
}

fn set_system_autostart(app: &AppHandle, enabled: bool) -> Result<(), String> {
    if enabled {
        app.autolaunch()
            .enable()
            .map_err(|e| format!("开启开机启动失败: {e}"))
    } else {
        app.autolaunch()
            .disable()
            .map_err(|e| format!("关闭开机启动失败: {e}"))
    }
}

fn normalize_codex_launch_path(value: Option<String>) -> Option<String> {
    value.and_then(|raw| {
        let trimmed = raw.trim();
        let unquoted = trimmed
            .strip_prefix('"')
            .and_then(|item| item.strip_suffix('"'))
            .or_else(|| {
                trimmed
                    .strip_prefix('\'')
                    .and_then(|item| item.strip_suffix('\''))
            })
            .unwrap_or(trimmed)
            .trim();

        if unquoted.is_empty() {
            None
        } else {
            Some(unquoted.to_string())
        }
    })
}

fn normalize_codex_launch_path_for_storage(
    value: Option<String>,
) -> Result<Option<String>, String> {
    let normalized = normalize_codex_launch_path(value);
    if normalized
        .as_deref()
        .is_some_and(should_discard_codex_launch_path)
    {
        return Ok(None);
    }

    cli::validate_configured_codex_path(normalized.as_deref())?;
    Ok(normalized)
}

fn should_discard_codex_launch_path(path: &str) -> bool {
    cli::is_windows_store_codex_path(std::path::Path::new(path))
        && cli::has_windows_store_codex_app()
}

fn normalize_weekly_budget(value: Option<f64>) -> Option<f64> {
    value.and_then(|amount| {
        if amount.is_finite() && amount > 0.0 {
            Some((amount * 100.0).round() / 100.0)
        } else {
            None
        }
    })
}
