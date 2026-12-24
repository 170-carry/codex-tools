use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::io;
use std::io::IsTerminal;
use std::io::Write;
use std::path::Path;
use std::path::PathBuf;
use std::sync::Arc;

use clap::Parser;
use clap::Subcommand;
use serde::Serialize;
use tokio::sync::Mutex;

use crate::account_service;
use crate::app_paths;
use crate::auth;
use crate::cli;
use crate::models::mark_current_account_summary;
use crate::models::AccountSourceKind;
use crate::models::AccountSummary;
use crate::models::AccountsStore;
use crate::models::AuthJsonImportInput;
use crate::models::ImportAccountsResult;
use crate::models::StoredAccount;
use crate::profile_files;
use crate::project_switch;
use crate::provider_sync;
use crate::store;
use crate::token_usage;
use crate::usage;
use crate::utils;

const CLI_COMMANDS: &[&str] = &[
    "list", "switch", "login", "import", "export", "delete", "usage", "provider", "doctor",
    "report", "tui", "projects",
];

#[derive(Debug, Parser)]
#[command(
    name = "codex-tools",
    version,
    about = "Codex Tools CLI/TUI account manager"
)]
struct CliArgs {
    #[arg(long, global = true, value_name = "DIR")]
    data_dir: Option<PathBuf>,
    #[arg(long, global = true)]
    json: bool,
    #[arg(long, global = true, value_name = "DIR")]
    codex_home: Option<PathBuf>,
    #[command(subcommand)]
    command: CliCommand,
}

#[derive(Debug, Subcommand)]
enum CliCommand {
    /// List stored accounts.
    List {
        #[arg(long)]
        refresh: bool,
    },
    /// Switch ~/.codex/auth.json to one stored account.
    Switch {
        account: Option<String>,
        #[arg(long)]
        best: bool,
        #[arg(long)]
        launch: bool,
        #[arg(long, value_name = "DIR")]
        workspace: Option<PathBuf>,
        #[arg(long)]
        preserve_local_projects: bool,
        #[arg(long)]
        dry_run: bool,
        #[arg(long, requires = "preview_fingerprint")]
        accept_project_merge: bool,
        #[arg(long)]
        preview_fingerprint: Option<String>,
    },
    /// Run official `codex login`, then import the resulting auth.json.
    Login {
        #[arg(long)]
        label: Option<String>,
        #[arg(long)]
        device_auth: bool,
    },
    /// Import auth/account JSON files or the current ~/.codex/auth.json.
    Import {
        #[arg(value_name = "PATH")]
        paths: Vec<PathBuf>,
        #[arg(long)]
        current: bool,
        #[arg(long)]
        label: Option<String>,
    },
    /// Export stored accounts as JSON.
    Export {
        #[arg(value_name = "PATH")]
        output: Option<PathBuf>,
        #[arg(long, value_name = "ACCOUNT")]
        account: Option<String>,
    },
    /// Delete a stored account by list index, id, or label.
    Delete {
        #[arg(value_name = "ACCOUNT")]
        account: String,
        /// Skip the interactive confirmation prompt.
        #[arg(long)]
        yes: bool,
    },
    /// Refresh or show usage for stored accounts.
    Usage {
        account: Option<String>,
        #[arg(long)]
        cached: bool,
    },
    /// Inspect or repair Codex history provider metadata.
    Provider {
        #[command(subcommand)]
        command: ProviderCommand,
    },
    /// Recover an interrupted local-project switch while the desktop is stopped.
    Projects {
        #[command(subcommand)]
        command: ProjectCommand,
    },
    /// Check local paths, Codex CLI, auth files, and account store.
    Doctor,
    /// Print a fuller machine-readable diagnostic report.
    Report,
    /// Open a simple terminal account selector.
    Tui {
        #[arg(long)]
        refresh: bool,
    },
}

#[derive(Debug, Subcommand)]
enum ProjectCommand {
    Recover,
}

#[derive(Debug, Subcommand)]
enum ProviderCommand {
    /// Show current provider and local history metadata counts.
    Status,
    /// Rewrite local history metadata to the current or selected provider.
    Sync {
        #[arg(long)]
        provider: Option<String>,
    },
    /// Set config.toml model_provider, then sync local history metadata.
    Switch { provider: String },
    /// Restore the latest or selected provider-sync backup.
    Restore { backup_id: Option<String> },
    /// Remove older provider-sync backups.
    PruneBackups {
        #[arg(long, default_value_t = 10)]
        keep: usize,
    },
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct CliSwitchResult {
    account: AccountSummary,
    active_auth_path: String,
    active_config_path: String,
    launched_codex: bool,
    provider_sync_error: Option<String>,
    local_project_preservation: Option<crate::models::PreservationResult>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct CliLoginResult {
    import_result: ImportAccountsResult,
    account_count: usize,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct CliExportResult {
    account_count: usize,
    output_path: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct CliDeleteResult {
    account: AccountSummary,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct DoctorCheck {
    name: String,
    ok: bool,
    detail: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct DoctorReport {
    ok: bool,
    data_dir: String,
    store_path: String,
    codex_dir: Option<String>,
    codex_auth_path: Option<String>,
    codex_config_path: Option<String>,
    codex_cli_path: Option<String>,
    account_count: usize,
    active_account_id: Option<String>,
    current_account_key: Option<String>,
    checks: Vec<DoctorCheck>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct CliFullReport {
    doctor: DoctorReport,
    accounts: Vec<AccountSummary>,
    token_usage: Option<token_usage::CodexTokenUsageSnapshot>,
    token_usage_error: Option<String>,
}

pub(crate) fn try_run_from_env() -> bool {
    let args = env::args_os().collect::<Vec<_>>();
    if !is_cli_invocation(&args) {
        return false;
    }

    let code = run_from_os_args(args);
    std::process::exit(code);
}

pub(crate) fn run_from_env_or_exit() -> ! {
    let code = run_from_os_args(env::args_os().collect());
    std::process::exit(code);
}

fn is_cli_invocation(args: &[std::ffi::OsString]) -> bool {
    let Some(first) = args.get(1).and_then(|value| value.to_str()) else {
        return false;
    };

    first == "cli"
        || first == "--help"
        || first == "-h"
        || first == "--version"
        || first == "-V"
        || CLI_COMMANDS.contains(&first)
}

fn run_from_os_args(args: Vec<std::ffi::OsString>) -> i32 {
    let normalized_args = normalize_cli_args(args);
    let parsed = match CliArgs::try_parse_from(normalized_args) {
        Ok(value) => value,
        Err(error) => {
            let _ = error.print();
            return i32::from(error.exit_code());
        }
    };

    let runtime = match tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime,
        Err(error) => {
            eprintln!("error: 创建 CLI 运行时失败: {error}");
            return 1;
        }
    };

    match runtime.block_on(run_cli(parsed)) {
        Ok(()) => 0,
        Err(error) => {
            eprintln!("error: {error}");
            1
        }
    }
}

fn normalize_cli_args(mut args: Vec<std::ffi::OsString>) -> Vec<std::ffi::OsString> {
    if args.get(1).and_then(|value| value.to_str()) == Some("cli") {
        args.remove(1);
    }
    args
}

async fn run_cli(args: CliArgs) -> Result<(), String> {
    let store_path = resolve_store_path(args.data_dir.as_deref())?;
    match args.command {
        CliCommand::List { refresh } => {
            let accounts = if refresh {
                refresh_usage(&store_path, None).await?
            } else {
                account_summaries(&store::load_store_from_path(&store_path)?)
            };
            print_accounts(&accounts, args.json)
        }
        CliCommand::Switch {
            account,
            best,
            launch,
            workspace,
            preserve_local_projects,
            dry_run,
            accept_project_merge,
            preview_fingerprint,
        } => {
            let preserve =
                preserve_local_projects || dry_run || project_switch::enabled_at_path(&store_path)?;
            if !preserve && (accept_project_merge || preview_fingerprint.is_some()) {
                return Err("PROJECT_SHARING_DISABLED".into());
            }
            if preserve && dry_run {
                let paths = project_paths(&store_path, args.codex_home.as_deref())?;
                let (id, _) = resolve_preserve_target(&paths, account.as_deref(), best)?;
                return print_json(&project_switch::preview(&paths, &id)?);
            }
            let result = if preserve {
                switch_account_preserving_cli(
                    &store_path,
                    args.codex_home.as_deref(),
                    account.as_deref(),
                    best,
                    launch,
                    workspace.as_deref(),
                    accept_project_merge,
                    preview_fingerprint,
                )
                .await?
            } else {
                if args.codex_home.is_some() {
                    return Err(
                        "--codex-home for account switching requires --preserve-local-projects"
                            .into(),
                    );
                }
                switch_account(
                    &store_path,
                    account.as_deref(),
                    best,
                    launch,
                    workspace.as_deref(),
                )
                .await?
            };
            if args.json {
                print_json(&result)
            } else {
                println!(
                    "switched to {} ({})",
                    result.account.label,
                    utils::short_account(&result.account.account_id)
                );
                if result.launched_codex {
                    println!("launched codex app");
                }
                if let Some(preservation) = result.local_project_preservation.as_ref() {
                    println!(
                        "local projects: {} projects={} links={} unassigned={}",
                        preservation.status,
                        preservation.project_count,
                        preservation.thread_link_count,
                        preservation.unassigned_thread_count
                    );
                    if let Some(warning) = &preservation.warning {
                        eprintln!("warning: {warning}");
                    }
                }
                if let Some(error) = result.provider_sync_error.as_deref() {
                    eprintln!("warning: {error}");
                }
                Ok(())
            }
        }
        CliCommand::Login { label, device_auth } => {
            let result = login_account(&store_path, label, device_auth).await?;
            if args.json {
                print_json(&result)
            } else {
                println!(
                    "login imported {} account(s), updated {} account(s)",
                    result.import_result.imported_count, result.import_result.updated_count
                );
                print_failures(&result.import_result);
                Ok(())
            }
        }
        CliCommand::Import {
            paths,
            current,
            label,
        } => {
            let result = import_accounts(&store_path, paths, current, label).await?;
            if args.json {
                print_json(&result)
            } else {
                println!(
                    "imported {} account(s), updated {} account(s)",
                    result.imported_count, result.updated_count
                );
                print_failures(&result);
                Ok(())
            }
        }
        CliCommand::Export { output, account } => {
            let result = export_accounts(&store_path, output.as_deref(), account.as_deref())?;
            if result.output_path.is_none() {
                return Ok(());
            }
            if args.json {
                print_json(&result)
            } else if let Some(output_path) = result.output_path.as_deref() {
                println!(
                    "exported {} account(s) to {output_path}",
                    result.account_count
                );
                Ok(())
            } else {
                Ok(())
            }
        }
        CliCommand::Delete { account, yes } => {
            let result = delete_account(&store_path, &account, yes)?;
            if args.json {
                print_json(&result)
            } else {
                println!(
                    "deleted {} ({})",
                    result.account.label,
                    utils::short_account(&result.account.account_id)
                );
                Ok(())
            }
        }
        CliCommand::Usage { account, cached } => {
            let accounts = if cached {
                selected_summaries_from_store(
                    &store::load_store_from_path(&store_path)?,
                    account.as_deref(),
                )?
            } else {
                refresh_usage(&store_path, account.as_deref()).await?
            };
            print_accounts(&accounts, args.json)
        }
        CliCommand::Provider { command } => {
            run_provider_command(command, args.codex_home.as_deref(), args.json)
        }
        CliCommand::Projects {
            command: ProjectCommand::Recover,
        } => {
            let paths = project_paths(&store_path, args.codex_home.as_deref())?;
            let settings = project_switch::strict_store(&paths.store_path)?.settings;
            let mut lifecycle = project_switch::NativeLifecycle::new(
                &paths,
                settings.codex_launch_path.as_deref(),
                settings.launch_codex_as_admin,
                false,
            )?;
            let recovered = project_switch::recover(&paths, &mut lifecycle)?;
            print_json(&serde_json::json!({"recovered":recovered}))
        }
        CliCommand::Doctor => {
            let report = build_doctor_report(&store_path)?;
            if args.json {
                print_json(&report)
            } else {
                print_doctor_report(&report);
                Ok(())
            }
        }
        CliCommand::Report => {
            let report = build_full_report(&store_path)?;
            if args.json {
                print_json(&report)
            } else {
                print_doctor_report(&report.doctor);
                println!();
                print_accounts(&report.accounts, false)?;
                if let Some(token_usage) = report.token_usage.as_ref() {
                    println!();
                    println!(
                        "token_usage events={} files={} failed_paths={}",
                        token_usage.event_count,
                        token_usage.source_path_count,
                        token_usage.failed_path_count
                    );
                }
                if let Some(error) = report.token_usage_error.as_deref() {
                    println!("token_usage_error={error}");
                }
                Ok(())
            }
        }
        CliCommand::Tui { refresh } => {
            run_tui(&store_path, refresh, args.codex_home.as_deref()).await
        }
    }
}

fn resolve_store_path(data_dir: Option<&Path>) -> Result<PathBuf, String> {
    let data_dir = match data_dir {
        Some(path) => path.to_path_buf(),
        None => app_paths::app_data_dir_without_tauri()?,
    };
    Ok(store::account_store_path_from_data_dir(&data_dir))
}

fn account_summaries(store: &AccountsStore) -> Vec<AccountSummary> {
    let current_account_key = auth::current_auth_account_key();
    let current_variant_key = auth::current_auth_variant_key();
    account_summaries_for_keys(
        store,
        current_account_key.as_deref(),
        current_variant_key.as_deref(),
    )
}
fn account_summaries_for_keys(
    store: &AccountsStore,
    current_account_key: Option<&str>,
    current_variant_key: Option<&str>,
) -> Vec<AccountSummary> {
    let mut summaries = store
        .accounts
        .iter()
        .map(|account| account.to_summary(current_account_key, current_variant_key))
        .collect::<Vec<_>>();

    mark_current_account_summary(
        &mut summaries,
        current_account_key,
        store.settings.active_account_id.as_deref(),
    );

    summaries
}

fn account_summaries_in_home(
    store: &AccountsStore,
    home: &Path,
) -> Result<Vec<AccountSummary>, String> {
    let bytes = crate::store_lock::read_optional(&home.join("auth.json"))?
        .ok_or("PROJECT_SHARING_INVALID_STATE")?;
    let auth_json: serde_json::Value =
        serde_json::from_slice(&bytes).map_err(|_| "PROJECT_SHARING_INVALID_STATE")?;
    let key = auth::auth_account_key(&auth_json).ok_or("PROJECT_SHARING_UNSUPPORTED_IDENTITY")?;
    let variant = auth::auth_variant_key(&auth_json);
    Ok(account_summaries_for_keys(
        store,
        Some(&key),
        variant.as_deref(),
    ))
}
fn validate_tui_home(preserve: bool, refresh: bool, home: Option<&Path>) -> Result<(), String> {
    if home.is_some() && !preserve {
        return Err("--codex-home for TUI switching requires preserveLocalProjects".into());
    }
    if preserve && refresh && home.is_some() {
        return Err("--refresh with --codex-home is not supported in preserve TUI; refresh account usage separately".into());
    }
    Ok(())
}

fn selected_summaries_from_store(
    store: &AccountsStore,
    account_ref: Option<&str>,
) -> Result<Vec<AccountSummary>, String> {
    let summaries = account_summaries(store);
    if account_ref.is_none() {
        return Ok(summaries);
    }
    let selected = resolve_account_indices(store, &summaries, account_ref, false)?;
    Ok(selected
        .into_iter()
        .filter_map(|index| summaries.get(index).cloned())
        .collect())
}

async fn refresh_usage(
    store_path: &Path,
    account_ref: Option<&str>,
) -> Result<Vec<AccountSummary>, String> {
    let mut store = store::load_store_from_path(store_path)?;
    let base_summaries = account_summaries(&store);
    let target_indices = resolve_account_indices(&store, &base_summaries, account_ref, true)?;
    let refresh_lock = Arc::new(Mutex::new(()));
    let now = utils::now_unix_seconds();

    for index in target_indices {
        let Some(account) = store.accounts.get_mut(index) else {
            continue;
        };
        refresh_one_account_usage(account, &refresh_lock, now).await;
        if let Err(error) = profile_files::sync_account_profile_in_store_path(store_path, account) {
            account.profile_integrity_error = Some(error);
        }
    }

    store::save_store_to_path(store_path, &store)?;
    selected_summaries_from_store(&store, account_ref)
}

async fn refresh_one_account_usage(
    account: &mut StoredAccount,
    refresh_lock: &Arc<Mutex<()>>,
    now: i64,
) {
    if matches!(account.source_kind, AccountSourceKind::Relay) {
        return;
    }

    if account.auth_refresh_blocked {
        account.usage_error = account
            .auth_refresh_error
            .clone()
            .or_else(|| Some("工具保存的授权快照已失效，请重新登录授权。".to_string()));
        return;
    }

    if auth::auth_tokens_need_refresh(&account.auth_json) {
        match auth::refresh_chatgpt_auth_tokens_serialized(&account.auth_json, refresh_lock).await {
            Ok(refreshed) => {
                account.auth_json = refreshed;
                account.auth_refresh_blocked = false;
                account.auth_refresh_error = None;
            }
            Err(error) => {
                let message = normalize_cli_usage_error(&error);
                account.usage_error = Some(message.clone());
                if is_cli_auth_expired_error(&error) {
                    account.auth_refresh_blocked = true;
                    account.auth_refresh_error = Some(message);
                }
                account.updated_at = now;
                return;
            }
        }
    }

    match auth::extract_auth(&account.auth_json) {
        Ok(extracted) => {
            account.email = extracted.email.or_else(|| account.email.clone());
            account.plan_type = extracted.plan_type.or_else(|| account.plan_type.clone());
            match usage::fetch_usage_snapshot(&extracted.access_token, &extracted.account_id).await
            {
                Ok(snapshot) => {
                    account.plan_type = snapshot
                        .plan_type
                        .clone()
                        .or_else(|| account.plan_type.clone());
                    account.usage = Some(snapshot);
                    account.usage_error = None;
                }
                Err(error) => {
                    account.usage_error = Some(normalize_cli_usage_error(&error));
                }
            }
        }
        Err(error) => {
            account.usage_error = Some(normalize_cli_usage_error(&error));
        }
    }
    account.updated_at = now;
}

fn absolute_path(path: &Path) -> Result<PathBuf, String> {
    if path.is_absolute() {
        Ok(path.to_path_buf())
    } else {
        Ok(env::current_dir()
            .map_err(|_| "PROJECT_SHARING_IO")?
            .join(path))
    }
}
fn project_paths(
    store_path: &Path,
    codex_home: Option<&Path>,
) -> Result<project_switch::SwitchPaths, String> {
    let home = match codex_home {
        Some(path) => absolute_path(path)?,
        None => app_paths::codex_dir()?,
    };
    project_switch::SwitchPaths::new(home, absolute_path(store_path)?)
}
fn resolve_preserve_target(
    paths: &project_switch::SwitchPaths,
    account_ref: Option<&str>,
    best: bool,
) -> Result<(String, AccountsStore), String> {
    let store = project_switch::strict_store(&paths.store_path)?;
    let summaries = account_summaries_in_home(&store, &paths.codex_home)?;
    let index = resolve_single_account_index(&store, &summaries, account_ref, best)?;
    Ok((
        store
            .accounts
            .get(index)
            .ok_or("PROJECT_SHARING_INVALID_STATE")?
            .id
            .clone(),
        store,
    ))
}
#[allow(clippy::too_many_arguments)]
async fn switch_account_preserving_cli(
    store_path: &Path,
    codex_home: Option<&Path>,
    account_ref: Option<&str>,
    best: bool,
    launch: bool,
    workspace: Option<&Path>,
    accept: bool,
    fingerprint: Option<String>,
) -> Result<CliSwitchResult, String> {
    let paths = project_paths(store_path, codex_home)?;
    let (id, store) = resolve_preserve_target(&paths, account_ref, best)?;
    let mut lifecycle = project_switch::NativeLifecycle::new(
        &paths,
        store.settings.codex_launch_path.as_deref(),
        store.settings.launch_codex_as_admin,
        launch,
    )?;
    let mut prepared = project_switch::execute_with_refresh(
        &paths,
        &id,
        project_switch::SwitchOptions {
            accept_merge: accept,
            preview_fingerprint: fingerprint,
            target_auth: None,
        },
        &mut lifecycle,
    )
    .await?;
    let mut launched = false;
    if launch && prepared.result.status != "noOp" {
        match lifecycle.launch(&paths, workspace.and_then(Path::to_str)) {
            Ok(_) => {
                launched = true;
                project_switch::verify_after_launch(&paths, &mut prepared).await;
            }
            Err(_) => {
                prepared.result.status = "pending".into();
                prepared.result.warning = Some("PROJECT_SHARING_LAUNCH_FAILED".into());
            }
        }
    }
    let updated = project_switch::strict_store(&paths.store_path)?;
    let account = account_summaries_in_home(&updated, &paths.codex_home)?
        .into_iter()
        .find(|a| a.id == id)
        .ok_or("PROJECT_SHARING_INVALID_STATE")?;
    Ok(CliSwitchResult {
        account,
        active_auth_path: paths
            .codex_home
            .join("auth.json")
            .to_string_lossy()
            .into_owned(),
        active_config_path: paths
            .codex_home
            .join("config.toml")
            .to_string_lossy()
            .into_owned(),
        launched_codex: launched,
        provider_sync_error: None,
        local_project_preservation: Some(prepared.result),
    })
}

async fn switch_account(
    store_path: &Path,
    account_ref: Option<&str>,
    best: bool,
    launch: bool,
    workspace: Option<&Path>,
) -> Result<CliSwitchResult, String> {
    let paths = project_paths(store_path, None)?;
    let _desktop_switch_lock = project_switch::legacy_switch_lock(&paths)?;
    let mut store = store::load_store_from_path(store_path)?;
    let store_write_guard = store::begin_store_write(store_path, &store)?;
    let summaries = account_summaries(&store);
    let selected_index = resolve_single_account_index(&store, &summaries, account_ref, best)?;
    let refresh_lock = Arc::new(Mutex::new(()));

    {
        let account = store
            .accounts
            .get_mut(selected_index)
            .ok_or_else(|| "找不到要切换的账号".to_string())?;

        if matches!(account.source_kind, AccountSourceKind::Chatgpt)
            && auth::auth_tokens_need_refresh(&account.auth_json)
        {
            if account.auth_refresh_blocked {
                return Err(format!(
                    "切换账号前刷新登录令牌失败: {}",
                    account
                        .auth_refresh_error
                        .clone()
                        .unwrap_or_else(|| "工具保存的授权快照已失效，请重新登录授权。".to_string())
                ));
            }

            match auth::refresh_chatgpt_auth_tokens_serialized(&account.auth_json, &refresh_lock)
                .await
            {
                Ok(refreshed) => {
                    account.auth_json = refreshed;
                    account.auth_refresh_blocked = false;
                    account.auth_refresh_error = None;
                    account.updated_at = utils::now_unix_seconds();
                }
                Err(error) => {
                    return Err(format!(
                        "切换账号前刷新登录令牌失败: {}",
                        normalize_cli_usage_error(&error)
                    ));
                }
            }
        }

        profile_files::sync_account_profile_in_store_path(store_path, account)?;
        profile_files::apply_account_profile(account)?;
        store.settings.active_account_id = Some(account.id.clone());
    }

    let configured_codex_launch_path = store.settings.codex_launch_path.clone();
    store::save_store_with_guard(store_path, &store, &store_write_guard)?;
    let provider_sync_error = provider_sync::sync_current_provider(None)
        .err()
        .map(|error| format!("同步 Codex 历史 provider 元数据失败: {error}"));
    if launch {
        launch_codex(configured_codex_launch_path.as_deref(), workspace)?;
    }

    let summaries = account_summaries(&store);
    let account = summaries
        .get(selected_index)
        .cloned()
        .ok_or_else(|| "切换后读取账号摘要失败".to_string())?;
    Ok(CliSwitchResult {
        account,
        active_auth_path: app_paths::codex_auth_path()?.to_string_lossy().to_string(),
        active_config_path: app_paths::codex_config_path()?
            .to_string_lossy()
            .to_string(),
        launched_codex: launch,
        provider_sync_error,
        local_project_preservation: None,
    })
}

fn launch_codex(configured_path: Option<&str>, workspace: Option<&Path>) -> Result<(), String> {
    let mut command = cli::new_codex_command(configured_path)?;
    command.env("CODEX_HOME", app_paths::codex_dir()?);
    command.arg("app");
    if let Some(workspace) = workspace {
        command.arg(workspace);
    }
    command
        .spawn()
        .map_err(|error| format!("启动 codex app 失败: {error}"))?;
    Ok(())
}

fn delete_account(
    store_path: &Path,
    account_ref: &str,
    assume_yes: bool,
) -> Result<CliDeleteResult, String> {
    let mut store = store::load_store_from_path(store_path)?;
    let summaries = account_summaries(&store);
    let selected_index =
        resolve_single_account_index(&store, &summaries, Some(account_ref), false)?;
    let summary = summaries
        .get(selected_index)
        .cloned()
        .ok_or_else(|| "找不到要删除的账号".to_string())?;

    if !assume_yes {
        confirm_account_deletion(
            &summary.label,
            &summary.account_id,
            io::stdin().is_terminal(),
        )?;
    }

    store.delete_account_by_id(&summary.id)?;
    store::save_store_to_path(store_path, &store)?;
    if let Some(dir) = store_path.parent() {
        let _ = fs::remove_file(account_service::detection::preview_path(dir, &summary.id));
    }
    Ok(CliDeleteResult { account: summary })
}

fn confirm_account_deletion(
    label: &str,
    account_id: &str,
    interactive: bool,
) -> Result<(), String> {
    if !interactive {
        return Err("非交互终端删除账号需要显式传入 --yes 确认".to_string());
    }
    print!(
        "确认删除账号 {} ({})? [y/N]: ",
        label,
        utils::short_account(account_id)
    );
    io::stdout()
        .flush()
        .map_err(|error| format!("刷新终端输出失败: {error}"))?;
    let mut input = String::new();
    io::stdin()
        .read_line(&mut input)
        .map_err(|error| format!("读取终端输入失败: {error}"))?;
    if matches!(input.trim().to_ascii_lowercase().as_str(), "y" | "yes") {
        Ok(())
    } else {
        Err("已取消删除".to_string())
    }
}

async fn login_account(
    store_path: &Path,
    label: Option<String>,
    device_auth: bool,
) -> Result<CliLoginResult, String> {
    let store_before_login = store::load_store_from_path(store_path)?;
    let mut command = cli::new_codex_foreground_command(
        store_before_login.settings.codex_launch_path.as_deref(),
    )?;
    command.arg("login");
    if device_auth {
        command.arg("--device-auth");
    }
    let status = command
        .status()
        .map_err(|error| format!("启动 codex login 失败: {error}"))?;
    if !status.success() {
        return Err(format!("codex login 退出状态异常: {status}"));
    }

    let auth_json = auth::read_current_codex_auth()?;
    let content = serde_json::to_string(&auth_json)
        .map_err(|error| format!("序列化 codex login 结果失败: {error}"))?;
    let import_result = account_service::import_auth_json_accounts_into_store_path(
        store_path,
        vec![AuthJsonImportInput {
            source: "codex login".to_string(),
            content,
            label,
        }],
    )
    .await?;
    let account_count = store::load_store_from_path(store_path)?.accounts.len();
    Ok(CliLoginResult {
        import_result,
        account_count,
    })
}

async fn import_accounts(
    store_path: &Path,
    paths: Vec<PathBuf>,
    current: bool,
    label: Option<String>,
) -> Result<ImportAccountsResult, String> {
    let mut items = Vec::new();
    if current {
        let content = serde_json::to_string(&auth::read_current_codex_auth()?)
            .map_err(|error| format!("序列化当前 auth.json 失败: {error}"))?;
        items.push(AuthJsonImportInput {
            source: app_paths::codex_auth_path()?.to_string_lossy().to_string(),
            content,
            label: label.clone(),
        });
    }

    for path in expand_import_paths(paths)? {
        let content = fs::read_to_string(&path)
            .map_err(|error| format!("读取导入文件失败 {}: {error}", path.display()))?;
        items.push(AuthJsonImportInput {
            source: path.to_string_lossy().to_string(),
            content,
            label: label.clone(),
        });
    }

    account_service::import_auth_json_accounts_into_store_path(store_path, items).await
}

fn expand_import_paths(paths: Vec<PathBuf>) -> Result<Vec<PathBuf>, String> {
    let mut expanded = Vec::new();
    for path in paths {
        if path.is_file() {
            expanded.push(path);
            continue;
        }
        if path.is_dir() {
            let mut entries = fs::read_dir(&path)
                .map_err(|error| format!("读取导入目录失败 {}: {error}", path.display()))?
                .filter_map(Result::ok)
                .map(|entry| entry.path())
                .filter(|entry| {
                    entry.is_file()
                        && entry
                            .extension()
                            .and_then(|value| value.to_str())
                            .map(|value| value.eq_ignore_ascii_case("json"))
                            .unwrap_or(false)
                })
                .collect::<Vec<_>>();
            entries.sort();
            expanded.extend(entries);
            continue;
        }
        return Err(format!("导入路径不存在: {}", path.display()));
    }
    Ok(expanded)
}

fn export_accounts(
    store_path: &Path,
    output: Option<&Path>,
    account_ref: Option<&str>,
) -> Result<CliExportResult, String> {
    let mut store = store::load_store_from_path(store_path)?;
    if let Some(account_ref) = account_ref {
        let summaries = account_summaries(&store);
        let selected = resolve_account_indices(&store, &summaries, Some(account_ref), false)?;
        store.accounts = selected
            .into_iter()
            .filter_map(|index| store.accounts.get(index).cloned())
            .collect();
    }
    let account_count = store.accounts.len();
    let serialized = serde_json::to_string_pretty(&store)
        .map_err(|error| format!("序列化导出账号失败: {error}"))?;

    if let Some(output) = output {
        if let Some(parent) = output.parent() {
            fs::create_dir_all(parent)
                .map_err(|error| format!("创建导出目录失败 {}: {error}", parent.display()))?;
        }
        fs::write(output, serialized.as_bytes())
            .map_err(|error| format!("写入导出文件失败 {}: {error}", output.display()))?;
        let _ = utils::set_private_permissions(output);
        Ok(CliExportResult {
            account_count,
            output_path: Some(output.to_string_lossy().to_string()),
        })
    } else {
        println!("{serialized}");
        Ok(CliExportResult {
            account_count,
            output_path: None,
        })
    }
}

fn resolve_single_account_index(
    store: &AccountsStore,
    summaries: &[AccountSummary],
    account_ref: Option<&str>,
    best: bool,
) -> Result<usize, String> {
    if best {
        if account_ref.is_some() {
            return Err("不能同时使用账号参数和 --best".to_string());
        }
        return pick_best_account_index(&store.accounts);
    }

    let indices = resolve_account_indices(store, summaries, account_ref, false)?;
    match indices.as_slice() {
        [index] => Ok(*index),
        [] => Err("没有可切换的账号".to_string()),
        _ => Err("账号选择结果不唯一".to_string()),
    }
}

fn resolve_account_indices(
    store: &AccountsStore,
    summaries: &[AccountSummary],
    account_ref: Option<&str>,
    allow_all: bool,
) -> Result<Vec<usize>, String> {
    let Some(raw_ref) = account_ref.map(str::trim).filter(|value| !value.is_empty()) else {
        return if allow_all || !store.accounts.is_empty() {
            Ok((0..store.accounts.len()).collect())
        } else {
            Err("账号列表为空".to_string())
        };
    };

    if let Ok(display_index) = raw_ref.parse::<usize>() {
        if display_index > 0 && display_index <= store.accounts.len() {
            return Ok(vec![display_index - 1]);
        }
    }

    let exact = store
        .accounts
        .iter()
        .enumerate()
        .filter(|(_, account)| account_exact_match(account, raw_ref))
        .map(|(index, _)| index)
        .collect::<Vec<_>>();
    if exact.len() == 1 {
        return Ok(exact);
    }
    if exact.len() > 1 {
        return Err(format!(
            "账号匹配不唯一: {}",
            format_candidate_summaries(summaries, &exact)
        ));
    }

    let partial = store
        .accounts
        .iter()
        .enumerate()
        .filter(|(_, account)| account_partial_match(account, raw_ref))
        .map(|(index, _)| index)
        .collect::<Vec<_>>();
    if partial.len() == 1 {
        Ok(partial)
    } else if partial.is_empty() {
        Err(format!("找不到账号: {raw_ref}"))
    } else {
        Err(format!(
            "账号匹配不唯一: {}",
            format_candidate_summaries(summaries, &partial)
        ))
    }
}

fn account_exact_match(account: &StoredAccount, raw_ref: &str) -> bool {
    let account_key = account.account_key();
    account.id == raw_ref
        || account.account_id == raw_ref
        || account_key == raw_ref
        || account.label.eq_ignore_ascii_case(raw_ref)
        || account
            .email
            .as_deref()
            .map(|email| email.eq_ignore_ascii_case(raw_ref))
            .unwrap_or(false)
}

fn account_partial_match(account: &StoredAccount, raw_ref: &str) -> bool {
    let query = raw_ref.to_ascii_lowercase();
    let account_key = account.account_key().to_ascii_lowercase();
    account.id.to_ascii_lowercase().starts_with(&query)
        || account.account_id.to_ascii_lowercase().starts_with(&query)
        || account_key.starts_with(&query)
        || account.label.to_ascii_lowercase().contains(&query)
        || account
            .email
            .as_deref()
            .map(|email| email.to_ascii_lowercase().contains(&query))
            .unwrap_or(false)
}

fn pick_best_account_index(accounts: &[StoredAccount]) -> Result<usize, String> {
    accounts
        .iter()
        .enumerate()
        .min_by_key(|(_, account)| account_rank(account))
        .map(|(index, _)| index)
        .ok_or_else(|| "账号列表为空".to_string())
}

fn account_rank(account: &StoredAccount) -> (u8, u8, i64, i64, i64) {
    let blocked = u8::from(account.auth_refresh_blocked);
    let has_error = u8::from(account.usage_error.is_some());
    let five_hour = usage_percent_millis(
        account
            .usage
            .as_ref()
            .and_then(|usage| usage.five_hour.as_ref()),
    );
    let one_week = usage_percent_millis(
        account
            .usage
            .as_ref()
            .and_then(|usage| usage.one_week.as_ref()),
    );
    (blocked, has_error, one_week, five_hour, -account.updated_at)
}

fn usage_percent_millis(window: Option<&crate::models::UsageWindow>) -> i64 {
    window
        .map(|window| (window.used_percent * 1000.0).round() as i64)
        .unwrap_or(i64::MAX)
}

fn format_candidate_summaries(summaries: &[AccountSummary], indices: &[usize]) -> String {
    indices
        .iter()
        .filter_map(|index| summaries.get(*index).map(|summary| (*index + 1, summary)))
        .map(|(index, summary)| format!("{index}:{}:{}", summary.id, summary.label))
        .collect::<Vec<_>>()
        .join(", ")
}

fn build_doctor_report(store_path: &Path) -> Result<DoctorReport, String> {
    let data_dir = store_path
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."));
    let mut checks = Vec::new();

    let store_result = store::load_store_from_path(store_path);
    checks.push(DoctorCheck {
        name: "store".to_string(),
        ok: store_result.is_ok(),
        detail: store_result
            .as_ref()
            .map(|store| format!("{} account(s)", store.accounts.len()))
            .unwrap_or_else(|error| error.clone()),
    });
    let store = store_result.unwrap_or_default();

    let codex_dir = app_paths::codex_dir().ok();
    let auth_path = app_paths::codex_auth_path().ok();
    let config_path = app_paths::codex_config_path().ok();
    checks.push(path_check("dataDir", &data_dir, true));
    if let Some(path) = auth_path.as_ref() {
        checks.push(path_check("codexAuth", path, false));
    }
    if let Some(path) = config_path.as_ref() {
        checks.push(path_check("codexConfig", path, false));
    }

    let codex_cli = cli::new_codex_command(store.settings.codex_launch_path.as_deref())
        .map(|command| command.get_program().to_string_lossy().to_string());
    checks.push(DoctorCheck {
        name: "codexCli".to_string(),
        ok: codex_cli.is_ok(),
        detail: codex_cli
            .as_ref()
            .cloned()
            .unwrap_or_else(|error| error.clone()),
    });

    let current_account_key = auth::current_auth_account_key();
    let ok = checks.iter().all(|check| check.ok);
    Ok(DoctorReport {
        ok,
        data_dir: data_dir.to_string_lossy().to_string(),
        store_path: store_path.to_string_lossy().to_string(),
        codex_dir: codex_dir.map(|path| path.to_string_lossy().to_string()),
        codex_auth_path: auth_path.map(|path| path.to_string_lossy().to_string()),
        codex_config_path: config_path.map(|path| path.to_string_lossy().to_string()),
        codex_cli_path: codex_cli.ok(),
        account_count: store.accounts.len(),
        active_account_id: store.settings.active_account_id,
        current_account_key,
        checks,
    })
}

fn path_check(name: &str, path: &Path, directory: bool) -> DoctorCheck {
    let ok = if directory {
        path.is_dir()
    } else {
        path.is_file()
    };
    DoctorCheck {
        name: name.to_string(),
        ok,
        detail: path.to_string_lossy().to_string(),
    }
}

fn build_full_report(store_path: &Path) -> Result<CliFullReport, String> {
    let doctor = build_doctor_report(store_path)?;
    let accounts = store::load_store_from_path(store_path)
        .map(|store| account_summaries(&store))
        .unwrap_or_default();
    let (token_usage, token_usage_error) = match token_usage::collect_codex_token_usage_snapshot() {
        Ok(snapshot) => (Some(snapshot), None),
        Err(error) => (None, Some(error)),
    };
    Ok(CliFullReport {
        doctor,
        accounts,
        token_usage,
        token_usage_error,
    })
}

fn run_provider_command(
    command: ProviderCommand,
    codex_home: Option<&Path>,
    json: bool,
) -> Result<(), String> {
    match command {
        ProviderCommand::Status => {
            let status = provider_sync::get_status(codex_home)?;
            if json {
                print_json(&status)
            } else {
                print_provider_status(&status);
                Ok(())
            }
        }
        ProviderCommand::Sync { provider } => {
            let result = match provider {
                Some(provider) => provider_sync::sync_provider(codex_home, provider.as_str())?,
                None => provider_sync::sync_current_provider(codex_home)?,
            };
            if json {
                print_json(&result)
            } else {
                print_provider_sync_result(&result);
                Ok(())
            }
        }
        ProviderCommand::Switch { provider } => {
            let result = provider_sync::switch_provider(codex_home, provider.as_str())?;
            if json {
                print_json(&result)
            } else {
                print_provider_sync_result(&result);
                Ok(())
            }
        }
        ProviderCommand::Restore { backup_id } => {
            let result = provider_sync::restore_backup(codex_home, backup_id.as_deref())?;
            if json {
                print_json(&result)
            } else {
                println!(
                    "restored backup {} rollouts={} sqlite={}",
                    result.backup_id, result.restored_rollout_files, result.restored_sqlite
                );
                Ok(())
            }
        }
        ProviderCommand::PruneBackups { keep } => {
            let result = provider_sync::prune_backups(codex_home, keep)?;
            if json {
                print_json(&result)
            } else {
                println!("kept={} removed={}", result.kept, result.removed);
                Ok(())
            }
        }
    }
}

async fn run_tui(
    store_path: &Path,
    refresh: bool,
    codex_home: Option<&Path>,
) -> Result<(), String> {
    if !io::stdin().is_terminal() {
        return Err("TUI 需要在交互式终端中运行".to_string());
    }
    let preserve = project_switch::enabled_at_path(store_path)?;
    validate_tui_home(preserve, refresh, codex_home)?;
    let accounts = if preserve {
        let paths = project_paths(store_path, codex_home)?;
        if refresh {
            // No explicit home is permitted here: this is the existing,
            // explicitly requested refresh against the selected default home.
            refresh_usage(store_path, None).await?;
        }
        account_summaries_in_home(
            &project_switch::strict_store(store_path)?,
            &paths.codex_home,
        )?
    } else if refresh {
        refresh_usage(store_path, None).await?
    } else {
        account_summaries(&store::load_store_from_path(store_path)?)
    };
    print_accounts(&accounts, false)?;
    print!("选择账号序号: ");
    io::stdout()
        .flush()
        .map_err(|error| format!("刷新终端输出失败: {error}"))?;
    let mut input = String::new();
    io::stdin()
        .read_line(&mut input)
        .map_err(|error| format!("读取终端输入失败: {error}"))?;
    let selected = input.trim();
    if selected.is_empty() {
        return Err("未选择账号".to_string());
    }
    let result = if project_switch::enabled_at_path(store_path)? {
        let paths = project_paths(store_path, codex_home)?;
        let (id, _) = resolve_preserve_target(&paths, Some(selected), false)?;
        let preview = project_switch::preview(&paths, &id)?;
        print_json(&preview)?;
        let accept = if preview.requires_merge_confirmation {
            print!("Merge the target's local projects? [y/N]: ");
            io::stdout().flush().map_err(|_| "PROJECT_SHARING_IO")?;
            let mut answer = String::new();
            io::stdin()
                .read_line(&mut answer)
                .map_err(|_| "PROJECT_SHARING_IO")?;
            if !matches!(answer.trim(), "y" | "Y" | "yes") {
                return Err("PROJECT_SHARING_CONFIRMATION_REQUIRED".into());
            }
            true
        } else {
            false
        };
        switch_account_preserving_cli(
            store_path,
            codex_home,
            Some(selected),
            false,
            false,
            None,
            accept,
            Some(preview.preview_fingerprint),
        )
        .await?
    } else {
        if codex_home.is_some() {
            return Err("--codex-home for TUI switching requires preserveLocalProjects".into());
        }
        switch_account(store_path, Some(selected), false, false, None).await?
    };
    println!(
        "switched to {} ({})",
        result.account.label,
        utils::short_account(&result.account.account_id)
    );
    Ok(())
}

fn print_accounts(accounts: &[AccountSummary], json: bool) -> Result<(), String> {
    if json {
        return print_json(accounts);
    }
    println!(
        "{:<4} {:<1} {:<22} {:<28} {:<10} {:>8} {:>8} {}",
        "#", "*", "id", "label", "plan", "5h", "1w", "email/error"
    );
    for (index, account) in accounts.iter().enumerate() {
        let marker = if account.is_current { "*" } else { "" };
        let detail = account
            .usage_error
            .as_deref()
            .or(account.auth_refresh_error.as_deref())
            .or(account.email.as_deref())
            .unwrap_or("");
        println!(
            "{:<4} {:<1} {:<22} {:<28} {:<10} {:>8} {:>8} {}",
            index + 1,
            marker,
            utils::short_account(&account.account_id),
            truncate_cell(&account.label, 28),
            truncate_cell(account.plan_type.as_deref().unwrap_or("-"), 10),
            format_window_percent(
                account
                    .usage
                    .as_ref()
                    .and_then(|usage| usage.five_hour.as_ref())
            ),
            format_window_percent(
                account
                    .usage
                    .as_ref()
                    .and_then(|usage| usage.one_week.as_ref())
            ),
            detail
        );
    }
    Ok(())
}

fn print_provider_status(status: &provider_sync::ProviderStatus) {
    println!("codex_home={}", status.codex_home);
    println!(
        "current_provider={} source={}",
        status.current_provider.id, status.current_provider.source
    );
    if let Some(base_url) = status.current_provider.base_url.as_deref() {
        println!("openai_base_url={base_url}");
    }
    println!(
        "configured_providers={}",
        status.configured_providers.join(",")
    );
    println!(
        "rollouts.sessions={}",
        format_provider_counts(&status.rollout_counts.sessions)
    );
    println!(
        "rollouts.archived_sessions={}",
        format_provider_counts(&status.rollout_counts.archived_sessions)
    );
    println!(
        "encrypted_content.sessions={}",
        format_provider_counts(&status.encrypted_content_counts.sessions)
    );
    println!(
        "encrypted_content.archived_sessions={}",
        format_provider_counts(&status.encrypted_content_counts.archived_sessions)
    );
    if let Some(sqlite_counts) = status.sqlite_counts.as_ref() {
        println!(
            "sqlite.threads={} total={}",
            format_provider_counts(&sqlite_counts.threads),
            sqlite_counts.total_threads
        );
    } else {
        println!("sqlite.threads=<missing>");
    }
    if !status.unreadable_rollout_files.is_empty() {
        println!(
            "unreadable_rollout_files={}",
            status.unreadable_rollout_files.len()
        );
    }
    println!(
        "backups.available={} count={} latest={}",
        status.backup_summary.available,
        status.backup_summary.backup_count,
        status
            .backup_summary
            .latest_backup_id
            .as_deref()
            .unwrap_or("-")
    );
}

fn print_provider_sync_result(result: &provider_sync::ProviderSyncResult) {
    println!("provider={}", result.provider);
    println!(
        "rollout_files scanned={} changed={}",
        result.rollout_files_scanned, result.rollout_files_changed
    );
    println!(
        "sqlite present={} changed_threads={}",
        result.sqlite_present, result.sqlite_threads_changed
    );
    if let Some(path) = result.backup_path.as_deref() {
        println!(
            "backup id={} path={}",
            result.backup_id.as_deref().unwrap_or("-"),
            path
        );
    }
    println!(
        "encrypted_content.sessions={}",
        format_provider_counts(&result.encrypted_content_counts.sessions)
    );
    println!(
        "encrypted_content.archived_sessions={}",
        format_provider_counts(&result.encrypted_content_counts.archived_sessions)
    );
    if !result.unreadable_rollout_files.is_empty() {
        println!(
            "unreadable_rollout_files={}",
            result.unreadable_rollout_files.len()
        );
    }
}

fn print_doctor_report(report: &DoctorReport) {
    println!("ok={}", report.ok);
    println!("data_dir={}", report.data_dir);
    println!("store_path={}", report.store_path);
    println!("account_count={}", report.account_count);
    if let Some(codex_cli_path) = report.codex_cli_path.as_deref() {
        println!("codex_cli={codex_cli_path}");
    }
    for check in &report.checks {
        println!("check.{}={} {}", check.name, check.ok, check.detail);
    }
}

fn print_failures(result: &ImportAccountsResult) {
    for failure in &result.failures {
        eprintln!("failed {}: {}", failure.source, failure.error);
    }
}

fn print_json<T: Serialize + ?Sized>(value: &T) -> Result<(), String> {
    let serialized = serde_json::to_string_pretty(value)
        .map_err(|error| format!("序列化 JSON 失败: {error}"))?;
    println!("{serialized}");
    Ok(())
}

fn format_window_percent(window: Option<&crate::models::UsageWindow>) -> String {
    window
        .map(|window| format!("{:.0}%", window.used_percent))
        .unwrap_or_else(|| "-".to_string())
}

fn format_provider_counts(counts: &BTreeMap<String, u64>) -> String {
    if counts.is_empty() {
        return "-".to_string();
    }
    counts
        .iter()
        .map(|(provider, count)| format!("{provider}:{count}"))
        .collect::<Vec<_>>()
        .join(",")
}

fn truncate_cell(value: &str, max_chars: usize) -> String {
    if value.chars().count() <= max_chars {
        return value.to_string();
    }
    let keep = max_chars.saturating_sub(1);
    let mut text = value.chars().take(keep).collect::<String>();
    text.push('…');
    text
}

fn normalize_cli_usage_error(raw_error: &str) -> String {
    let normalized = raw_error.to_ascii_lowercase();
    if normalized.contains("deactivated_workspace") {
        return "该账号已被踢出 team 组织，请重新授权后再刷新。".to_string();
    }
    if normalized.contains("your openai account has been deactivated")
        || normalized.contains("account has been deactivated")
        || normalized.contains("account deactivated")
        || normalized.contains("deactivated_user")
    {
        return "账号被封禁，请检查邮箱".to_string();
    }
    if is_cli_auth_expired_error(raw_error) {
        return "工具保存的授权快照已失效，请重新登录授权。".to_string();
    }
    raw_error.to_string()
}

fn is_cli_auth_expired_error(raw_error: &str) -> bool {
    let normalized = raw_error.to_ascii_lowercase();
    (normalized.contains("invalid_grant")
        && (normalized.contains("refresh")
            || normalized.contains("expired")
            || normalized.contains("revoked")
            || normalized.contains("invalid")))
        || normalized.contains("refresh_token_reused")
        || normalized.contains("provided authentication token is expired")
        || normalized
            .contains("your refresh token has already been used to generate a new access token")
        || normalized.contains("refresh token expired")
        || normalized.contains("refresh_token expired")
        || normalized.contains("expired refresh token")
        || normalized.contains("refresh token is expired")
        || normalized.contains("refresh token revoked")
        || normalized.contains("refresh_token_revoked")
        || normalized.contains("invalid refresh token")
        || normalized.contains("please try signing in again")
        || normalized.contains("token is expired")
        || normalized.contains("auth.json 缺少 refresh_token")
}

#[cfg(test)]
mod tests {
    use super::confirm_account_deletion;
    use super::delete_account;
    use super::is_cli_invocation;
    use crate::models::AccountsStore;
    use crate::models::StoredAccount;
    use crate::store;
    use serde_json::json;
    use std::ffi::OsString;
    use std::fs;
    use std::path::Path;
    use std::path::PathBuf;
    use uuid::Uuid;

    #[test]
    fn detects_direct_and_prefixed_cli_invocations() {
        assert!(is_cli_invocation(&[
            OsString::from("codex-tools"),
            OsString::from("cli"),
            OsString::from("list"),
        ]));
        assert!(is_cli_invocation(&[
            OsString::from("codex-tools"),
            OsString::from("list"),
        ]));
        assert!(is_cli_invocation(&[
            OsString::from("codex-tools"),
            OsString::from("provider"),
        ]));
        assert!(is_cli_invocation(&[
            OsString::from("codex-tools"),
            OsString::from("delete"),
        ]));
        assert!(!is_cli_invocation(&[OsString::from("codex-tools")]));
    }

    fn temp_store_path() -> PathBuf {
        let dir = std::env::temp_dir().join(format!("codex-tools-cli-test-{}", Uuid::new_v4()));
        fs::create_dir_all(&dir).expect("create temp dir");
        dir.join("accounts.json")
    }

    fn cleanup_store(path: &Path) {
        if let Some(dir) = path.parent() {
            let _ = fs::remove_dir_all(dir);
        }
    }

    #[test]
    fn project_sharing_cli_accepts_preview_and_recovery_flags() {
        use clap::Parser;
        assert!(super::CliArgs::try_parse_from([
            "codex-tools",
            "--codex-home",
            "/synthetic/codex",
            "switch",
            "b",
            "--preserve-local-projects",
            "--dry-run"
        ])
        .is_ok());
        assert!(super::CliArgs::try_parse_from([
            "codex-tools",
            "switch",
            "b",
            "--preserve-local-projects",
            "--accept-project-merge",
            "--preview-fingerprint",
            "synthetic"
        ])
        .is_ok());
        assert!(super::CliArgs::try_parse_from(["codex-tools", "projects", "recover"]).is_ok());
    }

    fn sample_account(id: &str, label: &str, account_id: &str) -> StoredAccount {
        StoredAccount {
            id: id.to_string(),
            label: label.to_string(),
            source_kind: Default::default(),
            principal_id: Some(format!("{label}@example.com")),
            email: Some(format!("{label}@example.com")),
            account_id: account_id.to_string(),
            plan_type: Some("plus".to_string()),
            auth_json: json!({ "kind": label }),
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
            added_at: 0,
            updated_at: 0,
            usage: None,
            usage_error: None,
            auth_refresh_blocked: false,
            auth_refresh_error: None,
            api_proxy_enabled: true,
        }
    }

    fn store_with_accounts(accounts: Vec<StoredAccount>, active_id: Option<&str>) -> AccountsStore {
        let mut store = AccountsStore {
            accounts,
            ..AccountsStore::default()
        };
        store.settings.active_account_id = active_id.map(str::to_string);
        store
    }

    #[test]
    fn delete_account_by_display_index_removes_entry_and_clears_active() {
        let path = temp_store_path();
        let store = store_with_accounts(
            vec![
                sample_account("id-alpha", "alpha", "acct-alpha-0001"),
                sample_account("id-beta", "beta", "acct-beta-00002"),
            ],
            Some("id-alpha"),
        );
        store::save_store_to_path(&path, &store).expect("save store");

        let result = delete_account(&path, "1", true).expect("delete first account");
        assert_eq!(result.account.id, "id-alpha");

        let store = store::load_store_from_path(&path).expect("load store");
        assert_eq!(store.accounts.len(), 1);
        assert_eq!(store.accounts[0].id, "id-beta");
        assert_eq!(store.settings.active_account_id, None);

        cleanup_store(&path);
    }

    #[test]
    fn delete_account_keeps_active_when_other_account_removed() {
        let path = temp_store_path();
        let store = store_with_accounts(
            vec![
                sample_account("id-alpha", "alpha", "acct-alpha-0001"),
                sample_account("id-beta", "beta", "acct-beta-00002"),
            ],
            Some("id-beta"),
        );
        store::save_store_to_path(&path, &store).expect("save store");

        delete_account(&path, "1", true).expect("delete first account");

        let store = store::load_store_from_path(&path).expect("load store");
        assert_eq!(store.accounts.len(), 1);
        assert_eq!(store.settings.active_account_id.as_deref(), Some("id-beta"));

        cleanup_store(&path);
    }

    #[test]
    fn delete_account_with_duplicate_account_id_requires_unique_ref() {
        let path = temp_store_path();
        let store = store_with_accounts(
            vec![
                sample_account("id-dup-a", "dup-a", "acct-duplicate-01"),
                sample_account("id-dup-b", "dup-b", "acct-duplicate-01"),
            ],
            None,
        );
        store::save_store_to_path(&path, &store).expect("save store");

        let error = delete_account(&path, "acct-duplicate-01", true)
            .expect_err("duplicate account_id should be ambiguous");
        assert!(error.contains("账号匹配不唯一"));

        let result = delete_account(&path, "id-dup-a", true).expect("delete by internal id");
        assert_eq!(result.account.id, "id-dup-a");

        let store = store::load_store_from_path(&path).expect("load store");
        assert_eq!(store.accounts.len(), 1);
        assert_eq!(store.accounts[0].id, "id-dup-b");

        cleanup_store(&path);
    }

    #[test]
    fn delete_account_rejects_unknown_ref() {
        let path = temp_store_path();
        let store = store_with_accounts(
            vec![sample_account("id-alpha", "alpha", "acct-alpha-0001")],
            None,
        );
        store::save_store_to_path(&path, &store).expect("save store");

        let error = delete_account(&path, "missing", true).expect_err("unknown ref should fail");
        assert!(error.contains("找不到账号"));

        let store = store::load_store_from_path(&path).expect("load store");
        assert_eq!(store.accounts.len(), 1);

        cleanup_store(&path);
    }

    #[test]
    fn delete_account_requires_yes_in_non_interactive_terminal() {
        let error = confirm_account_deletion("alpha", "acct-alpha-0001", false)
            .expect_err("non-interactive delete should require --yes");
        assert!(error.contains("--yes"));
    }
    fn explicit_home_test_auth(id: &str) -> serde_json::Value {
        use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
        let claims = json!({"exp":4102444800u64,"https://api.openai.com/auth":{"chatgpt_user_id":format!("synthetic-user-{id}"),"chatgpt_account_id":format!("synthetic-account-{id}")}});
        let token = format!(
            "synthetic.{}.signature",
            URL_SAFE_NO_PAD.encode(serde_json::to_vec(&claims).unwrap())
        );
        json!({"tokens":{"access_token":token,"id_token":token,"account_id":format!("synthetic-account-{id}")}})
    }
    #[test]
    fn preserve_summaries_read_only_the_explicit_auth_home() {
        let path = temp_store_path();
        let root = path.parent().unwrap();
        let first = root.join("synthetic-home-a");
        let second = root.join("synthetic-home-b");
        fs::create_dir(&first).unwrap();
        fs::create_dir(&second).unwrap();
        let mut accounts = Vec::new();
        for (id, home) in [("a", &first), ("b", &second)] {
            let auth = explicit_home_test_auth(id);
            fs::write(home.join("auth.json"), serde_json::to_vec(&auth).unwrap()).unwrap();
            let extracted = crate::auth::extract_auth(&auth).unwrap();
            let mut account = sample_account(id, id, &extracted.account_id);
            account.principal_id = Some(extracted.principal_id);
            account.auth_json = auth;
            accounts.push(account);
        }
        let store = store_with_accounts(accounts, Some("b"));
        let a = super::account_summaries_in_home(&store, &first).unwrap();
        let b = super::account_summaries_in_home(&store, &second).unwrap();
        assert!(a[0].is_current && !a[1].is_current);
        assert!(!b[0].is_current && b[1].is_current);
        fs::remove_file(first.join("auth.json")).unwrap();
        assert!(
            super::account_summaries_in_home(&store, &first).is_err(),
            "missing explicit auth cannot fall back to default home"
        );
        cleanup_store(&path);
    }
    #[test]
    fn preserve_tui_rejects_only_unisolated_refresh_home_combinations() {
        let home = Path::new("/synthetic-explicit-home");
        assert!(super::validate_tui_home(true, true, Some(home)).is_err());
        assert!(super::validate_tui_home(true, true, None).is_ok());
        assert!(super::validate_tui_home(true, false, Some(home)).is_ok());
        assert!(super::validate_tui_home(false, false, Some(home)).is_err());
    }
    #[tokio::test]
    async fn ordinary_switch_with_explicit_home_is_rejected_before_active_writes() {
        use clap::Parser;
        let path = temp_store_path();
        let root = path.parent().unwrap();
        let home = root.join("synthetic-explicit-home");
        fs::create_dir(&home).unwrap();
        fs::write(home.join("auth.json"), b"synthetic unchanged auth").unwrap();
        let mut ordinary_store = AccountsStore::default();
        ordinary_store.settings.preserve_local_projects = false;
        store::save_store_to_path(&path, &ordinary_store).unwrap();
        let before = fs::read(&path).unwrap();
        let args = super::CliArgs::try_parse_from([
            "codex-tools",
            "--data-dir",
            root.to_str().unwrap(),
            "--codex-home",
            home.to_str().unwrap(),
            "switch",
            "synthetic",
        ])
        .unwrap();
        let error = super::run_cli(args).await.unwrap_err();
        assert!(error.contains("--codex-home"));
        assert_eq!(before, fs::read(&path).unwrap());
        assert_eq!(
            fs::read(home.join("auth.json")).unwrap(),
            b"synthetic unchanged auth"
        );
        cleanup_store(&path);
    }
}
