use std::collections::HashMap;

use serde::Deserialize;
use serde::Serialize;
use serde_json::Value;

use crate::auth::account_group_key;
use crate::auth::account_variant_key;
use crate::auth::chatgpt_subscription_active_until;
use crate::auth::extract_auth;
use crate::utils::now_unix_seconds;

pub(crate) const DEFAULT_API_PROXY_MODEL: &str = "gpt-5.6-sol";
pub(crate) const DEFAULT_API_PROXY_REASONING_EFFORT: &str = "xhigh";
pub(crate) const DEFAULT_API_PROXY_SERVICE_TIER: &str = "default";

fn default_api_proxy_port() -> u16 {
    8787
}

pub(crate) fn default_api_proxy_enabled() -> bool {
    true
}

pub(crate) fn default_api_proxy_sequential_five_hour_limit_percent() -> f64 {
    80.0
}

pub(crate) fn normalize_api_proxy_sequential_five_hour_limit_percent(value: f64) -> f64 {
    if value.is_finite() {
        value.clamp(0.0, 100.0)
    } else {
        default_api_proxy_sequential_five_hour_limit_percent()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct AccountsStore {
    #[serde(default = "default_store_version")]
    pub(crate) version: u8,
    #[serde(skip)]
    pub(crate) loaded_revision: crate::store_lock::StoreRevision,
    #[serde(default)]
    pub(crate) accounts: Vec<StoredAccount>,
    #[serde(default)]
    pub(crate) settings: AppSettings,
}

fn default_store_version() -> u8 {
    2
}

impl Default for AccountsStore {
    fn default() -> Self {
        Self {
            version: default_store_version(),
            loaded_revision: Default::default(),
            accounts: Vec::new(),
            settings: AppSettings::default(),
        }
    }
}

impl AccountsStore {
    /// 按内部 id 删除已保存账号，返回被删除的账号。
    /// 若删除的是当前激活账号，则同时清空 active 指针，避免引用不存在的条目。
    pub(crate) fn delete_account_by_id(&mut self, id: &str) -> Result<StoredAccount, String> {
        let Some(index) = self.accounts.iter().position(|account| account.id == id) else {
            return Err("未找到要删除的账号".to_string());
        };
        let removed = self.accounts.remove(index);
        if self.settings.active_account_id.as_deref() == Some(id) {
            self.settings.active_account_id = None;
        }
        self.settings
            .auto_account_warmup_account_ids
            .retain(|account_id| account_id != id);
        self.settings.account_warmup_attempts.remove(id);
        self.settings
            .model_detection
            .account_ids
            .retain(|selected| selected != id);
        self.settings.model_detection_results.remove(id);
        self.settings.pelican_results.remove(id);
        Ok(removed)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum AccountSourceKind {
    Chatgpt,
    Relay,
}

impl Default for AccountSourceKind {
    fn default() -> Self {
        Self::Chatgpt
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct StoredAccount {
    pub(crate) id: String,
    pub(crate) label: String,
    #[serde(default)]
    pub(crate) source_kind: AccountSourceKind,
    #[serde(default)]
    pub(crate) principal_id: Option<String>,
    pub(crate) email: Option<String>,
    pub(crate) account_id: String,
    pub(crate) plan_type: Option<String>,
    pub(crate) auth_json: Value,
    #[serde(default)]
    pub(crate) api_base_url: Option<String>,
    #[serde(default)]
    pub(crate) api_key: Option<String>,
    #[serde(default)]
    pub(crate) model_name: Option<String>,
    #[serde(default)]
    pub(crate) balance_text: Option<String>,
    #[serde(default)]
    pub(crate) profile_auth_path: Option<String>,
    #[serde(default)]
    pub(crate) profile_config_path: Option<String>,
    #[serde(default)]
    pub(crate) profile_auth_ready: bool,
    #[serde(default)]
    pub(crate) profile_config_ready: bool,
    #[serde(default)]
    pub(crate) profile_integrity_error: Option<String>,
    #[serde(default)]
    pub(crate) profile_last_validated_at: Option<i64>,
    #[serde(default)]
    pub(crate) profile_last_validation_error: Option<String>,
    pub(crate) added_at: i64,
    pub(crate) updated_at: i64,
    pub(crate) usage: Option<UsageSnapshot>,
    pub(crate) usage_error: Option<String>,
    #[serde(default)]
    pub(crate) auth_refresh_blocked: bool,
    #[serde(default)]
    pub(crate) auth_refresh_error: Option<String>,
    #[serde(default = "default_api_proxy_enabled")]
    pub(crate) api_proxy_enabled: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AccountSummary {
    pub(crate) id: String,
    pub(crate) label: String,
    pub(crate) source_kind: AccountSourceKind,
    pub(crate) email: Option<String>,
    pub(crate) account_key: String,
    pub(crate) account_id: String,
    pub(crate) plan_type: Option<String>,
    pub(crate) subscription_active_until: Option<i64>,
    pub(crate) api_base_url: Option<String>,
    pub(crate) model_name: Option<String>,
    pub(crate) balance_text: Option<String>,
    pub(crate) profile_auth_ready: bool,
    pub(crate) profile_config_ready: bool,
    pub(crate) profile_integrity_error: Option<String>,
    pub(crate) profile_last_validated_at: Option<i64>,
    pub(crate) profile_last_validation_error: Option<String>,
    pub(crate) added_at: i64,
    pub(crate) updated_at: i64,
    pub(crate) usage: Option<UsageSnapshot>,
    pub(crate) usage_error: Option<String>,
    pub(crate) auth_refresh_blocked: bool,
    pub(crate) auth_refresh_error: Option<String>,
    pub(crate) api_proxy_enabled: bool,
    pub(crate) is_current: bool,
}

/// Marks the summary that represents the active Codex identity.
///
/// A subscription plan is a state of an account, not the account's durable
/// identity. We therefore prefer an exact account-plus-plan match, but when a
/// refresh changes the plan label (for example, Plus to Pro), fall back to the
/// unique matching account group. If multiple historical plan variants remain,
/// the last account explicitly selected in this app is the safe tiebreaker.
pub(crate) fn mark_current_account_summary(
    summaries: &mut [AccountSummary],
    current_account_key: Option<&str>,
    active_account_id: Option<&str>,
) {
    if summaries.iter().any(|account| account.is_current) {
        return;
    }

    let matching_group_indexes = current_account_key
        .map(|current_account_key| {
            summaries
                .iter()
                .enumerate()
                .filter_map(|(index, account)| {
                    (account.account_key == current_account_key).then_some(index)
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();

    match matching_group_indexes.as_slice() {
        [index] => {
            summaries[*index].is_current = true;
            return;
        }
        [] => {}
        _ => {
            if let Some(active_account_id) = active_account_id {
                if let Some(index) = matching_group_indexes
                    .into_iter()
                    .find(|index| summaries[*index].id == active_account_id)
                {
                    summaries[index].is_current = true;
                }
            }
            return;
        }
    }

    // Preserve the existing last-selected fallback when the current auth file
    // is unavailable or refers to an account that is not in this store.
    if let Some(active_account_id) = active_account_id {
        if let Some(account) = summaries
            .iter_mut()
            .find(|account| account.id == active_account_id)
        {
            account.is_current = true;
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct UsageSnapshot {
    pub(crate) fetched_at: i64,
    pub(crate) plan_type: Option<String>,
    pub(crate) five_hour: Option<UsageWindow>,
    pub(crate) one_week: Option<UsageWindow>,
    pub(crate) credits: Option<CreditSnapshot>,
    #[serde(default)]
    pub(crate) reset_credits: Option<ResetCreditsSnapshot>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct UsageWindow {
    pub(crate) used_percent: f64,
    pub(crate) window_seconds: i64,
    pub(crate) reset_at: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CreditSnapshot {
    pub(crate) has_credits: bool,
    pub(crate) unlimited: bool,
    pub(crate) balance: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ResetCreditsSnapshot {
    pub(crate) available_count: Option<i64>,
    #[serde(default)]
    pub(crate) credits: Vec<ResetCredit>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ResetCredit {
    pub(crate) id: Option<String>,
    pub(crate) status: Option<String>,
    pub(crate) granted_at: Option<i64>,
    pub(crate) expires_at: Option<i64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PreservationResult {
    pub status: String,
    pub project_count: usize,
    pub thread_link_count: usize,
    pub unassigned_thread_count: usize,
    pub warning: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SwitchAccountResult {
    pub(crate) account_id: String,
    #[serde(default)]
    pub(crate) no_op: bool,
    pub(crate) launched_app_path: Option<String>,
    pub(crate) used_fallback_cli: bool,
    pub(crate) opencode_synced: bool,
    pub(crate) opencode_sync_error: Option<String>,
    pub(crate) opencode_desktop_restarted: bool,
    pub(crate) opencode_desktop_restart_error: Option<String>,
    pub(crate) restarted_editor_apps: Vec<EditorAppId>,
    pub(crate) editor_restart_error: Option<String>,
    pub(crate) provider_sync_error: Option<String>,
    pub(crate) local_project_preservation: Option<PreservationResult>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PreparedOauthLogin {
    pub(crate) auth_url: String,
    pub(crate) redirect_uri: String,
}

#[derive(Debug, Clone)]
pub(crate) struct ExtractedAuth {
    pub(crate) principal_id: String,
    pub(crate) account_id: String,
    pub(crate) access_token: String,
    pub(crate) email: Option<String>,
    pub(crate) plan_type: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AuthJsonImportInput {
    pub(crate) source: String,
    pub(crate) content: String,
    pub(crate) label: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CreateApiAccountInput {
    pub(crate) label: String,
    pub(crate) base_url: String,
    pub(crate) api_key: String,
    pub(crate) model_name: String,
    #[serde(default)]
    pub(crate) force_save: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct TestApiAccountConnectionInput {
    pub(crate) label: String,
    pub(crate) base_url: String,
    pub(crate) api_key: String,
    pub(crate) model_name: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct TestApiAccountConnectionResult {
    pub(crate) ok: bool,
    pub(crate) balance_text: Option<String>,
    pub(crate) message: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct DeleteCodexSessionResult {
    pub(crate) session_id: String,
    pub(crate) deleted_path: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ImportAccountFailure {
    pub(crate) source: String,
    pub(crate) error: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ImportAccountsResult {
    pub(crate) total_count: usize,
    pub(crate) imported_count: usize,
    pub(crate) updated_count: usize,
    pub(crate) failures: Vec<ImportAccountFailure>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct OauthCallbackFinishedEvent {
    pub(crate) result: Option<ImportAccountsResult>,
    pub(crate) error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ApiProxyStatus {
    pub(crate) running: bool,
    pub(crate) port: Option<u16>,
    pub(crate) api_key: Option<String>,
    pub(crate) base_url: Option<String>,
    pub(crate) lan_base_url: Option<String>,
    pub(crate) codex_proxy_bound: bool,
    pub(crate) codex_proxy_restore_available: bool,
    pub(crate) codex_proxy_base_url: Option<String>,
    pub(crate) codex_proxy_config_path: Option<String>,
    pub(crate) active_account_key: Option<String>,
    pub(crate) active_account_id: Option<String>,
    pub(crate) active_account_label: Option<String>,
    pub(crate) agy_installed: bool,
    pub(crate) agy_base_url: Option<String>,
    pub(crate) last_error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(crate) struct ApiProxyKey {
    pub(crate) id: String,
    pub(crate) label: String,
    pub(crate) key: String,
    pub(crate) enabled: bool,
    pub(crate) allowed_models: Vec<String>,
    pub(crate) allowed_reasoning_efforts: Vec<String>,
    pub(crate) allowed_service_tiers: Vec<String>,
    pub(crate) created_at: i64,
    pub(crate) updated_at: i64,
}

impl Default for ApiProxyKey {
    fn default() -> Self {
        Self {
            id: String::new(),
            label: String::new(),
            key: String::new(),
            enabled: true,
            allowed_models: Vec::new(),
            allowed_reasoning_efforts: Vec::new(),
            allowed_service_tiers: Vec::new(),
            created_at: 0,
            updated_at: 0,
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CreateApiProxyKeyInput {
    pub(crate) label: String,
    #[serde(default)]
    pub(crate) key: Option<String>,
    #[serde(default)]
    pub(crate) allowed_models: Vec<String>,
    #[serde(default)]
    pub(crate) allowed_reasoning_efforts: Vec<String>,
    #[serde(default)]
    pub(crate) allowed_service_tiers: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct UpdateApiProxyKeyInput {
    pub(crate) id: String,
    #[serde(default)]
    pub(crate) label: Option<String>,
    #[serde(default)]
    pub(crate) enabled: Option<bool>,
    #[serde(default)]
    pub(crate) allowed_models: Option<Vec<String>>,
    #[serde(default)]
    pub(crate) allowed_reasoning_efforts: Option<Vec<String>>,
    #[serde(default)]
    pub(crate) allowed_service_tiers: Option<Vec<String>>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ApiProxyKeyUsageLogEntry {
    pub(crate) timestamp: i64,
    pub(crate) key_id: Option<String>,
    pub(crate) key_label: Option<String>,
    pub(crate) model: String,
    pub(crate) route: Option<String>,
    pub(crate) reasoning_effort: Option<String>,
    pub(crate) service_tier: Option<String>,
    pub(crate) calls: i64,
    pub(crate) tokens: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ApiProxyUsagePoint {
    pub(crate) timestamp: i64,
    pub(crate) calls: i64,
    pub(crate) tokens: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ApiProxyUsageSeries {
    pub(crate) model: String,
    pub(crate) total_calls: i64,
    pub(crate) total_tokens: i64,
    pub(crate) points: Vec<ApiProxyUsagePoint>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ApiProxyUsageKeySeries {
    pub(crate) key_id: String,
    pub(crate) key_label: String,
    pub(crate) total_calls: i64,
    pub(crate) total_tokens: i64,
    pub(crate) points: Vec<ApiProxyUsagePoint>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ApiProxyUsageStats {
    pub(crate) updated_at: i64,
    pub(crate) range_seconds: i64,
    pub(crate) bucket_seconds: i64,
    pub(crate) series: Vec<ApiProxyUsageSeries>,
    pub(crate) key_series: Vec<ApiProxyUsageKeySeries>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub(crate) enum ApiProxyLoadBalanceMode {
    #[default]
    Average,
    Sequential,
    Priority,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum RemoteAuthMode {
    KeyContent,
    KeyFile,
    KeyPath,
    Password,
}

impl Default for RemoteAuthMode {
    fn default() -> Self {
        Self::KeyPath
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RemoteServerConfig {
    pub(crate) id: String,
    pub(crate) label: String,
    pub(crate) host: String,
    pub(crate) ssh_port: u16,
    pub(crate) ssh_user: String,
    #[serde(default)]
    pub(crate) auth_mode: RemoteAuthMode,
    #[serde(default)]
    pub(crate) identity_file: Option<String>,
    #[serde(default)]
    pub(crate) private_key: Option<String>,
    #[serde(default)]
    pub(crate) password: Option<String>,
    pub(crate) remote_dir: String,
    pub(crate) listen_port: u16,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RemoteProxyStatus {
    pub(crate) installed: bool,
    pub(crate) service_installed: bool,
    pub(crate) running: bool,
    pub(crate) enabled: bool,
    pub(crate) service_name: String,
    pub(crate) pid: Option<u32>,
    pub(crate) base_url: String,
    pub(crate) api_key: Option<String>,
    pub(crate) last_error: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct DeployRemoteProxyInput {
    pub(crate) server: RemoteServerConfig,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) enum CloudflaredTunnelMode {
    Quick,
    Named,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CloudflaredStatus {
    pub(crate) installed: bool,
    pub(crate) binary_path: Option<String>,
    pub(crate) running: bool,
    pub(crate) tunnel_mode: Option<CloudflaredTunnelMode>,
    pub(crate) public_url: Option<String>,
    pub(crate) custom_hostname: Option<String>,
    pub(crate) use_http2: bool,
    pub(crate) last_error: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct NamedCloudflaredTunnelInput {
    pub(crate) api_token: String,
    pub(crate) account_id: String,
    pub(crate) zone_id: String,
    pub(crate) hostname: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct StartCloudflaredTunnelInput {
    pub(crate) api_proxy_port: u16,
    pub(crate) use_http2: bool,
    pub(crate) mode: CloudflaredTunnelMode,
    pub(crate) named: Option<NamedCloudflaredTunnelInput>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub(crate) enum TrayUsageDisplayMode {
    Used,
    Hidden,
    FiveHourRemaining,
    #[default]
    OneWeekRemaining,
    Remaining,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub(crate) enum MacosTrayTextIconStyle {
    #[default]
    CodexTools,
    ProgressRing,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub(crate) enum WindowsTrayIconStyle {
    #[serde(alias = "blueGauge", alias = "codexToolsBadge")]
    #[default]
    GradientNumberPlate,
    GradientNumberCard,
    GradientNumber,
    NumberProgressBar,
    LogoProgressRing,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub(crate) enum WindowsTaskbarWidgetPlacement {
    Embedded,
    #[default]
    #[serde(alias = "floating")]
    Left,
    Hidden,
}

fn default_tray_quota_icon_visible() -> bool {
    true
}

fn default_macos_tray_logo_ring_show_percentage() -> bool {
    true
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "camelCase")]
pub(crate) enum EditorAppId {
    Vscode,
    VscodeInsiders,
    Cursor,
    Antigravity,
    Kiro,
    Trae,
    Qoder,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
pub(crate) enum AppLocale {
    #[default]
    #[serde(rename = "zh-CN")]
    ZhCn,
    #[serde(rename = "en-US")]
    EnUs,
    #[serde(rename = "ja-JP")]
    JaJp,
    #[serde(rename = "ko-KR")]
    KoKr,
    #[serde(rename = "ru-RU")]
    RuRu,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct InstalledEditorApp {
    pub(crate) id: EditorAppId,
    pub(crate) label: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(crate) struct AppSettings {
    pub(crate) launch_at_startup: bool,
    pub(crate) tray_usage_display_mode: TrayUsageDisplayMode,
    #[serde(default)]
    pub(crate) tray_usage_title_show_window_labels: bool,
    pub(crate) macos_tray_proxy_pool: bool,
    #[serde(default)]
    pub(crate) macos_tray_text_icon_style: MacosTrayTextIconStyle,
    #[serde(default)]
    pub(crate) windows_tray_icon_style: WindowsTrayIconStyle,
    #[serde(
        default = "default_tray_quota_icon_visible",
        alias = "macosTrayQuotaIconVisible"
    )]
    pub(crate) tray_quota_icon_visible: bool,
    #[serde(default = "default_macos_tray_logo_ring_show_percentage")]
    pub(crate) macos_tray_logo_ring_show_percentage: bool,
    #[serde(default)]
    pub(crate) windows_taskbar_widget_placement: WindowsTaskbarWidgetPlacement,
    #[serde(default)]
    pub(crate) windows_quota_onboarding_completed: bool,
    #[serde(default)]
    pub(crate) macos_quota_onboarding_completed: bool,
    pub(crate) launch_codex_after_switch: bool,
    pub(crate) preserve_local_projects: bool,
    #[serde(default)]
    pub(crate) smart_switch_include_api: bool,
    #[serde(default)]
    pub(crate) launch_codex_as_admin: bool,
    pub(crate) codex_launch_path: Option<String>,
    #[serde(default)]
    pub(crate) active_account_id: Option<String>,
    pub(crate) sync_opencode_openai_auth: bool,
    pub(crate) restart_opencode_desktop_on_switch: bool,
    pub(crate) restart_editors_on_switch: bool,
    pub(crate) restart_editor_targets: Vec<EditorAppId>,
    pub(crate) auto_start_api_proxy: bool,
    #[serde(default = "default_api_proxy_port")]
    pub(crate) api_proxy_port: u16,
    #[serde(default)]
    pub(crate) api_proxy_load_balance_mode: ApiProxyLoadBalanceMode,
    pub(crate) account_order: Vec<String>,
    pub(crate) reset_credit_requests: HashMap<String, String>,
    #[serde(default = "default_api_proxy_sequential_five_hour_limit_percent")]
    pub(crate) api_proxy_sequential_five_hour_limit_percent: f64,
    #[serde(default)]
    pub(crate) api_proxy_disabled_models: Vec<String>,
    #[serde(default)]
    pub(crate) auto_account_warmup_enabled: bool,
    pub(crate) auto_account_warmup_schedule_enabled: bool,
    pub(crate) auto_account_warmup_start_minute: u16,
    pub(crate) auto_account_warmup_end_minute: u16,
    #[serde(default)]
    pub(crate) auto_account_warmup_account_ids: Vec<String>,
    #[serde(default)]
    pub(crate) account_warmup_attempts: HashMap<String, AccountWarmupAttempt>,
    pub(crate) model_detection: ModelDetectionSettings,
    pub(crate) model_detection_results: HashMap<String, ModelDetectionResult>,
    pub(crate) pelican_results: HashMap<String, PelicanResult>,
    #[serde(default)]
    pub(crate) codex_analytics_weekly_budget_usd: Option<f64>,
    #[serde(default)]
    pub(crate) api_proxy_sequential_account_key: Option<String>,
    pub(crate) remote_servers: Vec<RemoteServerConfig>,
    pub(crate) api_proxy_api_key: Option<String>,
    pub(crate) locale: AppLocale,
    pub(crate) skipped_update_version: Option<String>,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            launch_at_startup: false,
            tray_usage_display_mode: TrayUsageDisplayMode::OneWeekRemaining,
            tray_usage_title_show_window_labels: false,
            macos_tray_proxy_pool: false,
            macos_tray_text_icon_style: MacosTrayTextIconStyle::CodexTools,
            windows_tray_icon_style: WindowsTrayIconStyle::GradientNumberPlate,
            tray_quota_icon_visible: true,
            macos_tray_logo_ring_show_percentage: true,
            windows_taskbar_widget_placement: WindowsTaskbarWidgetPlacement::Left,
            windows_quota_onboarding_completed: false,
            macos_quota_onboarding_completed: false,
            launch_codex_after_switch: true,
            preserve_local_projects: true,
            smart_switch_include_api: false,
            launch_codex_as_admin: false,
            codex_launch_path: None,
            active_account_id: None,
            sync_opencode_openai_auth: false,
            restart_opencode_desktop_on_switch: false,
            restart_editors_on_switch: false,
            restart_editor_targets: Vec::new(),
            auto_start_api_proxy: false,
            api_proxy_port: default_api_proxy_port(),
            api_proxy_load_balance_mode: ApiProxyLoadBalanceMode::default(),
            account_order: Vec::new(),
            reset_credit_requests: HashMap::new(),
            api_proxy_sequential_five_hour_limit_percent:
                default_api_proxy_sequential_five_hour_limit_percent(),
            api_proxy_disabled_models: Vec::new(),
            auto_account_warmup_enabled: false,
            auto_account_warmup_schedule_enabled: false,
            auto_account_warmup_start_minute: 360,
            auto_account_warmup_end_minute: 1320,
            auto_account_warmup_account_ids: Vec::new(),
            account_warmup_attempts: HashMap::new(),
            model_detection: ModelDetectionSettings::default(),
            model_detection_results: HashMap::new(),
            pelican_results: HashMap::new(),
            codex_analytics_weekly_budget_usd: None,
            api_proxy_sequential_account_key: None,
            remote_servers: Vec::new(),
            api_proxy_api_key: None,
            locale: AppLocale::default(),
            skipped_update_version: None,
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AppSettingsPatch {
    pub(crate) launch_at_startup: Option<bool>,
    pub(crate) tray_usage_display_mode: Option<TrayUsageDisplayMode>,
    pub(crate) tray_usage_title_show_window_labels: Option<bool>,
    pub(crate) macos_tray_proxy_pool: Option<bool>,
    pub(crate) macos_tray_text_icon_style: Option<MacosTrayTextIconStyle>,
    pub(crate) windows_tray_icon_style: Option<WindowsTrayIconStyle>,
    #[serde(alias = "macosTrayQuotaIconVisible")]
    pub(crate) tray_quota_icon_visible: Option<bool>,
    pub(crate) macos_tray_logo_ring_show_percentage: Option<bool>,
    pub(crate) windows_taskbar_widget_placement: Option<WindowsTaskbarWidgetPlacement>,
    pub(crate) windows_quota_onboarding_completed: Option<bool>,
    pub(crate) macos_quota_onboarding_completed: Option<bool>,
    pub(crate) launch_codex_after_switch: Option<bool>,
    pub(crate) preserve_local_projects: Option<bool>,
    pub(crate) smart_switch_include_api: Option<bool>,
    pub(crate) launch_codex_as_admin: Option<bool>,
    pub(crate) codex_launch_path: Option<Option<String>>,
    pub(crate) sync_opencode_openai_auth: Option<bool>,
    pub(crate) restart_opencode_desktop_on_switch: Option<bool>,
    pub(crate) restart_editors_on_switch: Option<bool>,
    pub(crate) restart_editor_targets: Option<Vec<EditorAppId>>,
    pub(crate) auto_start_api_proxy: Option<bool>,
    pub(crate) api_proxy_port: Option<u16>,
    pub(crate) api_proxy_load_balance_mode: Option<ApiProxyLoadBalanceMode>,
    pub(crate) account_order: Option<Vec<String>>,
    pub(crate) api_proxy_sequential_five_hour_limit_percent: Option<f64>,
    pub(crate) api_proxy_disabled_models: Option<Vec<String>>,
    pub(crate) model_detection: Option<ModelDetectionSettings>,
    pub(crate) auto_account_warmup_enabled: Option<bool>,
    pub(crate) auto_account_warmup_schedule_enabled: Option<bool>,
    pub(crate) auto_account_warmup_start_minute: Option<u16>,
    pub(crate) auto_account_warmup_end_minute: Option<u16>,
    pub(crate) auto_account_warmup_account_ids: Option<Vec<String>>,
    pub(crate) codex_analytics_weekly_budget_usd: Option<Option<f64>>,
    pub(crate) remote_servers: Option<Vec<RemoteServerConfig>>,
    pub(crate) locale: Option<AppLocale>,
    pub(crate) skipped_update_version: Option<Option<String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(crate) struct ModelDetectionSettings {
    pub(crate) enabled: bool,
    pub(crate) interval_hours: u16,
    pub(crate) model: String,
    pub(crate) min_confidence: u8,
    pub(crate) account_ids: Vec<String>,
}

impl Default for ModelDetectionSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            interval_hours: 24,
            model: "gpt-6.2-sol".into(),
            min_confidence: 90,
            account_ids: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ModelDetectionResult {
    pub(crate) model: String,
    pub(crate) checked_at: i64,
    pub(crate) status: String,
    pub(crate) candidate: Option<String>,
    pub(crate) probability: Option<f64>,
    // An inconclusive check must not overwrite the last credible warning.
    pub(crate) warning: Option<ModelWarning>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PelicanResult {
    pub(crate) model: String,
    pub(crate) checked_at: i64,
    pub(crate) status: String,
    pub(crate) preview: Option<PelicanPreview>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PelicanPreview {
    pub(crate) model: String,
    pub(crate) checked_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ModelWarning {
    pub(crate) checked_at: i64,
    pub(crate) candidate: String,
    pub(crate) probability: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AccountWarmupAttempt {
    pub(crate) attempted_at: i64,
    pub(crate) succeeded: bool,
    pub(crate) error: Option<String>,
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) enum AccountWarmupStatus {
    Activated,
    RequestSent,
    AlreadyActive,
    RecentlyAttempted,
    Exhausted,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AccountWarmupResult {
    pub(crate) id: String,
    pub(crate) status: AccountWarmupStatus,
    pub(crate) accounts: Vec<AccountSummary>,
}

impl StoredAccount {
    pub(crate) fn principal_key(&self) -> String {
        if matches!(self.source_kind, AccountSourceKind::Relay) {
            return format!("relay:{}", self.id);
        }

        normalized_identity_key(self.principal_id.as_deref())
            .or_else(|| {
                extract_auth(&self.auth_json)
                    .ok()
                    .map(|auth| auth.principal_id)
            })
            .or_else(|| normalized_email_key(self.email.as_deref()))
            .unwrap_or_else(|| self.account_id.clone())
    }

    pub(crate) fn account_key(&self) -> String {
        if matches!(self.source_kind, AccountSourceKind::Relay) {
            return crate::profile_files::relay_account_key(&self.id);
        }

        account_group_key(&self.principal_key(), &self.account_id)
    }

    pub(crate) fn resolved_plan_type(&self) -> Option<String> {
        if matches!(self.source_kind, AccountSourceKind::Relay) {
            return self.plan_type.clone();
        }

        self.usage
            .as_ref()
            .and_then(|usage| usage.plan_type.clone())
            .or_else(|| self.plan_type.clone())
            .or_else(|| {
                extract_auth(&self.auth_json)
                    .ok()
                    .and_then(|auth| auth.plan_type)
            })
    }

    pub(crate) fn variant_key(&self) -> String {
        if matches!(self.source_kind, AccountSourceKind::Relay) {
            return self.account_key();
        }

        account_variant_key(
            &self.principal_key(),
            &self.account_id,
            self.resolved_plan_type().as_deref(),
        )
    }

    pub(crate) fn to_summary(
        &self,
        current_account_key: Option<&str>,
        current_variant_key: Option<&str>,
    ) -> AccountSummary {
        let account_key = self.account_key();
        let is_current = current_variant_key
            .map(|variant_key| variant_key == self.variant_key())
            .unwrap_or_else(|| {
                current_account_key
                    .map(|key| key == account_key)
                    .unwrap_or(false)
            });

        AccountSummary {
            id: self.id.clone(),
            label: self.label.clone(),
            source_kind: self.source_kind.clone(),
            email: self.email.clone(),
            account_key,
            account_id: self.account_id.clone(),
            plan_type: self.resolved_plan_type(),
            subscription_active_until: chatgpt_subscription_active_until(&self.auth_json)
                .filter(|active_until| *active_until > now_unix_seconds()),
            api_base_url: self.api_base_url.clone(),
            model_name: self.model_name.clone(),
            balance_text: self.balance_text.clone(),
            profile_auth_ready: self.profile_auth_ready,
            profile_config_ready: self.profile_config_ready,
            profile_integrity_error: self.profile_integrity_error.clone(),
            profile_last_validated_at: self.profile_last_validated_at,
            profile_last_validation_error: self.profile_last_validation_error.clone(),
            added_at: self.added_at,
            updated_at: self.updated_at,
            usage: self.usage.clone(),
            usage_error: self.usage_error.clone(),
            auth_refresh_blocked: self.auth_refresh_blocked,
            auth_refresh_error: self.auth_refresh_error.clone(),
            api_proxy_enabled: self.api_proxy_enabled,
            is_current,
        }
    }
}

fn normalized_email_key(email: Option<&str>) -> Option<String> {
    email
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(|value| value.to_ascii_lowercase())
}

fn normalized_identity_key(value: Option<&str>) -> Option<String> {
    let trimmed = value.map(str::trim).filter(|value| !value.is_empty())?;
    if trimmed.contains('@') {
        Some(trimmed.to_ascii_lowercase())
    } else {
        Some(trimmed.to_string())
    }
}

pub(crate) fn dedupe_account_variants(accounts: &mut Vec<StoredAccount>) -> bool {
    let mut changed = false;
    let mut merged_accounts: Vec<StoredAccount> = Vec::with_capacity(accounts.len());
    let mut index_by_variant: HashMap<String, usize> = HashMap::new();

    for account in std::mem::take(accounts) {
        let variant_key = account.variant_key();
        if let Some(existing_index) = index_by_variant.get(&variant_key).copied() {
            let merged =
                merge_duplicate_account_variant(merged_accounts[existing_index].clone(), account);
            merged_accounts[existing_index] = merged;
            changed = true;
        } else {
            index_by_variant.insert(variant_key, merged_accounts.len());
            merged_accounts.push(account);
        }
    }

    *accounts = merged_accounts;

    changed
}

fn merge_duplicate_account_variant(left: StoredAccount, right: StoredAccount) -> StoredAccount {
    let left_score = duplicate_account_merge_score(&left);
    let right_score = duplicate_account_merge_score(&right);
    let (mut preferred, alternate) = if right_score > left_score {
        (right, left)
    } else {
        (left, right)
    };

    preferred.added_at = preferred.added_at.min(alternate.added_at);
    preferred.updated_at = preferred.updated_at.max(alternate.updated_at);

    if preferred.email.is_none() {
        preferred.email = alternate.email.clone();
    }
    if preferred.plan_type.is_none() {
        preferred.plan_type = alternate.plan_type.clone();
    }
    if preferred.usage.is_none() {
        preferred.usage = alternate.usage.clone();
    }
    if preferred.usage_error.is_none() {
        preferred.usage_error = alternate.usage_error.clone();
    }
    if preferred.auth_refresh_blocked && preferred.auth_refresh_error.is_none() {
        preferred.auth_refresh_error = alternate.auth_refresh_error.clone();
    } else if !preferred.auth_refresh_blocked {
        preferred.auth_refresh_error = None;
    }
    preferred.api_proxy_enabled = preferred.api_proxy_enabled && alternate.api_proxy_enabled;
    if preferred.auth_json.is_null() && !alternate.auth_json.is_null() {
        preferred.auth_json = alternate.auth_json.clone();
    }
    if preferred.api_base_url.is_none() {
        preferred.api_base_url = alternate.api_base_url.clone();
    }
    if preferred.api_key.is_none() {
        preferred.api_key = alternate.api_key.clone();
    }
    if preferred.model_name.is_none() {
        preferred.model_name = alternate.model_name.clone();
    }
    if preferred.balance_text.is_none() {
        preferred.balance_text = alternate.balance_text.clone();
    }
    if preferred.profile_auth_path.is_none() {
        preferred.profile_auth_path = alternate.profile_auth_path.clone();
    }
    if preferred.profile_config_path.is_none() {
        preferred.profile_config_path = alternate.profile_config_path.clone();
    }
    preferred.profile_auth_ready = preferred.profile_auth_ready || alternate.profile_auth_ready;
    preferred.profile_config_ready =
        preferred.profile_config_ready || alternate.profile_config_ready;
    if preferred.profile_integrity_error.is_none() {
        preferred.profile_integrity_error = alternate.profile_integrity_error.clone();
    }
    if preferred.profile_last_validated_at.is_none() {
        preferred.profile_last_validated_at = alternate.profile_last_validated_at;
    }
    if preferred.profile_last_validation_error.is_none() {
        preferred.profile_last_validation_error = alternate.profile_last_validation_error.clone();
    }

    preferred
}

fn duplicate_account_merge_score(account: &StoredAccount) -> (u8, u8, u8, u8, i64, i64) {
    (
        u8::from(!account.auth_refresh_blocked),
        u8::from(account.usage.is_some() && account.usage_error.is_none()),
        u8::from(account.resolved_plan_type().is_some()),
        u8::from(
            account
                .email
                .as_deref()
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .is_some(),
        ),
        account.updated_at,
        account.added_at,
    )
}

#[cfg(test)]
mod tests {
    use super::dedupe_account_variants;
    use super::mark_current_account_summary;
    use super::AppSettings;
    use super::AppSettingsPatch;
    use super::MacosTrayTextIconStyle;
    use super::StoredAccount;
    use super::TrayUsageDisplayMode;
    use super::UsageSnapshot;
    use super::UsageWindow;
    use super::WindowsTaskbarWidgetPlacement;
    use super::WindowsTrayIconStyle;
    use base64::engine::general_purpose::URL_SAFE_NO_PAD;
    use base64::Engine;
    use serde_json::json;

    fn usage_snapshot(plan_type: &str) -> UsageSnapshot {
        UsageSnapshot {
            fetched_at: 10,
            plan_type: Some(plan_type.to_string()),
            five_hour: Some(UsageWindow {
                used_percent: 10.0,
                window_seconds: 18_000,
                reset_at: Some(20),
            }),
            one_week: Some(UsageWindow {
                used_percent: 20.0,
                window_seconds: 604_800,
                reset_at: Some(30),
            }),
            credits: None,
            reset_credits: None,
        }
    }

    #[test]
    fn new_settings_default_to_one_week_remaining_without_overwriting_existing_modes() {
        assert_eq!(
            AppSettings::default().tray_usage_display_mode,
            TrayUsageDisplayMode::OneWeekRemaining
        );
        assert!(!AppSettings::default().tray_usage_title_show_window_labels);
        assert_eq!(
            AppSettings::default().macos_tray_text_icon_style,
            MacosTrayTextIconStyle::CodexTools
        );
        assert_eq!(
            AppSettings::default().windows_tray_icon_style,
            WindowsTrayIconStyle::GradientNumberPlate
        );
        assert!(AppSettings::default().tray_quota_icon_visible);
        assert!(AppSettings::default().macos_tray_logo_ring_show_percentage);
        assert_eq!(
            AppSettings::default().windows_taskbar_widget_placement,
            WindowsTaskbarWidgetPlacement::Left
        );
        assert!(!AppSettings::default().windows_quota_onboarding_completed);
        assert!(!AppSettings::default().macos_quota_onboarding_completed);

        let missing_mode: AppSettings = serde_json::from_value(json!({})).unwrap();
        assert_eq!(
            missing_mode.tray_usage_display_mode,
            TrayUsageDisplayMode::OneWeekRemaining
        );
        assert!(!missing_mode.tray_usage_title_show_window_labels);
        assert_eq!(
            missing_mode.macos_tray_text_icon_style,
            MacosTrayTextIconStyle::CodexTools
        );
        assert_eq!(
            missing_mode.windows_tray_icon_style,
            WindowsTrayIconStyle::GradientNumberPlate
        );
        assert!(missing_mode.tray_quota_icon_visible);
        assert!(missing_mode.macos_tray_logo_ring_show_percentage);
        assert_eq!(
            missing_mode.windows_taskbar_widget_placement,
            WindowsTaskbarWidgetPlacement::Left
        );
        assert!(!missing_mode.windows_quota_onboarding_completed);
        assert!(!missing_mode.macos_quota_onboarding_completed);

        assert_eq!(
            serde_json::to_value(TrayUsageDisplayMode::OneWeekRemaining).unwrap(),
            json!("oneWeekRemaining")
        );

        let existing_mode: AppSettings =
            serde_json::from_value(json!({ "trayUsageDisplayMode": "remaining" })).unwrap();
        assert_eq!(
            existing_mode.tray_usage_display_mode,
            TrayUsageDisplayMode::Remaining
        );
        assert!(!existing_mode.tray_usage_title_show_window_labels);

        let patch: AppSettingsPatch = serde_json::from_value(json!({
            "trayUsageDisplayMode": "oneWeekRemaining",
            "trayUsageTitleShowWindowLabels": true,
            "macosTrayTextIconStyle": "progressRing",
            "windowsTrayIconStyle": "codexToolsBadge",
            "trayQuotaIconVisible": false,
            "macosTrayLogoRingShowPercentage": false,
            "windowsTaskbarWidgetPlacement": "floating",
            "windowsQuotaOnboardingCompleted": true,
            "macosQuotaOnboardingCompleted": true
        }))
        .unwrap();
        assert_eq!(
            patch.tray_usage_display_mode,
            Some(TrayUsageDisplayMode::OneWeekRemaining)
        );
        assert_eq!(patch.tray_usage_title_show_window_labels, Some(true));
        assert_eq!(
            patch.macos_tray_text_icon_style,
            Some(MacosTrayTextIconStyle::ProgressRing)
        );
        assert_eq!(
            patch.windows_tray_icon_style,
            Some(WindowsTrayIconStyle::GradientNumberPlate)
        );
        assert_eq!(patch.tray_quota_icon_visible, Some(false));
        assert_eq!(patch.macos_tray_logo_ring_show_percentage, Some(false));
        assert_eq!(
            patch.windows_taskbar_widget_placement,
            Some(WindowsTaskbarWidgetPlacement::Left)
        );
        assert_eq!(patch.windows_quota_onboarding_completed, Some(true));
        assert_eq!(patch.macos_quota_onboarding_completed, Some(true));

        let legacy_patch: AppSettingsPatch = serde_json::from_value(json!({
            "macosTrayQuotaIconVisible": false
        }))
        .unwrap();
        assert_eq!(legacy_patch.tray_quota_icon_visible, Some(false));

        let legacy_settings: AppSettings = serde_json::from_value(json!({
            "macosTrayQuotaIconVisible": false
        }))
        .unwrap();
        assert!(!legacy_settings.tray_quota_icon_visible);
        let serialized_settings = serde_json::to_value(&legacy_settings).unwrap();
        assert_eq!(serialized_settings["trayQuotaIconVisible"], json!(false));
        assert!(serialized_settings
            .get("macosTrayQuotaIconVisible")
            .is_none());

        let left_patch: AppSettingsPatch = serde_json::from_value(json!({
            "windowsTaskbarWidgetPlacement": "left"
        }))
        .unwrap();
        assert_eq!(
            left_patch.windows_taskbar_widget_placement,
            Some(WindowsTaskbarWidgetPlacement::Left)
        );
    }

    fn jwt_with_plan(plan_type: &str) -> String {
        let payload = URL_SAFE_NO_PAD.encode(format!(
            r#"{{"email":"shared@example.com","https://api.openai.com/auth":{{"chatgpt_account_id":"account-1","chatgpt_plan_type":"{plan_type}"}}}}"#
        ));
        format!("header.{payload}.signature")
    }

    fn stored_account(
        id: &str,
        label: &str,
        account_id: &str,
        plan_type: Option<&str>,
        usage_plan_type: Option<&str>,
        updated_at: i64,
    ) -> StoredAccount {
        StoredAccount {
            id: id.to_string(),
            label: label.to_string(),
            source_kind: Default::default(),
            principal_id: Some("shared@example.com".to_string()),
            email: Some("shared@example.com".to_string()),
            account_id: account_id.to_string(),
            plan_type: plan_type.map(ToString::to_string),
            auth_json: json!({ "id": id }),
            api_base_url: None,
            api_key: None,
            model_name: None,
            balance_text: None,
            profile_auth_path: None,
            profile_config_path: None,
            profile_auth_ready: false,
            profile_config_ready: false,
            profile_integrity_error: None,
            profile_last_validated_at: None,
            profile_last_validation_error: None,
            added_at: updated_at - 1,
            updated_at,
            usage: usage_plan_type.map(usage_snapshot),
            usage_error: None,
            auth_refresh_blocked: false,
            auth_refresh_error: None,
            api_proxy_enabled: true,
        }
    }

    #[test]
    fn dedupe_account_variants_keeps_newest_variant_record() {
        let mut accounts = vec![
            stored_account(
                "old",
                "legacy",
                "account-1",
                Some("team"),
                Some("team"),
                100,
            ),
            stored_account("new", "fresh", "account-1", Some("team"), Some("team"), 200),
        ];

        let changed = dedupe_account_variants(&mut accounts);

        assert!(changed);
        assert_eq!(accounts.len(), 1);
        assert_eq!(accounts[0].id, "new");
        assert_eq!(accounts[0].label, "fresh");
        assert_eq!(accounts[0].added_at, 99);
        assert_eq!(accounts[0].updated_at, 200);
    }

    #[test]
    fn dedupe_account_variants_does_not_reintroduce_a_stale_refresh_block() {
        let mut healthy =
            stored_account("healthy", "healthy", "account-1", Some("team"), None, 100);
        healthy.auth_json = json!({ "kind": "healthy-auth" });

        let mut stale_blocked = stored_account(
            "blocked",
            "blocked",
            "account-1",
            Some("team"),
            Some("team"),
            200,
        );
        stale_blocked.auth_json = json!({ "kind": "stale-auth" });
        stale_blocked.auth_refresh_blocked = true;
        stale_blocked.auth_refresh_error = Some("stale refresh failure".to_string());

        let mut accounts = vec![stale_blocked, healthy];
        let changed = dedupe_account_variants(&mut accounts);

        assert!(changed);
        assert_eq!(accounts.len(), 1);
        assert_eq!(accounts[0].id, "healthy");
        assert!(accounts[0].usage.is_some());
        assert!(!accounts[0].auth_refresh_blocked);
        assert!(accounts[0].auth_refresh_error.is_none());
        assert_eq!(accounts[0].auth_json, json!({ "kind": "healthy-auth" }));
    }

    #[test]
    fn dedupe_account_variants_merges_when_usage_reveals_same_variant() {
        let mut accounts = vec![
            stored_account("unknown", "legacy", "account-1", None, Some("team"), 100),
            stored_account(
                "team",
                "current",
                "account-1",
                Some("team"),
                Some("team"),
                200,
            ),
        ];

        let changed = dedupe_account_variants(&mut accounts);

        assert!(changed);
        assert_eq!(accounts.len(), 1);
        assert_eq!(accounts[0].id, "team");
    }

    #[test]
    fn resolved_plan_type_prefers_usage_plan_type_over_stored_plan_type() {
        let account = StoredAccount {
            id: "mixed".to_string(),
            label: "mixed".to_string(),
            source_kind: Default::default(),
            principal_id: Some("shared@example.com".to_string()),
            email: Some("shared@example.com".to_string()),
            account_id: "account-1".to_string(),
            plan_type: Some("team".to_string()),
            auth_json: json!({ "kind": "mixed" }),
            api_base_url: None,
            api_key: None,
            model_name: None,
            balance_text: None,
            profile_auth_path: None,
            profile_config_path: None,
            profile_auth_ready: false,
            profile_config_ready: false,
            profile_integrity_error: None,
            profile_last_validated_at: None,
            profile_last_validation_error: None,
            added_at: 1,
            updated_at: 1,
            usage: Some(usage_snapshot("plus")),
            usage_error: None,
            auth_refresh_blocked: false,
            auth_refresh_error: None,
            api_proxy_enabled: true,
        };

        assert_eq!(account.resolved_plan_type().as_deref(), Some("plus"));
        assert_eq!(
            account.to_summary(None, None).plan_type.as_deref(),
            Some("plus")
        );
        assert_eq!(account.variant_key(), "shared@example.com|account-1|plus");
    }

    #[test]
    fn marks_unique_account_group_current_when_usage_plan_differs_from_auth_plan() {
        let account = stored_account(
            "upgraded",
            "upgraded",
            "account-1",
            Some("plus"),
            Some("pro"),
            10,
        );
        let current_account_key = account.account_key();
        let current_variant_key = format!("{current_account_key}|plus");
        let mut summaries =
            vec![account.to_summary(Some(&current_account_key), Some(&current_variant_key))];

        assert!(!summaries[0].is_current);

        mark_current_account_summary(&mut summaries, Some(&current_account_key), None);

        assert!(summaries[0].is_current);
    }

    #[test]
    fn uses_active_account_to_disambiguate_multiple_plan_variants_in_one_group() {
        let plus = stored_account("plus", "plus", "account-1", Some("plus"), Some("plus"), 10);
        let pro = stored_account("pro", "pro", "account-1", Some("pro"), Some("pro"), 20);
        let current_account_key = plus.account_key();
        let current_variant_key = format!("{current_account_key}|team");
        let mut summaries = vec![
            plus.to_summary(Some(&current_account_key), Some(&current_variant_key)),
            pro.to_summary(Some(&current_account_key), Some(&current_variant_key)),
        ];

        mark_current_account_summary(&mut summaries, Some(&current_account_key), Some("pro"));

        assert!(!summaries[0].is_current);
        assert!(summaries[1].is_current);
    }

    #[test]
    fn avoids_selecting_an_unrelated_active_account_when_group_is_ambiguous() {
        let plus = stored_account("plus", "plus", "account-1", Some("plus"), Some("plus"), 10);
        let pro = stored_account("pro", "pro", "account-1", Some("pro"), Some("pro"), 20);
        let other = stored_account(
            "other",
            "other",
            "account-2",
            Some("plus"),
            Some("plus"),
            30,
        );
        let current_account_key = plus.account_key();
        let current_variant_key = format!("{current_account_key}|team");
        let mut summaries = vec![
            plus.to_summary(Some(&current_account_key), Some(&current_variant_key)),
            pro.to_summary(Some(&current_account_key), Some(&current_variant_key)),
            other.to_summary(Some(&current_account_key), Some(&current_variant_key)),
        ];

        mark_current_account_summary(&mut summaries, Some(&current_account_key), Some("other"));

        assert!(summaries.iter().all(|account| !account.is_current));
    }

    #[test]
    fn resolved_plan_type_prefers_usage_plan_type_over_auth_claim() {
        let account = StoredAccount {
            id: "auth".to_string(),
            label: "auth".to_string(),
            source_kind: Default::default(),
            principal_id: Some("shared@example.com".to_string()),
            email: Some("shared@example.com".to_string()),
            account_id: "account-1".to_string(),
            plan_type: None,
            auth_json: json!({
                "auth_mode": "chatgpt",
                "tokens": {
                    "access_token": "token",
                    "id_token": jwt_with_plan("team")
                }
            }),
            api_base_url: None,
            api_key: None,
            model_name: None,
            balance_text: None,
            profile_auth_path: None,
            profile_config_path: None,
            profile_auth_ready: false,
            profile_config_ready: false,
            profile_integrity_error: None,
            profile_last_validated_at: None,
            profile_last_validation_error: None,
            added_at: 1,
            updated_at: 1,
            usage: Some(usage_snapshot("plus")),
            usage_error: None,
            auth_refresh_blocked: false,
            auth_refresh_error: None,
            api_proxy_enabled: true,
        };

        assert_eq!(account.resolved_plan_type().as_deref(), Some("plus"));
    }

    #[test]
    fn resolved_plan_type_falls_back_to_auth_claim_when_usage_plan_missing() {
        let account = StoredAccount {
            id: "auth-fallback".to_string(),
            label: "auth-fallback".to_string(),
            source_kind: Default::default(),
            principal_id: Some("shared@example.com".to_string()),
            email: Some("shared@example.com".to_string()),
            account_id: "account-1".to_string(),
            plan_type: None,
            auth_json: json!({
                "auth_mode": "chatgpt",
                "tokens": {
                    "access_token": "token",
                    "id_token": jwt_with_plan("team")
                }
            }),
            api_base_url: None,
            api_key: None,
            model_name: None,
            balance_text: None,
            profile_auth_path: None,
            profile_config_path: None,
            profile_auth_ready: false,
            profile_config_ready: false,
            profile_integrity_error: None,
            profile_last_validated_at: None,
            profile_last_validation_error: None,
            added_at: 1,
            updated_at: 1,
            usage: Some(UsageSnapshot {
                fetched_at: 1,
                plan_type: None,
                five_hour: None,
                one_week: None,
                credits: None,
                reset_credits: None,
            }),
            usage_error: None,
            auth_refresh_blocked: false,
            auth_refresh_error: None,
            api_proxy_enabled: true,
        };

        assert_eq!(account.resolved_plan_type().as_deref(), Some("team"));
    }

    #[test]
    fn persisted_principal_id_keeps_same_workspace_different_users_separate() {
        let mut accounts = vec![
            StoredAccount {
                id: "first".to_string(),
                label: "first".to_string(),
                source_kind: Default::default(),
                principal_id: Some("first@example.com".to_string()),
                email: None,
                account_id: "workspace-1".to_string(),
                plan_type: Some("team".to_string()),
                auth_json: json!({ "kind": "legacy" }),
                api_base_url: None,
                api_key: None,
                model_name: None,
                balance_text: None,
                profile_auth_path: None,
                profile_config_path: None,
                profile_auth_ready: false,
                profile_config_ready: false,
                profile_integrity_error: None,
                profile_last_validated_at: None,
                profile_last_validation_error: None,
                added_at: 1,
                updated_at: 1,
                usage: None,
                usage_error: None,
                auth_refresh_blocked: false,
                auth_refresh_error: None,
                api_proxy_enabled: true,
            },
            StoredAccount {
                id: "second".to_string(),
                label: "second".to_string(),
                source_kind: Default::default(),
                principal_id: Some("second@example.com".to_string()),
                email: None,
                account_id: "workspace-1".to_string(),
                plan_type: Some("team".to_string()),
                auth_json: json!({ "kind": "legacy" }),
                api_base_url: None,
                api_key: None,
                model_name: None,
                balance_text: None,
                profile_auth_path: None,
                profile_config_path: None,
                profile_auth_ready: false,
                profile_config_ready: false,
                profile_integrity_error: None,
                profile_last_validated_at: None,
                profile_last_validation_error: None,
                added_at: 2,
                updated_at: 2,
                usage: None,
                usage_error: None,
                auth_refresh_blocked: false,
                auth_refresh_error: None,
                api_proxy_enabled: true,
            },
        ];

        let changed = dedupe_account_variants(&mut accounts);

        assert!(!changed);
        assert_eq!(accounts.len(), 2);
        assert_ne!(accounts[0].account_key(), accounts[1].account_key());
    }
}
