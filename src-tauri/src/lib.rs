mod account_switch;
mod antigravity;
#[cfg(target_os = "macos")]
mod macos_desktop;
#[cfg(target_os = "macos")]
use macos_desktop::process::{is_macos_app_running_with_home, stop_running_macos_codex_processes};
#[cfg(all(test, target_os = "macos"))]
use macos_desktop::{
    launch::{macos_codex_open_args, wait_for_macos_codex_launch_with_probe},
    process::{
        collect_descendant_process_ids, effective_codex_home_from_environment,
        macos_app_bundle_for_main_executable, macos_codex_main_app_bundle_for_executable,
    },
};
mod account_service;
mod app_paths;
mod auth;
mod authorization_apps;
mod claude;
mod cli;
mod cloudflared_service;
mod command_line;
mod desktop_project_state;
mod editor_apps;
mod github_star;
mod i18n;
mod models;
mod opencode;
mod profile_files;
mod project_switch;
mod provider_sync;
pub mod proxy_daemon;
mod proxy_service;
mod remote_build_manifest;
mod remote_service;
mod settings_service;
mod state;
mod store;
mod store_lock;
#[cfg(target_os = "windows")]
mod switch_timing;
mod token_usage;
mod tray;
mod tray_visual;
mod usage;
mod usage_archive;
mod utils;
mod window_state;
#[cfg(target_os = "windows")]
mod windows_desktop_lifecycle;
#[cfg(target_os = "windows")]
mod windows_taskbar_widget;
#[cfg(target_os = "windows")]
mod windows_tray_icon;

use std::io::ErrorKind;
use std::io::Read;
use std::io::Write;
use std::net::TcpListener;
use std::net::TcpStream;
use std::process::Command;
use std::thread;
use std::time::Duration;
use std::time::SystemTime;
use std::time::UNIX_EPOCH;

use rfd::FileDialog;
use tauri::AppHandle;
use tauri::Emitter;
use tauri::Manager;
use tauri::State;
use tauri::WindowEvent;

use models::AccountSummary;
use models::AccountsStore;
use models::ApiProxyKey;
use models::ApiProxyKeyUsageLogEntry;
use models::ApiProxyStatus;
use models::ApiProxyUsageStats;
use models::AppSettings;
use models::AppSettingsPatch;
use models::AuthJsonImportInput;
use models::CloudflaredStatus;
use models::CreateApiAccountInput;
use models::CreateApiProxyKeyInput;
use models::DeleteCodexSessionResult;
use models::DeployRemoteProxyInput;
use models::EditorAppId;
use models::ImportAccountsResult;
use models::InstalledEditorApp;
use models::OauthCallbackFinishedEvent;
use models::PreparedOauthLogin;
use models::RemoteProxyStatus;
use models::RemoteServerConfig;
use models::StartCloudflaredTunnelInput;
use models::StoredAccount;
use models::SwitchAccountResult;
use models::TestApiAccountConnectionInput;
use models::TestApiAccountConnectionResult;
use models::UpdateApiProxyKeyInput;
use state::AppState;
use state::OauthCallbackListenerHandle;
#[cfg(target_os = "windows")]
use utils::new_background_command;

const OAUTH_CALLBACK_FINISHED_EVENT: &str = "oauth-callback-finished";
const APP_MENU_OPEN_SETTINGS_EVENT: &str = "app-menu-open-settings";
const APP_MENU_CHECK_UPDATE_EVENT: &str = "app-menu-check-update";
const PERIODIC_USAGE_REFRESHED_EVENT: &str = "periodic-usage-refreshed";
#[cfg(all(target_os = "macos", debug_assertions))]
const APP_MENU_OPEN_QUOTA_ONBOARDING_EVENT: &str = "app-menu-open-quota-onboarding";
const CODEX_COST_ANALYTICS_PROGRESS_EVENT: &str = "codex-cost-analytics-progress";
const MAIN_WINDOW_VISIBILITY_CHANGED_EVENT: &str = "main-window-visibility-changed";
const CODEX_COST_ANALYTICS_CACHE_FILE: &str = "codex-cost-analytics-cache.json";
const APP_MENU_SETTINGS_ID: &str = "app_menu_settings";
const APP_MENU_CHECK_UPDATES_ID: &str = "app_menu_check_updates";
#[cfg(all(target_os = "macos", debug_assertions))]
const APP_MENU_OPEN_QUOTA_ONBOARDING_ID: &str = "app_menu_open_quota_onboarding";
const PERIODIC_USAGE_REFRESH_INTERVAL_SECS: u64 = 60;
const PENDING_AUTH_OPERATION_MESSAGE: &str = "已有账号授权流程正在进行，请先完成或取消后再操作。";

#[cfg(target_os = "macos")]
const APP_MENU_ABOUT_ICON: tauri::image::Image<'_> = tauri::include_image!("./icons/icon.png");

fn escape_html(input: &str) -> String {
    input
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

fn write_oauth_html_response(
    stream: &mut std::net::TcpStream,
    status_line: &str,
    title: &str,
    detail: &str,
) {
    let body = format!(
        "<!doctype html><html lang=\"zh-CN\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width, initial-scale=1\"><title>{}</title><style>body{{margin:0;padding:32px;font-family:-apple-system,BlinkMacSystemFont,'Segoe UI',sans-serif;background:#f4f7fb;color:#152033}}main{{max-width:560px;margin:0 auto;padding:24px;border-radius:20px;background:#fff;box-shadow:0 14px 34px rgba(21,32,51,.08)}}h1{{margin:0 0 10px;font-size:24px;line-height:1.2}}p{{margin:0;color:#52627b;line-height:1.6;word-break:break-word}}</style></head><body><main><h1>{}</h1><p>{}</p></main></body></html>",
        escape_html(title),
        escape_html(title),
        escape_html(detail)
    );
    let response = format!(
        "HTTP/1.1 {status_line}\r\nContent-Type: text/html; charset=utf-8\r\nCache-Control: no-store\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        body.len(),
        body
    );
    let _ = stream.write_all(response.as_bytes());
    let _ = stream.flush();
}

fn read_oauth_request_path(stream: &mut std::net::TcpStream) -> Result<String, String> {
    stream
        .set_read_timeout(Some(Duration::from_secs(4)))
        .map_err(|error| format!("设置 OAuth 回调读取超时失败: {error}"))?;
    let mut buffer = [0_u8; 8192];
    let bytes_read = stream
        .read(&mut buffer)
        .map_err(|error| format!("读取 OAuth 回调请求失败: {error}"))?;
    if bytes_read == 0 {
        return Err("OAuth 回调连接已关闭".to_string());
    }

    let request = String::from_utf8_lossy(&buffer[..bytes_read]);
    let request_line = request
        .lines()
        .next()
        .ok_or_else(|| "OAuth 回调请求为空".to_string())?;
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or_default();
    if method != "GET" {
        return Err(format!("不支持的 OAuth 回调请求方法: {method}"));
    }

    parts
        .next()
        .map(ToString::to_string)
        .ok_or_else(|| "OAuth 回调请求缺少路径".to_string())
}

fn build_oauth_callback_url(redirect_uri: &str, path: &str) -> Result<String, String> {
    let mut callback_url = reqwest::Url::parse(redirect_uri)
        .map_err(|error| format!("OAuth redirect_uri 无效: {error}"))?;
    let request_url = reqwest::Url::parse(&format!("http://localhost{path}"))
        .map_err(|error| format!("OAuth 回调路径无效: {error}"))?;
    callback_url.set_path(request_url.path());
    callback_url.set_query(request_url.query());
    callback_url.set_fragment(request_url.fragment());
    Ok(callback_url.to_string())
}

fn bind_oauth_callback_listener(preferred_port: u16) -> Result<(Vec<TcpListener>, u16), String> {
    match bind_oauth_callback_listener_on_port(preferred_port) {
        Ok(listeners) => return Ok((listeners, preferred_port)),
        Err(error) if error.kind() == ErrorKind::AddrInUse => {
            cancel_oauth_listener_on_port(preferred_port);
            for _ in 0..10 {
                thread::sleep(Duration::from_millis(100));
                match bind_oauth_callback_listener_on_port(preferred_port) {
                    Ok(listeners) => return Ok((listeners, preferred_port)),
                    Err(retry_error) if retry_error.kind() == ErrorKind::AddrInUse => {}
                    Err(retry_error) => {
                        return Err(format!(
                            "无法启动 OAuth 回调监听 localhost:{preferred_port}: {retry_error}"
                        ));
                    }
                }
            }

            let (fallback, port) = bind_oauth_callback_listener_on_ephemeral().map_err(
                |fallback_error| {
                    format!(
                        "无法启动 OAuth 回调监听 localhost:{preferred_port}: {error}；自动回退到空闲端口也失败: {fallback_error}"
                    )
                },
            )?;
            log::warn!(
                "OAuth 回调默认端口 {} 已占用，已自动回退到本地空闲端口 {}",
                preferred_port,
                port
            );
            Ok((fallback, port))
        }
        Err(error) => Err(format!(
            "无法启动 OAuth 回调监听 localhost:{preferred_port}: {error}"
        )),
    }
}

fn bind_oauth_callback_listener_on_port(port: u16) -> std::io::Result<Vec<TcpListener>> {
    let ipv4 = TcpListener::bind(("127.0.0.1", port))?;
    let mut listeners = vec![ipv4];
    if let Some(ipv6) = bind_optional_oauth_ipv6_listener(port)? {
        listeners.push(ipv6);
    }
    Ok(listeners)
}

fn bind_oauth_callback_listener_on_ephemeral() -> std::io::Result<(Vec<TcpListener>, u16)> {
    let mut last_error = None;
    for _ in 0..10 {
        let ipv4 = TcpListener::bind(("127.0.0.1", 0))?;
        let port = ipv4.local_addr()?.port();
        let mut listeners = vec![ipv4];
        match bind_optional_oauth_ipv6_listener(port) {
            Ok(Some(ipv6)) => {
                listeners.push(ipv6);
                return Ok((listeners, port));
            }
            Ok(None) => return Ok((listeners, port)),
            Err(error) if error.kind() == ErrorKind::AddrInUse => {
                last_error = Some(error);
            }
            Err(error) => return Err(error),
        }
    }

    Err(last_error.unwrap_or_else(|| {
        std::io::Error::new(ErrorKind::AddrInUse, "无法找到可用的 OAuth 回调端口")
    }))
}

fn bind_optional_oauth_ipv6_listener(port: u16) -> std::io::Result<Option<TcpListener>> {
    match TcpListener::bind(("::1", port)) {
        Ok(listener) => Ok(Some(listener)),
        Err(error)
            if matches!(
                error.kind(),
                ErrorKind::AddrNotAvailable | ErrorKind::Unsupported
            ) =>
        {
            log::warn!("当前系统无法监听 IPv6 OAuth 回调 ::1:{port}: {error}");
            Ok(None)
        }
        Err(error) => Err(error),
    }
}

fn cancel_oauth_listener_on_port(port: u16) {
    for host in ["127.0.0.1", "::1"] {
        if let Err(error) = send_oauth_cancel_request(host, port) {
            log::debug!("取消旧 OAuth 回调监听 {host}:{port} 失败: {error}");
        }
    }
}

fn send_oauth_cancel_request(host: &str, port: u16) -> std::io::Result<()> {
    let address = if host == "::1" {
        format!("[::1]:{port}")
    } else {
        format!("{host}:{port}")
    };
    let mut stream = TcpStream::connect_timeout(
        &address
            .parse()
            .map_err(|error| std::io::Error::new(ErrorKind::InvalidInput, error))?,
        Duration::from_millis(350),
    )?;
    stream.set_read_timeout(Some(Duration::from_millis(350)))?;
    stream.set_write_timeout(Some(Duration::from_millis(350)))?;
    stream.write_all(b"GET /cancel HTTP/1.1\r\n")?;
    stream.write_all(format!("Host: {address}\r\n").as_bytes())?;
    stream.write_all(b"Connection: close\r\n\r\n")?;
    let mut buffer = [0_u8; 64];
    let _ = stream.read(&mut buffer);
    Ok(())
}

async fn stop_oauth_callback_listener(state: &AppState) {
    let handle = {
        let mut guard = state.oauth_listener.lock().await;
        guard.take()
    };

    let Some(mut handle) = handle else {
        return;
    };

    if let Some(shutdown_tx) = handle.shutdown_tx.take() {
        let _ = shutdown_tx.send(());
    }

    if let Some(task) = handle.task.take() {
        let _ = tauri::async_runtime::spawn_blocking(move || {
            let _ = task.join();
        })
        .await;
    }
}

async fn clear_pending_oauth_if_matches(state: &AppState, expected_state: &str) {
    let mut guard = state.pending_oauth_login.lock().await;
    if guard
        .as_ref()
        .is_some_and(|pending| pending.state.as_str() == expected_state)
    {
        *guard = None;
    }
}

async fn ensure_no_pending_auth_operation(state: &AppState) -> Result<(), String> {
    // OAuth 等待回调期间不长时间持有 auth_operation_lock，因此入口处显式阻断其它 auth 写操作。
    if state.pending_oauth_login.lock().await.is_some() {
        return Err(PENDING_AUTH_OPERATION_MESSAGE.to_string());
    }
    Ok(())
}

async fn import_oauth_auth_json(
    app: &AppHandle,
    state: &AppState,
    auth_json: serde_json::Value,
    source: &str,
) -> Result<ImportAccountsResult, String> {
    let serialized = serde_json::to_string(&auth_json)
        .map_err(|error| format!("序列化 OAuth 登录结果失败: {error}"))?;
    let result = account_service::import_auth_json_accounts_internal(
        app,
        state,
        vec![AuthJsonImportInput {
            source: source.to_string(),
            content: serialized,
            label: None,
        }],
    )
    .await?;

    if result.imported_count > 0 || result.updated_count > 0 {
        let _ = tray::refresh_usage_surfaces_snapshot(app);
    }

    Ok(result)
}

async fn complete_oauth_login_internal(
    app: &AppHandle,
    state: &AppState,
    callback_url: &str,
) -> Result<ImportAccountsResult, String> {
    let _auth_guard = state.auth_operation_lock.lock().await;
    let pending = {
        let guard = state.pending_oauth_login.lock().await;
        guard
            .clone()
            .ok_or_else(|| "请先打开授权页面".to_string())?
    };

    let auth_json = auth::complete_oauth_callback_login(&pending, callback_url).await?;
    if let Some(account_id) = pending.reauthorize_account_id.as_deref() {
        account_service::reauthorize_account_internal(app, state, account_id, auth_json).await
    } else {
        import_oauth_auth_json(app, state, auth_json, "oauth-callback").await
    }
}

async fn emit_oauth_callback_finished(app: &AppHandle, payload: OauthCallbackFinishedEvent) {
    let _ = app.emit(OAUTH_CALLBACK_FINISHED_EVENT, payload);
}

fn run_oauth_callback_listener(
    app: AppHandle,
    listeners: Vec<TcpListener>,
    pending: auth::PendingOauthLogin,
    shutdown_rx: std::sync::mpsc::Receiver<()>,
) {
    loop {
        if shutdown_rx.try_recv().is_ok() {
            break;
        }

        let now = match SystemTime::now().duration_since(UNIX_EPOCH) {
            Ok(duration) => duration.as_secs() as i64,
            Err(_) => 0,
        };
        if now >= pending.expires_at {
            tauri::async_runtime::block_on(async {
                let state = app.state::<AppState>();
                clear_pending_oauth_if_matches(state.inner(), &pending.state).await;
                emit_oauth_callback_finished(
                    &app,
                    OauthCallbackFinishedEvent {
                        result: None,
                        error: Some("OAuth 授权已超时，请重新打开授权页面。".to_string()),
                    },
                )
                .await;
            });
            break;
        }

        let mut accepted_stream = None;
        let mut listener_error = None;
        for listener in &listeners {
            match listener.accept() {
                Ok((stream, _)) => {
                    accepted_stream = Some(stream);
                    break;
                }
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {}
                Err(error) => {
                    listener_error = Some(error);
                    break;
                }
            }
        }

        if let Some(error) = listener_error {
            tauri::async_runtime::block_on(async {
                emit_oauth_callback_finished(
                    &app,
                    OauthCallbackFinishedEvent {
                        result: None,
                        error: Some(format!("OAuth 回调监听失败: {error}")),
                    },
                )
                .await;
            });
            break;
        }

        if let Some(mut stream) = accepted_stream {
            let path = match read_oauth_request_path(&mut stream) {
                Ok(value) => value,
                Err(error) => {
                    write_oauth_html_response(&mut stream, "400 Bad Request", "授权失败", &error);
                    break;
                }
            };

            if path == "/cancel" {
                write_oauth_html_response(
                    &mut stream,
                    "200 OK",
                    "授权已取消",
                    "当前授权监听已取消，可以关闭这个页面。",
                );
                break;
            }

            if !path.starts_with("/auth/callback") {
                write_oauth_html_response(
                    &mut stream,
                    "404 Not Found",
                    "未识别的回调地址",
                    "当前地址不是 Codex Tools 的 OAuth 回调地址，可以关闭这个页面。",
                );
                continue;
            }

            let callback_url = match build_oauth_callback_url(&pending.redirect_uri, &path) {
                Ok(value) => value,
                Err(error) => {
                    write_oauth_html_response(&mut stream, "400 Bad Request", "授权失败", &error);
                    break;
                }
            };
            let callback_result = tauri::async_runtime::block_on(async {
                let state = app.state::<AppState>();
                let pending_matches = {
                    let guard = state.pending_oauth_login.lock().await;
                    guard
                        .as_ref()
                        .is_some_and(|current| current.state.as_str() == pending.state.as_str())
                };
                if !pending_matches {
                    return Err("当前授权会话已失效，请回到应用重新打开授权页面。".to_string());
                }

                let result =
                    complete_oauth_login_internal(&app, state.inner(), &callback_url).await;
                clear_pending_oauth_if_matches(state.inner(), &pending.state).await;
                result
            });

            match callback_result {
                Ok(result) => {
                    write_oauth_html_response(
                        &mut stream,
                        "200 OK",
                        "授权完成",
                        "账号已经写入 Codex Tools，可以回到应用继续操作。",
                    );
                    restore_main_window(&app);
                    tauri::async_runtime::block_on(async {
                        emit_oauth_callback_finished(
                            &app,
                            OauthCallbackFinishedEvent {
                                result: Some(result),
                                error: None,
                            },
                        )
                        .await;
                    });
                }
                Err(error) => {
                    write_oauth_html_response(&mut stream, "400 Bad Request", "授权失败", &error);
                    restore_main_window(&app);
                    if !error.contains("会话已失效") {
                        tauri::async_runtime::block_on(async {
                            emit_oauth_callback_finished(
                                &app,
                                OauthCallbackFinishedEvent {
                                    result: None,
                                    error: Some(error),
                                },
                            )
                            .await;
                        });
                    }
                }
            }
            break;
        } else {
            thread::sleep(Duration::from_millis(120));
        }
    }

    tauri::async_runtime::block_on(async {
        let state = app.state::<AppState>();
        let mut guard = state.oauth_listener.lock().await;
        *guard = None;
    });
}

async fn start_oauth_callback_listener(
    app: &AppHandle,
    state: &AppState,
    listeners: Vec<TcpListener>,
    pending: &auth::PendingOauthLogin,
) -> Result<(), String> {
    for listener in &listeners {
        listener
            .set_nonblocking(true)
            .map_err(|error| format!("无法设置 OAuth 回调监听模式: {error}"))?;
    }

    let (shutdown_tx, shutdown_rx) = std::sync::mpsc::channel();
    let app_handle = app.clone();
    let pending_login = pending.clone();
    let task = thread::spawn(move || {
        run_oauth_callback_listener(app_handle, listeners, pending_login, shutdown_rx);
    });

    let mut guard = state.oauth_listener.lock().await;
    *guard = Some(OauthCallbackListenerHandle {
        shutdown_tx: Some(shutdown_tx),
        task: Some(task),
    });
    Ok(())
}

// ===== Tauri Commands (thin wrappers) =====
// 命令函数仅负责参数编排与跨模块调用，
// 核心业务逻辑放在 account_service/auth/store/tray 等模块。

#[tauri::command]
fn get_tray_visual_previews(
    light_theme: bool,
    device_pixel_ratio: f64,
) -> Result<Vec<tray_visual::TrayVisualPreview>, String> {
    #[cfg(target_os = "windows")]
    let (platform, base_size) = (
        tray_visual::TrayVisualPlatform::Windows,
        windows_tray_icon::windows_tray_icon_size(),
    );
    #[cfg(target_os = "macos")]
    let (platform, base_size) = (
        tray_visual::TrayVisualPlatform::Macos,
        (18.0 * device_pixel_ratio.clamp(1.0, 4.0)).round() as u32,
    );
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    let (platform, base_size) = (
        tray_visual::TrayVisualPlatform::Windows,
        (16.0 * device_pixel_ratio.clamp(1.0, 4.0)).round() as u32,
    );
    #[cfg(target_os = "windows")]
    let _ = device_pixel_ratio;

    tray_visual::render_tray_visual_previews(platform, base_size, light_theme)
}

#[tauri::command]
async fn list_accounts(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Vec<AccountSummary>, String> {
    account_service::list_accounts_internal(&app, state.inner()).await
}

#[tauri::command]
async fn import_current_auth_account(
    app: AppHandle,
    state: State<'_, AppState>,
    label: Option<String>,
) -> Result<AccountSummary, String> {
    let _auth_guard = state.auth_operation_lock.lock().await;
    ensure_no_pending_auth_operation(state.inner()).await?;
    let summary =
        account_service::import_current_auth_account_internal(&app, state.inner(), label).await?;
    let _ = tray::refresh_usage_surfaces_snapshot(&app);
    Ok(summary)
}

#[tauri::command]
async fn create_api_account(
    app: AppHandle,
    state: State<'_, AppState>,
    input: CreateApiAccountInput,
) -> Result<AccountSummary, String> {
    let summary = account_service::create_api_account_internal(&app, state.inner(), input).await?;
    let _ = tray::refresh_usage_surfaces_snapshot(&app);
    Ok(summary)
}

#[tauri::command]
async fn update_api_account(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    input: account_service::relay_edit::UpdateApiAccountInput,
) -> Result<AccountSummary, String> {
    let _auth_guard = state.auth_operation_lock.lock().await;
    ensure_no_pending_auth_operation(state.inner()).await?;
    let summary =
        account_service::relay_edit::update_api_account_internal(&app, state.inner(), &id, input)
            .await?;
    let _ = tray::refresh_usage_surfaces_snapshot(&app);
    Ok(summary)
}

#[tauri::command]
async fn test_api_account_connection(
    input: TestApiAccountConnectionInput,
) -> Result<TestApiAccountConnectionResult, String> {
    account_service::test_api_account_connection_internal(input).await
}

#[tauri::command]
async fn import_auth_json_accounts(
    app: AppHandle,
    state: State<'_, AppState>,
    items: Vec<AuthJsonImportInput>,
) -> Result<ImportAccountsResult, String> {
    let _auth_guard = state.auth_operation_lock.lock().await;
    ensure_no_pending_auth_operation(state.inner()).await?;
    let result =
        account_service::import_auth_json_accounts_internal(&app, state.inner(), items).await?;
    if result.imported_count > 0 || result.updated_count > 0 {
        let _ = tray::refresh_usage_surfaces_snapshot(&app);
    }
    Ok(result)
}

#[tauri::command]
async fn export_accounts_zip(
    app: AppHandle,
    state: State<'_, AppState>,
    account_key: Option<String>,
) -> Result<Option<String>, String> {
    account_service::export_accounts_zip_internal(&app, state.inner(), account_key).await
}

#[tauri::command]
async fn delete_account(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<(), String> {
    account_service::delete_account_internal(&app, state.inner(), &id).await?;
    let _ = tray::refresh_usage_surfaces_snapshot(&app);
    Ok(())
}

#[tauri::command]
async fn update_account_label(
    app: AppHandle,
    state: State<'_, AppState>,
    account_key: String,
    label: String,
) -> Result<String, String> {
    let resolved_label =
        account_service::update_account_label_internal(&app, state.inner(), &account_key, label)
            .await?;

    {
        let api_proxy = state.api_proxy.lock().await;
        if let Some(handle) = api_proxy.as_ref() {
            let mut snapshot = handle.shared.lock().await;
            if snapshot.active_account_key.as_deref() == Some(account_key.as_str()) {
                snapshot.active_account_label = Some(resolved_label.clone());
            }
        }
    }

    let _ = tray::refresh_usage_surfaces_snapshot(&app);
    Ok(resolved_label)
}

#[tauri::command]
async fn update_account_api_proxy_enabled(
    app: AppHandle,
    state: State<'_, AppState>,
    account_key: String,
    enabled: bool,
) -> Result<bool, String> {
    let resolved_enabled = account_service::update_account_api_proxy_enabled_internal(
        &app,
        state.inner(),
        &account_key,
        enabled,
    )
    .await?;

    {
        let api_proxy = state.api_proxy.lock().await;
        if let Some(handle) = api_proxy.as_ref() {
            let mut snapshot = handle.shared.lock().await;
            if !resolved_enabled
                && snapshot.active_account_key.as_deref() == Some(account_key.as_str())
            {
                snapshot.active_account_key = None;
                snapshot.active_account_id = None;
                snapshot.active_account_label = None;
                snapshot.sequential_account_key = None;
            }
        }
    }

    Ok(resolved_enabled)
}

#[tauri::command]
async fn refresh_all_usage(
    app: AppHandle,
    state: State<'_, AppState>,
    force_auth_refresh: Option<bool>,
    source: Option<String>,
) -> Result<Vec<AccountSummary>, String> {
    let force_auth_refresh = force_auth_refresh.unwrap_or(false);
    let source = match source.as_deref() {
        Some("startup") => "startup",
        Some("account-import") => "account-import",
        Some("manual") => "manual",
        _ => "frontend",
    };
    log::info!("USAGE_REFRESH_SCHEDULE source={} action=request", source);
    if force_auth_refresh {
        {
            let _auth_guard = state.auth_operation_lock.lock().await;
            ensure_no_pending_auth_operation(state.inner()).await?;
        }
    }
    match account_service::refresh_all_usage_coordinated(
        &app,
        state.inner(),
        force_auth_refresh,
        source,
    )
    .await
    {
        Ok(summaries) => {
            let _ = tray::update_usage_surfaces_snapshot(&app, &summaries);
            Ok(summaries)
        }
        Err(error) => {
            tray::update_usage_surfaces_error(&app, &error);
            Err(error)
        }
    }
}

#[tauri::command]
async fn use_reset_credit(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    credit_id: String,
) -> Result<account_service::reset_credit::ResetCreditResult, String> {
    let result =
        account_service::reset_credit::use_credit(&app, state.inner(), &id, &credit_id).await?;
    let _ = tray::update_usage_surfaces_snapshot(&app, &result.accounts);
    Ok(result)
}

#[tauri::command]
async fn detect_account_model(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<(), String> {
    account_service::detection::run(&app, state.inner(), Some(id)).await
}

#[tauri::command]
async fn warmup_account(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<models::AccountWarmupResult, String> {
    let result = account_service::warmup_account_internal(&app, state.inner(), &id).await?;
    let _ = tray::update_usage_surfaces_snapshot(&app, &result.accounts);
    Ok(result)
}

fn schedule_codex_cost_analytics_archive_sync() {
    use std::sync::atomic::{AtomicBool, Ordering};

    static IN_FLIGHT: AtomicBool = AtomicBool::new(false);
    if IN_FLIGHT
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_err()
    {
        return;
    }

    tauri::async_runtime::spawn_blocking(move || {
        struct ResetGuard;
        impl Drop for ResetGuard {
            fn drop(&mut self) {
                IN_FLIGHT.store(false, Ordering::Release);
            }
        }
        let _guard = ResetGuard;
        if let Err(error) =
            token_usage::collect_codex_cost_analytics_snapshot_with_progress(None, |_| {})
        {
            log::warn!("后台同步 Codex 分析归档失败: {error}");
        }
    });
}

#[tauri::command]
async fn get_codex_token_usage() -> Result<token_usage::CodexTokenUsageSnapshot, String> {
    let snapshot =
        tauri::async_runtime::spawn_blocking(token_usage::collect_codex_token_usage_snapshot)
            .await
            .map_err(|error| format!("统计 Codex token 用量失败: {error}"))??;
    schedule_codex_cost_analytics_archive_sync();
    Ok(snapshot)
}

#[tauri::command]
async fn get_codex_cost_analytics(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<token_usage::CodexCostAnalyticsSnapshot, String> {
    let budget = settings_service::get_app_settings_internal(&app, state.inner())
        .await?
        .codex_analytics_weekly_budget_usd;
    let cache_path = codex_cost_analytics_cache_path(&app)?;
    let cached = tauri::async_runtime::spawn_blocking(move || {
        load_cached_codex_cost_analytics_from_path(&cache_path, budget)
    })
    .await
    .map_err(|error| format!("读取 Codex 成本分析缓存失败: {error}"))??;
    if let Some(cached) = cached {
        return Ok(cached);
    }

    refresh_codex_cost_analytics_internal(&app, budget, false).await
}

#[tauri::command]
async fn get_cached_codex_cost_analytics(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Option<token_usage::CodexCostAnalyticsSnapshot>, String> {
    let budget = settings_service::get_app_settings_internal(&app, state.inner())
        .await?
        .codex_analytics_weekly_budget_usd;
    let cache_path = codex_cost_analytics_cache_path(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        load_cached_codex_cost_analytics_from_path(&cache_path, budget)
    })
    .await
    .map_err(|error| format!("读取 Codex 成本分析缓存失败: {error}"))?
}

#[tauri::command]
async fn refresh_codex_cost_analytics(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<token_usage::CodexCostAnalyticsSnapshot, String> {
    let budget = settings_service::get_app_settings_internal(&app, state.inner())
        .await?
        .codex_analytics_weekly_budget_usd;
    refresh_codex_cost_analytics_internal(&app, budget, true).await
}

#[tauri::command]
async fn export_codex_cost_analytics(
    app: AppHandle,
    state: State<'_, AppState>,
    format: String,
) -> Result<Option<String>, String> {
    let normalized_format = match format.as_str() {
        "csv" | "json" => format,
        other => return Err(format!("不支持的导出格式: {other}")),
    };
    let budget = settings_service::get_app_settings_internal(&app, state.inner())
        .await?
        .codex_analytics_weekly_budget_usd;
    let cache_path = codex_cost_analytics_cache_path(&app)?;
    let cached = tauri::async_runtime::spawn_blocking(move || {
        load_cached_codex_cost_analytics_from_path(&cache_path, budget)
    })
    .await
    .map_err(|error| format!("读取 Codex 成本分析缓存失败: {error}"))??;
    let snapshot = match cached {
        Some(snapshot) => snapshot,
        None => refresh_codex_cost_analytics_internal(&app, budget, false).await?,
    };

    tauri::async_runtime::spawn_blocking(move || {
        let bytes =
            token_usage::serialize_codex_cost_analytics_export(&snapshot, &normalized_format)?;
        export_codex_cost_analytics_file(&normalized_format, &bytes)
    })
    .await
    .map_err(|error| format!("导出 Codex 成本分析失败: {error}"))?
}

async fn refresh_codex_cost_analytics_internal(
    app: &AppHandle,
    budget: Option<f64>,
    emit_progress: bool,
) -> Result<token_usage::CodexCostAnalyticsSnapshot, String> {
    let cache_path = codex_cost_analytics_cache_path(app)?;
    let progress_app = app.clone();
    let snapshot = tauri::async_runtime::spawn_blocking(move || {
        token_usage::collect_codex_cost_analytics_snapshot_with_progress(budget, |progress| {
            if emit_progress {
                let _ = progress_app.emit(CODEX_COST_ANALYTICS_PROGRESS_EVENT, progress);
            }
        })
    })
    .await
    .map_err(|error| format!("刷新 Codex 成本分析失败: {error}"))??;

    if emit_progress {
        let _ = app.emit(
            CODEX_COST_ANALYTICS_PROGRESS_EVENT,
            token_usage::CodexCostAnalyticsProgress {
                stage: "caching".to_string(),
                processed_files: snapshot.source_path_count,
                total_files: snapshot.source_path_count,
                percent: 100,
                current_path: Some(cache_path.to_string_lossy().to_string()),
            },
        );
    }
    let write_path = cache_path.clone();
    let write_snapshot = snapshot.clone();
    tauri::async_runtime::spawn_blocking(move || {
        write_codex_cost_analytics_cache_to_path(&write_path, &write_snapshot)
    })
    .await
    .map_err(|error| format!("写入 Codex 成本分析缓存失败: {error}"))??;

    if emit_progress {
        let _ = app.emit(
            CODEX_COST_ANALYTICS_PROGRESS_EVENT,
            token_usage::CodexCostAnalyticsProgress {
                stage: "complete".to_string(),
                processed_files: snapshot.source_path_count,
                total_files: snapshot.source_path_count,
                percent: 100,
                current_path: None,
            },
        );
    }
    Ok(snapshot)
}

#[tauri::command]
async fn delete_codex_session(
    app: AppHandle,
    source_path: String,
    session_id: String,
) -> Result<DeleteCodexSessionResult, String> {
    let cache_path = codex_cost_analytics_cache_path(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        let trimmed_session_id = session_id.trim();
        if trimmed_session_id.is_empty() {
            return Err("会话 ID 为空".to_string());
        }
        let deleted_path = if source_path.trim().is_empty() {
            let archive_db = crate::usage_archive::default_archive_db_path()?;
            crate::usage_archive::delete_archived_session(&archive_db, trimmed_session_id)?;
            String::new()
        } else {
            let codex_dir = app_paths::codex_dir()?;
            let roots = [
                codex_dir.join("sessions"),
                codex_dir.join("archived_sessions"),
            ];
            let path = delete_codex_session_from_roots(
                &roots,
                std::path::Path::new(&source_path),
                trimmed_session_id,
            )?;
            if let Ok(archive_db) = crate::usage_archive::default_archive_db_path() {
                if let Err(error) =
                    crate::usage_archive::delete_archived_session(&archive_db, trimmed_session_id)
                {
                    log::warn!("清理已删除会话的本地归档失败: {error}");
                }
            }
            path.to_string_lossy().to_string()
        };
        match std::fs::remove_file(&cache_path) {
            Ok(()) => {}
            Err(error) if error.kind() == ErrorKind::NotFound => {}
            Err(error) => {
                return Err(format!(
                    "删除成本分析缓存失败 {}: {error}",
                    cache_path.display()
                ));
            }
        }

        Ok(DeleteCodexSessionResult {
            session_id: trimmed_session_id.to_string(),
            deleted_path,
        })
    })
    .await
    .map_err(|error| format!("删除 Codex 会话失败: {error}"))?
}

fn delete_codex_session_from_roots(
    roots: &[std::path::PathBuf],
    source_path: &std::path::Path,
    session_id: &str,
) -> Result<std::path::PathBuf, String> {
    let session_id = session_id.trim();
    if session_id.is_empty() {
        return Err("会话 ID 为空".to_string());
    }
    if source_path.extension().and_then(|value| value.to_str()) != Some("jsonl") {
        return Err("只允许删除 Codex JSONL 会话文件".to_string());
    }

    let canonical_source = source_path
        .canonicalize()
        .map_err(|error| format!("读取 Codex 会话文件失败 {}: {error}", source_path.display()))?;
    let allowed = roots.iter().any(|root| {
        root.canonicalize()
            .map(|canonical_root| canonical_source.starts_with(canonical_root))
            .unwrap_or(false)
    });
    if !allowed {
        return Err("只允许删除 Codex sessions 目录内的会话文件".to_string());
    }

    if !codex_session_file_matches_id(&canonical_source, session_id)? {
        return Err("会话文件与请求的会话 ID 不匹配".to_string());
    }

    std::fs::remove_file(&canonical_source).map_err(|error| {
        format!(
            "删除 Codex 会话文件失败 {}: {error}",
            canonical_source.display()
        )
    })?;
    Ok(canonical_source)
}

fn codex_session_file_matches_id(path: &std::path::Path, session_id: &str) -> Result<bool, String> {
    let raw = std::fs::read_to_string(path)
        .map_err(|error| format!("读取 Codex 会话文件失败 {}: {error}", path.display()))?;
    for line in raw.lines() {
        let Ok(root) = serde_json::from_str::<serde_json::Value>(line) else {
            continue;
        };
        if root.get("type").and_then(serde_json::Value::as_str) != Some("session_meta") {
            continue;
        }
        let Some(id) = root
            .get("payload")
            .and_then(|payload| payload.get("id"))
            .and_then(serde_json::Value::as_str)
        else {
            continue;
        };
        return Ok(id == session_id);
    }

    Ok(path.file_stem().and_then(|value| value.to_str()) == Some(session_id))
}

fn codex_cost_analytics_cache_path(app: &AppHandle) -> Result<std::path::PathBuf, String> {
    Ok(app_paths::app_data_dir(app)?.join(CODEX_COST_ANALYTICS_CACHE_FILE))
}

fn load_cached_codex_cost_analytics_from_path(
    cache_path: &std::path::Path,
    budget: Option<f64>,
) -> Result<Option<token_usage::CodexCostAnalyticsSnapshot>, String> {
    match std::fs::read_to_string(cache_path) {
        Ok(raw) => token_usage::parse_codex_cost_analytics_cache(&raw, budget),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(format!(
            "读取成本分析缓存失败 {}: {error}",
            cache_path.display()
        )),
    }
}

fn write_codex_cost_analytics_cache_to_path(
    cache_path: &std::path::Path,
    snapshot: &token_usage::CodexCostAnalyticsSnapshot,
) -> Result<(), String> {
    let bytes = token_usage::serialize_codex_cost_analytics_cache(snapshot)?;
    write_private_file(cache_path, &bytes, "成本分析缓存")
}

fn export_codex_cost_analytics_file(
    format: &str,
    export_payload: &[u8],
) -> Result<Option<String>, String> {
    let (label, extension) = match format {
        "json" => ("JSON", "json"),
        "csv" => ("CSV", "csv"),
        other => return Err(format!("不支持的导出格式: {other}")),
    };
    let default_file_name = format!(
        "codex-cost-analytics-{}.{}",
        utils::now_unix_seconds(),
        extension
    );

    let Some(selected_path) = FileDialog::new()
        .set_title("导出 Codex 成本分析")
        .add_filter(label, &[extension])
        .set_file_name(&default_file_name)
        .save_file()
    else {
        return Ok(None);
    };

    let export_path = ensure_extension(selected_path, extension);
    write_private_export_file(&export_path, export_payload)?;
    Ok(Some(export_path.to_string_lossy().to_string()))
}

fn ensure_extension(path: std::path::PathBuf, extension: &str) -> std::path::PathBuf {
    if path.extension().and_then(|value| value.to_str()) == Some(extension) {
        path
    } else {
        path.with_extension(extension)
    }
}

fn write_private_export_file(path: &std::path::Path, export_payload: &[u8]) -> Result<(), String> {
    write_private_file(path, export_payload, "导出")
}

fn write_private_file(path: &std::path::Path, payload: &[u8], label: &str) -> Result<(), String> {
    let parent = path
        .parent()
        .ok_or_else(|| format!("无法解析{label}目录 {}", path.display()))?;
    std::fs::create_dir_all(parent)
        .map_err(|error| format!("创建{label}目录失败 {}: {error}", parent.display()))?;
    let temp_path = parent.join(format!(
        ".{}.tmp-{}",
        path.file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("codex-cost-analytics"),
        uuid::Uuid::new_v4()
    ));

    let write_result = (|| -> Result<(), String> {
        let mut temp_file = utils::private_create_new_options()
            .open(&temp_path)
            .map_err(|error| format!("创建{label}临时文件失败 {}: {error}", temp_path.display()))?;
        temp_file
            .write_all(payload)
            .map_err(|error| format!("写入{label}临时文件失败 {}: {error}", temp_path.display()))?;
        temp_file
            .sync_all()
            .map_err(|error| format!("刷新{label}临时文件失败 {}: {error}", temp_path.display()))?;
        drop(temp_file);
        utils::set_private_permissions(&temp_path);
        std::fs::rename(&temp_path, path)
            .map_err(|error| format!("保存{label}文件失败 {}: {error}", path.display()))?;
        utils::set_private_permissions(path);
        Ok(())
    })();

    if write_result.is_err() {
        let _ = std::fs::remove_file(&temp_path);
    }
    write_result
}

#[tauri::command]
async fn get_app_settings(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<AppSettings, String> {
    settings_service::get_app_settings_internal(&app, state.inner()).await
}

#[tauri::command]
async fn update_app_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    patch: AppSettingsPatch,
) -> Result<AppSettings, String> {
    let refresh_usage_surfaces = patch.macos_tray_proxy_pool.is_some()
        || patch.tray_usage_display_mode.is_some()
        || patch.tray_usage_title_show_window_labels.is_some()
        || patch.macos_tray_text_icon_style.is_some()
        || patch.windows_tray_icon_style.is_some()
        || patch.tray_quota_icon_visible.is_some()
        || patch.macos_tray_logo_ring_show_percentage.is_some()
        || patch.macos_quota_onboarding_completed.is_some()
        || patch.windows_taskbar_widget_placement.is_some()
        || patch.locale.is_some();
    let previous_settings = if refresh_usage_surfaces {
        Some(settings_service::get_app_settings_internal(&app, state.inner()).await?)
    } else {
        None
    };
    let settings =
        settings_service::update_app_settings_internal(&app, state.inner(), patch).await?;
    if refresh_usage_surfaces {
        let rebuild_macos_status_items = previous_settings
            .as_ref()
            .map(|previous| {
                let text_visibility_changed = (previous.tray_usage_display_mode
                    == models::TrayUsageDisplayMode::Hidden)
                    != (settings.tray_usage_display_mode == models::TrayUsageDisplayMode::Hidden);
                text_visibility_changed
                    || previous.tray_quota_icon_visible != settings.tray_quota_icon_visible
            })
            .unwrap_or(false);
        let refresh_result = if rebuild_macos_status_items {
            tray::rebuild_usage_surfaces_snapshot(&app)
        } else {
            tray::refresh_usage_surfaces_snapshot(&app)
        };
        if let Err(refresh_error) = refresh_result {
            let rollback_error = if let Some(previous_settings) = previous_settings {
                settings_service::replace_app_settings_internal(
                    &app,
                    state.inner(),
                    previous_settings,
                )
                .await
                .err()
            } else {
                None
            };
            let restore_error = if rebuild_macos_status_items {
                tray::rebuild_usage_surfaces_snapshot(&app).err()
            } else {
                tray::refresh_usage_surfaces_snapshot(&app).err()
            };
            return Err(match (rollback_error, restore_error) {
                (None, None) => format!("Failed to apply quota display settings: {refresh_error}"),
                (rollback_error, restore_error) => format!(
                    "Failed to apply quota display settings: {refresh_error}; rollback error: {}; display restore error: {}",
                    rollback_error.as_deref().unwrap_or("none"),
                    restore_error.as_deref().unwrap_or("none")
                ),
            });
        }
    }
    Ok(settings)
}

#[tauri::command]
fn get_windows_widgets_enabled() -> Result<bool, String> {
    #[cfg(target_os = "windows")]
    {
        return windows_taskbar_widget::windows_widgets_enabled();
    }
    #[cfg(not(target_os = "windows"))]
    {
        Err("The Windows Widgets setting is only available on Windows".to_string())
    }
}

#[tauri::command]
fn open_windows_taskbar_settings() -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        let mut command = new_background_command("explorer.exe");
        command
            .arg("ms-settings:taskbar")
            .spawn()
            .map_err(|error| format!("Failed to open Windows taskbar settings: {error}"))?;
        return Ok(());
    }
    #[cfg(not(target_os = "windows"))]
    {
        Err("Windows taskbar settings are only available on Windows".to_string())
    }
}

#[tauri::command]
fn detect_codex_app() -> Result<Option<String>, String> {
    Ok(cli::find_codex_app_path().map(|path| path.to_string_lossy().to_string()))
}

#[tauri::command]
fn list_installed_editor_apps() -> Result<Vec<InstalledEditorApp>, String> {
    Ok(editor_apps::list_installed_editor_apps())
}

#[tauri::command]
fn is_opencode_desktop_app_installed() -> Result<bool, String> {
    Ok(opencode::is_opencode_desktop_app_installed())
}

#[tauri::command]
fn open_external_url(url: String) -> Result<(), String> {
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return Err("仅允许打开 http/https 链接".to_string());
    }

    #[cfg(target_os = "macos")]
    {
        Command::new("open")
            .arg(&url)
            .spawn()
            .map_err(|e| format!("打开外部链接失败: {e}"))?;
        return Ok(());
    }

    #[cfg(target_os = "windows")]
    {
        // Avoid `cmd /C start` here. OAuth URLs contain `&`, and cmd treats them
        // as command separators unless they are shell-escaped very carefully.
        // Prefer the Windows URL protocol handler so the link goes to the
        // user's default browser instead of opening a File Explorer window.
        let mut primary = new_background_command("rundll32.exe");
        primary
            .args(["url.dll,FileProtocolHandler", &url])
            .spawn()
            .or_else(|primary_error| {
                let mut fallback = new_background_command("explorer.exe");
                fallback.arg(&url).spawn().map_err(|fallback_error| {
                    format!("打开外部链接失败: rundll32={primary_error}; explorer={fallback_error}")
                })
            })?;
        Ok(())
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        Command::new("xdg-open")
            .arg(&url)
            .spawn()
            .map_err(|e| format!("打开外部链接失败: {e}"))?;
        Ok(())
    }
}

#[tauri::command]
async fn pick_codex_launch_path(
    kind: String,
    current_path: Option<String>,
) -> Result<Option<String>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let mut dialog = FileDialog::new().set_title("选择 Codex 启动路径");

        if let Some(current_path) = current_path {
            let current_path = std::path::PathBuf::from(current_path);
            let initial_dir = if current_path.is_dir() {
                current_path
            } else {
                current_path
                    .parent()
                    .map(std::path::Path::to_path_buf)
                    .unwrap_or(current_path)
            };
            dialog = dialog.set_directory(initial_dir);
        }

        let selected = match kind.as_str() {
            "file" => dialog.pick_file(),
            "directory" => dialog.pick_folder(),
            _ => return Err("不支持的路径选择类型".to_string()),
        };

        Ok(selected.map(|path| path.to_string_lossy().to_string()))
    })
    .await
    .map_err(|error| format!("打开 Codex 路径选择器失败: {error}"))?
}

#[tauri::command]
fn get_runtime_platform() -> &'static str {
    // 前端据此隐藏仅 macOS 有实现的状态栏标题选项，避免其他平台保存后静默无效。
    std::env::consts::OS
}

#[tauri::command]
fn is_debug_build() -> bool {
    cfg!(debug_assertions)
}

#[tauri::command]
async fn prepare_oauth_login(
    app: AppHandle,
    state: State<'_, AppState>,
    account_id: Option<String>,
) -> Result<PreparedOauthLogin, String> {
    stop_oauth_callback_listener(state.inner()).await;
    let _auth_guard = state.auth_operation_lock.lock().await;
    let (listener, redirect_port) = bind_oauth_callback_listener(auth::oauth_redirect_port())?;
    let (mut pending, prepared) = auth::prepare_oauth_login(redirect_port)?;
    pending.reauthorize_account_id = account_id.and_then(|value| {
        let trimmed = value.trim();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.to_string())
        }
    });
    {
        let mut guard = state.pending_oauth_login.lock().await;
        *guard = Some(pending.clone());
    }
    if let Err(error) = start_oauth_callback_listener(&app, state.inner(), listener, &pending).await
    {
        let mut guard = state.pending_oauth_login.lock().await;
        *guard = None;
        return Err(error);
    }
    Ok(prepared)
}

#[tauri::command]
async fn complete_oauth_callback_login(
    app: AppHandle,
    state: State<'_, AppState>,
    callback_url: String,
) -> Result<ImportAccountsResult, String> {
    let pending = {
        let guard = state.pending_oauth_login.lock().await;
        guard
            .clone()
            .ok_or_else(|| "请先打开授权页面".to_string())?
    };
    let result = complete_oauth_login_internal(&app, state.inner(), &callback_url).await?;
    clear_pending_oauth_if_matches(state.inner(), &pending.state).await;
    stop_oauth_callback_listener(state.inner()).await;
    Ok(result)
}

#[tauri::command]
async fn cancel_oauth_login(state: State<'_, AppState>) -> Result<(), String> {
    let auth_guard = state.auth_operation_lock.lock().await;
    {
        let mut guard = state.pending_oauth_login.lock().await;
        *guard = None;
    }
    drop(auth_guard);
    stop_oauth_callback_listener(state.inner()).await;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::bind_oauth_callback_listener;
    use super::build_oauth_callback_url;
    #[cfg(target_os = "macos")]
    use super::collect_descendant_process_ids;
    use super::delete_codex_session_from_roots;
    #[cfg(target_os = "macos")]
    use super::effective_codex_home_from_environment;
    #[cfg(target_os = "macos")]
    use super::macos_app_bundle_for_main_executable;
    #[cfg(target_os = "macos")]
    use super::macos_codex_main_app_bundle_for_executable;
    #[cfg(target_os = "macos")]
    use super::macos_codex_open_args;
    use super::should_capture_current_auth_for_active_profile;
    use super::should_noop_switch_account;
    #[cfg(target_os = "macos")]
    use super::wait_for_macos_codex_launch_with_probe;
    use super::PERIODIC_USAGE_REFRESH_INTERVAL_SECS;
    use crate::models::AccountsStore;
    use crate::models::StoredAccount;
    use serde_json::json;
    #[cfg(target_os = "macos")]
    use std::collections::HashSet;
    use std::fs;
    use std::net::TcpListener;
    #[cfg(target_os = "macos")]
    use std::os::unix::fs::PermissionsExt;
    use std::path::Path;
    use std::path::PathBuf;
    #[cfg(target_os = "macos")]
    use std::time::Duration;
    use std::time::SystemTime;
    use std::time::UNIX_EPOCH;

    #[test]
    fn periodic_usage_refresh_runs_once_per_minute_on_every_platform() {
        assert_eq!(PERIODIC_USAGE_REFRESH_INTERVAL_SECS, 60);
    }

    fn unique_test_dir(name: &str) -> PathBuf {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock should be after unix epoch")
            .as_nanos();
        std::env::temp_dir().join(format!(
            "codex-tools-lib-test-{name}-{}-{nonce}",
            std::process::id()
        ))
    }

    fn test_chatgpt_account(id: &str, plan_type: &str) -> StoredAccount {
        StoredAccount {
            id: id.to_string(),
            label: "test".to_string(),
            source_kind: Default::default(),
            principal_id: Some("user@example.com".to_string()),
            email: Some("user@example.com".to_string()),
            account_id: "account-1".to_string(),
            plan_type: Some(plan_type.to_string()),
            auth_json: json!({ "tokens": {} }),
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
        }
    }

    fn write_test_session(path: &Path, session_id: &str) {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).expect("create test session dir");
        }
        fs::write(
            path,
            format!(
                "{{\"type\":\"session_meta\",\"payload\":{{\"id\":\"{session_id}\",\"cwd\":\"/tmp/project\"}}}}\n"
            ),
        )
        .expect("write test session");
    }

    #[test]
    fn build_oauth_callback_url_uses_redirect_origin_and_runtime_query() {
        let callback_url = build_oauth_callback_url(
            "http://localhost:17888/auth/callback",
            "/auth/callback?code=abc&state=xyz",
        )
        .expect("callback url should be built");

        assert_eq!(
            callback_url,
            "http://localhost:17888/auth/callback?code=abc&state=xyz"
        );
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn macos_process_matching_only_accepts_desktop_main_executables() {
        let sandbox = unique_test_dir("macos-codex-process-paths");
        let chatgpt_app = sandbox.join("ChatGPT.app");
        let chatgpt_resources = chatgpt_app.join("Contents").join("Resources");
        fs::create_dir_all(&chatgpt_resources).expect("create ChatGPT resources");
        let embedded_codex = chatgpt_resources
            .join("codex-cli")
            .join("bin")
            .join("codex");
        fs::create_dir_all(embedded_codex.parent().expect("embedded CLI parent"))
            .expect("create embedded CLI directory");
        fs::write(&embedded_codex, b"test").expect("write embedded codex marker");
        let mut permissions = fs::metadata(&embedded_codex)
            .expect("read embedded codex metadata")
            .permissions();
        permissions.set_mode(0o755);
        fs::set_permissions(&embedded_codex, permissions).expect("make marker executable");

        let chatgpt_main_executable = chatgpt_app.join("Contents").join("MacOS").join("ChatGPT");
        assert_eq!(
            macos_codex_main_app_bundle_for_executable(&chatgpt_main_executable),
            Some(chatgpt_app.as_path())
        );

        let chatgpt_renderer_executable = chatgpt_app
            .join("Contents")
            .join("Frameworks")
            .join("Codex (Renderer).app")
            .join("Contents")
            .join("MacOS")
            .join("Codex (Renderer)");
        assert_eq!(
            macos_codex_main_app_bundle_for_executable(&chatgpt_renderer_executable),
            None
        );
        let independent_codex_cli = embedded_codex;
        assert_eq!(
            macos_codex_main_app_bundle_for_executable(&independent_codex_cli),
            None
        );

        let legacy_app = sandbox.join("Codex.app");
        fs::create_dir_all(&legacy_app).expect("create legacy Codex bundle");
        let legacy_executable = legacy_app.join("Contents").join("MacOS").join("Codex");
        assert_eq!(
            macos_codex_main_app_bundle_for_executable(&legacy_executable),
            Some(legacy_app.as_path())
        );

        let custom_app = sandbox.join("Custom Launcher.app");
        let custom_executable = custom_app
            .join("Contents")
            .join("MacOS")
            .join("custom-launcher");
        assert_eq!(
            macos_app_bundle_for_main_executable(&custom_executable),
            Some(custom_app.as_path())
        );

        let unrelated_app = sandbox.join("Codex Tools.app");
        fs::create_dir_all(&unrelated_app).expect("create unrelated app bundle");
        let unrelated_executable = unrelated_app.join("Contents").join("MacOS").join("app");
        assert!(macos_codex_main_app_bundle_for_executable(&unrelated_executable).is_none());
        let _ = fs::remove_dir_all(sandbox);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn macos_process_tree_keeps_independent_codex_cli_outside_desktop_descendants() {
        let desktop = sysinfo::Pid::from_u32(10);
        let renderer = sysinfo::Pid::from_u32(11);
        let app_server = sysinfo::Pid::from_u32(12);
        let independent_cli = sysinfo::Pid::from_u32(20);
        let process_parents = vec![
            (desktop, Some(sysinfo::Pid::from_u32(1))),
            (renderer, Some(desktop)),
            (app_server, Some(renderer)),
            (independent_cli, Some(sysinfo::Pid::from_u32(2))),
        ];

        let targets =
            collect_descendant_process_ids(HashSet::from([desktop]), process_parents.as_slice());

        assert_eq!(targets, HashSet::from([desktop, renderer, app_server]));
        assert!(!targets.contains(&independent_cli));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn macos_launch_passes_effective_codex_home_without_a_workspace() {
        let args = macos_codex_open_args(
            Path::new("/Applications/ChatGPT.app"),
            None,
            Path::new("/tmp/Codex Tools Test/codex"),
        );

        assert_eq!(
            args,
            vec![
                std::ffi::OsString::from("-n"),
                std::ffi::OsString::from("--env"),
                std::ffi::OsString::from("CODEX_HOME=/tmp/Codex Tools Test/codex"),
                std::ffi::OsString::from("-a"),
                std::ffi::OsString::from("/Applications/ChatGPT.app"),
            ]
        );
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn macos_launch_probe_requires_a_stable_process() {
        let mut observations =
            std::collections::VecDeque::from([false, true, false, true, true, true]);

        assert!(wait_for_macos_codex_launch_with_probe(
            Duration::from_secs(1),
            Duration::ZERO,
            || observations.pop_front().unwrap_or(false),
        ));
        assert!(!wait_for_macos_codex_launch_with_probe(
            Duration::ZERO,
            Duration::ZERO,
            || true,
        ));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn macos_running_app_home_uses_environment_or_default() {
        let default_home = Path::new("/Users/tester/.codex");
        assert_eq!(
            effective_codex_home_from_environment(&[], default_home),
            default_home
        );
        assert_eq!(
            effective_codex_home_from_environment(
                &["CODEX_HOME=/tmp/Codex Tools Test/codex".to_string()],
                default_home,
            ),
            Path::new("/tmp/Codex Tools Test/codex")
        );
    }

    #[test]
    fn bind_oauth_callback_listener_falls_back_when_preferred_port_is_busy() {
        let occupied = TcpListener::bind(("127.0.0.1", 0)).expect("should bind a local test port");
        let preferred_port = occupied
            .local_addr()
            .expect("should read local addr")
            .port();

        let (_listeners, resolved_port) =
            bind_oauth_callback_listener(preferred_port).expect("bind should fall back");

        assert_ne!(resolved_port, preferred_port);
    }

    #[test]
    fn bind_oauth_callback_listener_uses_preferred_port_when_available() {
        let probe = TcpListener::bind(("127.0.0.1", 0)).expect("should bind a local test port");
        let preferred_port = probe.local_addr().expect("should read local addr").port();
        drop(probe);

        let (listeners, resolved_port) =
            bind_oauth_callback_listener(preferred_port).expect("bind should use preferred port");

        assert_eq!(resolved_port, preferred_port);
        assert!(!listeners.is_empty());
    }

    #[test]
    fn switch_noop_requires_active_id_and_matching_auth_variant() {
        let account = test_chatgpt_account("account-row-1", "team");
        let mut store = AccountsStore::default();
        store.settings.active_account_id = Some(account.id.clone());
        let current_variant_key = account.variant_key();

        assert!(should_noop_switch_account(
            &store,
            &account,
            None,
            Some(&current_variant_key),
        ));
    }

    #[test]
    fn switch_noop_rejects_active_id_when_current_auth_is_unknown() {
        let account = test_chatgpt_account("account-row-1", "team");
        let mut store = AccountsStore::default();
        store.settings.active_account_id = Some(account.id.clone());

        assert!(!should_noop_switch_account(&store, &account, None, None));
    }

    #[test]
    fn switch_noop_rejects_relay_active_id_without_current_auth_match() {
        let mut account = test_chatgpt_account("relay-row-1", "relay");
        account.source_kind = crate::models::AccountSourceKind::Relay;
        account.api_base_url = Some("https://example.test/v1".to_string());
        account.model_name = Some("gpt-5.4".to_string());
        let mut store = AccountsStore::default();
        store.settings.active_account_id = Some(account.id.clone());

        assert!(!should_noop_switch_account(&store, &account, None, None));
    }

    #[test]
    fn switch_noop_accepts_account_key_when_variant_is_unknown() {
        let account = test_chatgpt_account("account-row-1", "team");
        let mut store = AccountsStore::default();
        store.settings.active_account_id = Some(account.id.clone());
        let current_account_key = account.account_key();

        assert!(should_noop_switch_account(
            &store,
            &account,
            Some(&current_account_key),
            None,
        ));
    }

    #[test]
    fn switch_noop_rejects_other_current_auth_or_active_id_mismatch() {
        let account = test_chatgpt_account("account-row-1", "team");
        let mut store = AccountsStore::default();
        store.settings.active_account_id = Some(account.id.clone());
        let current_account_key = account.account_key();

        assert!(!should_noop_switch_account(
            &store,
            &account,
            Some("other-user@example.com|account-2"),
            Some("user@example.com|account-1|plus"),
        ));

        store.settings.active_account_id = Some("other-row".to_string());
        assert!(!should_noop_switch_account(
            &store,
            &account,
            Some(&current_account_key),
            Some(&account.variant_key()),
        ));
    }

    #[test]
    fn switch_capture_requires_matching_identity_and_a_newer_rotated_token() {
        let mut account = test_chatgpt_account("account-row-1", "team");
        account.auth_json = json!({
            "last_refresh": "2026-08-20T10:48:37Z",
            "tokens": {"refresh_token": "old"}
        });
        let current = json!({
            "last_refresh": "2026-08-20T10:52:06Z",
            "tokens": {"refresh_token": "rotated"}
        });
        let stale = json!({
            "last_refresh": "2026-08-20T10:40:00Z",
            "tokens": {"refresh_token": "older"}
        });

        assert!(should_capture_current_auth_for_active_profile(
            &account,
            &account.account_key(),
            &current,
        ));
        assert!(!should_capture_current_auth_for_active_profile(
            &account,
            "other@example.com|account-2",
            &current,
        ));
        assert!(!should_capture_current_auth_for_active_profile(
            &account,
            &account.account_key(),
            &stale,
        ));

        account.source_kind = crate::models::AccountSourceKind::Relay;
        assert!(!should_capture_current_auth_for_active_profile(
            &account,
            &account.account_key(),
            &current,
        ));
    }

    #[test]
    fn delete_codex_session_rejects_paths_outside_session_roots() {
        let sandbox = unique_test_dir("outside-session-root");
        let sessions = sandbox.join("codex").join("sessions");
        let archived_sessions = sandbox.join("codex").join("archived_sessions");
        fs::create_dir_all(&sessions).expect("create sessions root");
        fs::create_dir_all(&archived_sessions).expect("create archived sessions root");
        let outside = sandbox.join("outside").join("session-1.jsonl");
        write_test_session(&outside, "session-1");

        let error =
            delete_codex_session_from_roots(&[sessions, archived_sessions], &outside, "session-1")
                .expect_err("outside file should be rejected");

        assert!(error.contains("sessions"));
        assert!(outside.is_file());
        let _ = fs::remove_dir_all(sandbox);
    }

    #[test]
    fn delete_codex_session_rejects_mismatched_session_id() {
        let sandbox = unique_test_dir("mismatched-session");
        let sessions = sandbox.join("codex").join("sessions");
        let archived_sessions = sandbox.join("codex").join("archived_sessions");
        fs::create_dir_all(&sessions).expect("create sessions root");
        fs::create_dir_all(&archived_sessions).expect("create archived sessions root");
        let source = sessions.join("session-1.jsonl");
        write_test_session(&source, "session-1");

        let error =
            delete_codex_session_from_roots(&[sessions, archived_sessions], &source, "session-2")
                .expect_err("mismatched session should be rejected");

        assert!(error.contains("不匹配"));
        assert!(source.is_file());
        let _ = fs::remove_dir_all(sandbox);
    }

    #[test]
    fn delete_codex_session_removes_only_target_jsonl() {
        let sandbox = unique_test_dir("delete-session");
        let sessions = sandbox.join("codex").join("sessions");
        let archived_sessions = sandbox.join("codex").join("archived_sessions");
        fs::create_dir_all(&sessions).expect("create sessions root");
        fs::create_dir_all(&archived_sessions).expect("create archived sessions root");
        let target = sessions.join("session-1.jsonl");
        let other = sessions.join("session-2.jsonl");
        write_test_session(&target, "session-1");
        write_test_session(&other, "session-2");

        let deleted =
            delete_codex_session_from_roots(&[sessions, archived_sessions], &target, "session-1")
                .expect("target session should be deleted");

        assert_eq!(
            deleted.file_name().and_then(|value| value.to_str()),
            Some("session-1.jsonl")
        );
        assert!(!target.exists());
        assert!(other.is_file());
        let _ = fs::remove_dir_all(sandbox);
    }
}

fn local_project_switch_paths(app: &AppHandle) -> Result<project_switch::SwitchPaths, String> {
    project_switch::SwitchPaths::new(
        app_paths::codex_dir()?,
        store::account_store_path_from_data_dir(&app_paths::app_data_dir(app)?),
    )
}
#[tauri::command]
async fn preview_local_project_switch(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<project_switch::ProjectSwitchPreview, String> {
    let _guard = state.store_lock.lock().await;
    project_switch::preview(&local_project_switch_paths(&app)?, &id)
}
#[tauri::command]
async fn recover_local_project_switch(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<bool, String> {
    recover_with_tray(
        state.inner(),
        || {
            let paths = local_project_switch_paths(&app)?;
            let settings = project_switch::strict_store(&paths.store_path)?.settings;
            let mut lifecycle = project_switch::NativeLifecycle::new(
                &paths,
                settings.codex_launch_path.as_deref(),
                settings.launch_codex_as_admin,
                false,
            )?;
            project_switch::recover(&paths, &mut lifecycle)
        },
        || tray::ensure_system_tray(&app),
    )
    .await
}

async fn recover_with_tray(
    state: &AppState,
    recover: impl FnOnce() -> Result<bool, String>,
    ensure_tray: impl FnOnce() -> Result<(), String>,
) -> Result<bool, String> {
    let recovered = {
        let _auth = state.auth_operation_lock.lock().await;
        ensure_no_pending_auth_operation(state).await?;
        let _store = state.store_lock.lock().await;
        // The transaction's OS locks are also released before this call returns.
        recover()
    }?;
    // Tray construction reads the store and may dispatch onto the UI thread.
    // Keep it outside every recovery lock and independent of the data result.
    if let Err(error) = ensure_tray() {
        log::warn!("本地项目恢复后初始化托盘失败: {error}");
    }
    Ok(recovered)
}

#[cfg(test)]
mod recovery_tray_tests {
    use super::*;
    use std::cell::Cell;

    #[tokio::test]
    async fn pending_startup_recovery_initializes_tray_only_after_locks_are_released() {
        let state = AppState::default();
        let initialized = Cell::new(false);
        let calls = Cell::new(0);
        assert!(!startup_store_ready(Err("PROJECT_SHARING_RECOVERY_REQUIRED".into())).unwrap());
        let result = recover_with_tray(
            &state,
            || {
                assert!(state.auth_operation_lock.try_lock().is_err());
                assert!(state.store_lock.try_lock().is_err());
                Ok(true)
            },
            || {
                assert!(state.auth_operation_lock.try_lock().is_ok());
                assert!(state.store_lock.try_lock().is_ok());
                tray::ensure_tray_if_missing(
                    || initialized.get(),
                    || {
                        calls.set(calls.get() + 1);
                        initialized.set(true);
                        Ok(())
                    },
                )
            },
        )
        .await;
        assert_eq!(result.unwrap(), true);
        assert!(initialized.get());
        assert_eq!(calls.get(), 1);
    }

    #[tokio::test]
    async fn existing_tray_is_not_initialized_again_after_recovery() {
        let state = AppState::default();
        let checks = Cell::new(0);
        let inits = Cell::new(0);
        let result = recover_with_tray(
            &state,
            || Ok(true),
            || {
                tray::ensure_tray_if_missing(
                    || {
                        checks.set(checks.get() + 1);
                        true
                    },
                    || {
                        inits.set(inits.get() + 1);
                        Ok(())
                    },
                )
            },
        )
        .await;
        assert_eq!(result.unwrap(), true);
        assert_eq!(checks.get(), 1);
        assert_eq!(inits.get(), 0);
    }

    #[tokio::test]
    async fn failed_data_recovery_never_initializes_tray() {
        let state = AppState::default();
        let called = Cell::new(false);
        let result = recover_with_tray(
            &state,
            || Err("synthetic recovery failure".into()),
            || {
                called.set(true);
                Ok(())
            },
        )
        .await;
        assert_eq!(result.unwrap_err(), "synthetic recovery failure");
        assert!(!called.get());
    }

    #[tokio::test]
    async fn tray_initialization_failure_keeps_successful_recovery_bool() {
        let state = AppState::default();
        let called = Cell::new(false);
        let result = recover_with_tray(
            &state,
            || Ok(true),
            || {
                called.set(true);
                Err("synthetic tray failure".into())
            },
        )
        .await;
        assert_eq!(result.unwrap(), true);
        assert!(called.get());
    }

    #[tokio::test]
    async fn no_pending_data_can_retry_missing_tray_without_changing_false_result() {
        let state = AppState::default();
        let initialized = Cell::new(false);
        let result = recover_with_tray(
            &state,
            || Ok(false),
            || {
                tray::ensure_tray_if_missing(
                    || initialized.get(),
                    || {
                        initialized.set(true);
                        Ok(())
                    },
                )
            },
        )
        .await;
        assert_eq!(result.unwrap(), false);
        assert!(initialized.get());
    }
}

#[tauri::command]
async fn switch_account_and_launch(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    workspace_path: Option<String>,
    launch_codex: Option<bool>,
    restart_editors_on_switch: Option<bool>,
    restart_editor_targets: Option<Vec<EditorAppId>>,
    accept_local_project_merge: Option<bool>,
    local_project_preview_fingerprint: Option<String>,
) -> Result<SwitchAccountResult, String> {
    let preserve_paths = local_project_switch_paths(&app)?;
    if project_switch::enabled_at_path(&preserve_paths.store_path)? {
        let attempt = account_switch::preservation::switch(
            &app,
            state.inner(),
            &preserve_paths,
            &id,
            workspace_path.as_deref(),
            launch_codex.unwrap_or(true),
            accept_local_project_merge.unwrap_or(false),
            local_project_preview_fingerprint,
            restart_editors_on_switch,
            restart_editor_targets.clone(),
        )
        .await;
        return project_switch::best_effort::finish_switch(attempt, || {
            switch_account_without_session_sync(
                app,
                state,
                id,
                workspace_path,
                launch_codex,
                restart_editors_on_switch,
                restart_editor_targets,
            )
        })
        .await;
    }
    switch_account_without_session_sync(
        app,
        state,
        id,
        workspace_path,
        launch_codex,
        restart_editors_on_switch,
        restart_editor_targets,
    )
    .await
}

async fn switch_account_without_session_sync(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    workspace_path: Option<String>,
    launch_codex: Option<bool>,
    restart_editors_on_switch: Option<bool>,
    restart_editor_targets: Option<Vec<EditorAppId>>,
) -> Result<SwitchAccountResult, String> {
    let preserve_paths = local_project_switch_paths(&app)?;
    let _desktop_switch_lock = project_switch::legacy_switch_lock(&preserve_paths)?;
    #[cfg(target_os = "windows")]
    let _timing = switch_timing::Phase::start("switch_handler");
    let should_launch_codex = launch_codex.unwrap_or(true);
    #[cfg(target_os = "windows")]
    let windows_launch_plan;
    let (
        account,
        should_sync_opencode,
        should_restart_opencode_desktop,
        should_restart_editors,
        effective_restart_targets,
        configured_codex_launch_path,
        launch_codex_as_admin,
    ) = {
        let _auth_guard = state.auth_operation_lock.lock().await;
        ensure_no_pending_auth_operation(state.inner()).await?;
        let store = {
            let _guard = state.store_lock.lock().await;
            store::load_store(&app)?
        };

        let mut account = store
            .accounts
            .iter()
            .find(|account| account.id == id)
            .cloned()
            .ok_or_else(|| "找不到要切换的账号".to_string())?;
        let mut refreshed_auth_updated_at = None;

        let current_account_key = auth::current_auth_account_key();
        let current_variant_key = auth::current_auth_variant_key();
        let is_noop_switch = profile_files::current_config_matches_account(&account)
            && should_noop_switch_account(
                &store,
                &account,
                current_account_key.as_deref(),
                current_variant_key.as_deref(),
            );
        #[cfg(target_os = "macos")]
        let should_relaunch_noop = if is_noop_switch && should_launch_codex {
            let launch_target =
                cli::find_configured_codex_app_path(store.settings.codex_launch_path.as_deref())
                    .or_else(cli::find_codex_app_path);
            match launch_target {
                Some(path) => !is_macos_app_running_with_home(&path, &app_paths::codex_dir()?),
                None => true,
            }
        } else {
            false
        };
        #[cfg(not(target_os = "macos"))]
        let should_relaunch_noop = false;
        if is_noop_switch && !should_relaunch_noop {
            let mut result = noop_switch_account_result(&account);
            result.provider_sync_error = provider_sync::sync_current_provider(None)
                .err()
                .map(|error| format!("同步 Codex 历史 provider 元数据失败: {error}"));
            return Ok(result);
        }
        if should_relaunch_noop {
            log::info!(
                "MACOS_CODEX_SWITCH action=relaunch-noop reason=codex-home-mismatch-or-not-running"
            );
        }

        if matches!(account.source_kind, models::AccountSourceKind::Chatgpt) {
            let account_key = account.account_key();
            let latest_auth = account_service::refresh_latest_auth_json_if_newer(
                &app,
                state.inner(),
                &account_key,
                &account.auth_json,
            )
            .await;
            let mut auth_snapshot_changed = latest_auth != account.auth_json;
            account.auth_json = latest_auth;

            if auth::auth_tokens_need_refresh(&account.auth_json) {
                if account.auth_refresh_blocked {
                    return Err(format!(
                        "切换账号前刷新登录令牌失败: {}",
                        account.auth_refresh_error.clone().unwrap_or_else(|| {
                            "工具保存的授权快照已失效，请重新登录授权。".to_string()
                        })
                    ));
                }

                match auth::refresh_chatgpt_auth_tokens(&account.auth_json).await {
                    Ok(refreshed_auth) => {
                        account.auth_json = refreshed_auth;
                        auth_snapshot_changed = true;
                    }
                    Err(error) => {
                        // stale/reused/revoked 先尝试复用本地较新的快照，避免把并发刷新误判成永久失效。
                        if let Some(recovered) =
                            account_service::recover_refresh_failure_from_latest_snapshot(
                                &app,
                                state.inner(),
                                &account_key,
                                &account.auth_json,
                                &error,
                            )
                            .await
                        {
                            account.auth_json = recovered;
                            auth_snapshot_changed = true;
                        } else {
                            let normalized_error = normalize_switch_refresh_error(&error);
                            let should_block_refresh = normalized_error
                                == "当前账号的 refresh_token 已失效或已被轮换，请重新登录授权。"
                                || normalized_error == "当前账号授权已过期，请重新登录授权。";

                            if should_block_refresh {
                                let blocked_message = "工具保存的授权快照已失效，请重新登录授权。";
                                if let Err(persist_error) = persist_switch_refresh_blocked(
                                    &app,
                                    state.inner(),
                                    &account_key,
                                    blocked_message,
                                )
                                .await
                                {
                                    log::warn!("切换失败后写回账号停刷状态失败: {persist_error}");
                                }
                            }

                            return Err(format!("切换账号前刷新登录令牌失败: {normalized_error}"));
                        }
                    }
                }
            }

            if auth_snapshot_changed {
                refreshed_auth_updated_at = Some(utils::now_unix_seconds());
            }
        }

        let should_sync_opencode = store.settings.sync_opencode_openai_auth;
        let should_restart_opencode_desktop =
            should_sync_opencode && store.settings.restart_opencode_desktop_on_switch;
        let should_restart_editors =
            restart_editors_on_switch.unwrap_or(store.settings.restart_editors_on_switch);
        let effective_restart_targets =
            restart_editor_targets.unwrap_or_else(|| store.settings.restart_editor_targets.clone());
        let configured_codex_launch_path = store.settings.codex_launch_path.clone();
        let launch_codex_as_admin = store.settings.launch_codex_as_admin;
        #[cfg(target_os = "windows")]
        {
            windows_launch_plan = if should_launch_codex {
                Some(cli::prepare_windows_codex_launch(
                    configured_codex_launch_path.as_deref(),
                    launch_codex_as_admin,
                )?)
            } else {
                None
            };
        }
        // Stop the desktop client before capturing its final rotated token and
        // replacing auth.json/config.toml. On macOS this is also required for
        // "switch only" because the desktop otherwise rewrites the old token.
        // Project and global desktop state remain shared and untouched.
        #[cfg(target_os = "windows")]
        if should_launch_codex {
            if let Some(plan) = &windows_launch_plan {
                plan.stop_desktop()?;
            }
        }
        #[cfg(target_os = "macos")]
        force_stop_running_codex()?;
        #[cfg(all(unix, not(target_os = "macos")))]
        if should_launch_codex {
            force_stop_running_codex()?;
        }
        account = account_switch::apply_target_profile(
            &app,
            state.inner(),
            &id,
            account,
            refreshed_auth_updated_at,
        )
        .await?;
        let _ = tray::refresh_usage_surfaces_snapshot(&app);

        (
            account,
            should_sync_opencode,
            should_restart_opencode_desktop,
            should_restart_editors,
            effective_restart_targets,
            configured_codex_launch_path,
            launch_codex_as_admin,
        )
    };

    let provider_sync_error = provider_sync::sync_current_provider(None)
        .err()
        .map(|error| format!("同步 Codex 历史 provider 元数据失败: {error}"));

    let account_switch::CompanionResult {
        opencode_synced,
        opencode_sync_error,
        opencode_desktop_restarted,
        opencode_desktop_restart_error,
        restarted_editor_apps,
        editor_restart_error,
    } = account_switch::run_companions(
        &account,
        should_sync_opencode,
        should_restart_opencode_desktop,
        should_restart_editors,
        &effective_restart_targets,
        &mut account_switch::NativeCompanionActions,
    );

    // 向后兼容：旧前端未传参数时仍按“切换并启动”处理。
    if !should_launch_codex {
        return Ok(SwitchAccountResult {
            account_id: account.account_id,
            no_op: false,
            launched_app_path: None,
            used_fallback_cli: false,
            opencode_synced,
            opencode_sync_error,
            opencode_desktop_restarted,
            opencode_desktop_restart_error,
            restarted_editor_apps,
            editor_restart_error,
            provider_sync_error,
            local_project_preservation: None,
        });
    }

    #[cfg(target_os = "windows")]
    let (launched_app_path, used_fallback_cli) = {
        let _ = (configured_codex_launch_path, launch_codex_as_admin);
        windows_launch_plan
            .ok_or_else(|| "缺少切换前已验证的 Windows 启动目标。".to_string())?
            .launch(workspace_path.as_deref())
            .map_err(|error| format!("当前账号已切换，但桌面未能启动：{error}"))?
    };

    #[cfg(not(target_os = "windows"))]
    let (launched_app_path, used_fallback_cli) = (|| -> Result<(Option<String>, bool), String> {
        if let Some(path) =
            cli::find_configured_codex_app_path(configured_codex_launch_path.as_deref())
                .or_else(cli::find_codex_app_path)
        {
            launch_codex_app(&path, workspace_path.as_deref(), launch_codex_as_admin).map_err(
                |error| {
                    format!(
                        "当前账号已切换，但桌面未能启动（{}）：{error}",
                        path.display()
                    )
                },
            )?;
            return Ok((Some(path.to_string_lossy().to_string()), false));
        }

        #[cfg(target_os = "macos")]
        if workspace_path.is_none() {
            return Err(
                "当前账号已切换，但未检测到本地 Codex 应用；为避免再次创建名为 / 的项目，未执行 codex app 回退启动。"
                    .to_string(),
            );
        }

        let format_error =
            |error: String| format!("未检测到本地 Codex 应用，且通过 codex app 启动失败: {error}");
        let mut cmd = cli::new_codex_command(configured_codex_launch_path.as_deref())
            .map_err(&format_error)?;
        let codex_home = app_paths::codex_dir().map_err(&format_error)?;
        cmd.env("CODEX_HOME", codex_home);
        cmd.arg("app");
        if let Some(workspace) = workspace_path.as_deref() {
            cmd.arg(workspace);
        }
        cmd.spawn()
            .map_err(|error| format_error(error.to_string()))?;
        Ok((None, true))
    })()?;

    Ok(SwitchAccountResult {
        account_id: account.account_id,
        no_op: false,
        launched_app_path,
        used_fallback_cli,
        opencode_synced,
        opencode_sync_error,
        opencode_desktop_restarted,
        opencode_desktop_restart_error,
        restarted_editor_apps,
        editor_restart_error,
        provider_sync_error,
        local_project_preservation: None,
    })
}

fn should_capture_current_auth_for_active_profile(
    active_account: &StoredAccount,
    current_account_key: &str,
    current_auth: &serde_json::Value,
) -> bool {
    !matches!(active_account.source_kind, models::AccountSourceKind::Relay)
        && active_account.account_key() == current_account_key
        && auth::has_newer_auth_refresh_snapshot(current_auth, &active_account.auth_json)
}

fn capture_current_auth_for_active_profile(
    store_path: &std::path::Path,
    store: &mut AccountsStore,
) -> Result<bool, String> {
    let Some(active_id) = store.settings.active_account_id.clone() else {
        return Ok(false);
    };
    let Some(current_auth) = auth::read_current_codex_auth_optional()? else {
        return Ok(false);
    };
    let Some(current_account_key) = auth::auth_account_key(&current_auth) else {
        return Ok(false);
    };
    let Some(active_account) = store
        .accounts
        .iter_mut()
        .find(|account| account.id == active_id)
    else {
        return Ok(false);
    };
    if !should_capture_current_auth_for_active_profile(
        active_account,
        &current_account_key,
        &current_auth,
    ) {
        return Ok(false);
    }

    // Persist the running client's rotated refresh token before another profile
    // overwrites auth.json. Identity and monotonic timestamp checks above prevent
    // a stale or different account snapshot from contaminating this profile.
    active_account.auth_json = current_auth;
    active_account.updated_at = utils::now_unix_seconds();
    active_account.auth_refresh_blocked = false;
    active_account.auth_refresh_error = None;
    profile_files::sync_account_profile_in_store_path(store_path, active_account)?;
    log::info!(
        "切换前已保存当前账号由 ChatGPT/Codex 轮换后的授权快照 account_id={}",
        active_account.id
    );
    Ok(true)
}

fn should_noop_switch_account(
    store: &AccountsStore,
    account: &StoredAccount,
    current_account_key: Option<&str>,
    current_variant_key: Option<&str>,
) -> bool {
    if store.settings.active_account_id.as_deref() != Some(account.id.as_str()) {
        return false;
    }

    if current_variant_key == Some(account.variant_key().as_str()) {
        return true;
    }
    if current_variant_key.is_none() && current_account_key == Some(account.account_key().as_str())
    {
        return true;
    }

    false
}

fn noop_switch_account_result(account: &StoredAccount) -> SwitchAccountResult {
    SwitchAccountResult {
        account_id: account.account_id.clone(),
        no_op: true,
        launched_app_path: None,
        used_fallback_cli: false,
        opencode_synced: false,
        opencode_sync_error: None,
        opencode_desktop_restarted: false,
        opencode_desktop_restart_error: None,
        restarted_editor_apps: Vec::new(),
        editor_restart_error: None,
        provider_sync_error: None,
        local_project_preservation: None,
    }
}

async fn persist_switch_refresh_blocked(
    app: &AppHandle,
    state: &AppState,
    account_key: &str,
    blocked_message: &str,
) -> Result<(), String> {
    let _guard = state.store_lock.lock().await;
    let data_dir = app_paths::app_data_dir(app)?;
    let store_path = store::account_store_path_from_data_dir(&data_dir);
    store::update_account_group_refresh_state_in_path(
        &store_path,
        account_key,
        None,
        true,
        Some(blocked_message),
        utils::now_unix_seconds(),
        true,
    )?;
    Ok(())
}

fn launch_codex_app(
    path: &std::path::Path,
    workspace_path: Option<&str>,
    launch_as_admin: bool,
) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        let _ = launch_as_admin;
        macos_desktop::launch::launch(path, workspace_path)
    }

    #[cfg(target_os = "windows")]
    {
        if cli::is_windows_store_codex_path(path) {
            let _ = workspace_path;
            if launch_as_admin {
                return Err(
                    "微软商店版 Codex 不支持以管理员身份启动，请在设置里指定桌面版 Codex.exe 或安装 Codex CLI。"
                        .to_string(),
                );
            }
            return cli::launch_windows_store_codex();
        }

        if launch_as_admin {
            let args = workspace_path
                .map(|workspace| vec![workspace.to_string()])
                .unwrap_or_default();
            return cli::launch_elevated_process(path, &args)
                .map_err(|error| format!("启动 Codex 应用失败: {error}"));
        }

        let mut cmd = new_background_command(path);
        if let Some(workspace) = workspace_path {
            cmd.arg(workspace);
        }
        cmd.spawn()
            .map_err(|e| format!("启动 Codex 应用失败: {e}"))?;
        return Ok(());
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let _ = launch_as_admin;
        let mut cmd = Command::new(path);
        if let Some(workspace) = workspace_path {
            cmd.arg(workspace);
        }
        cmd.spawn()
            .map_err(|e| format!("启动 Codex 应用失败: {e}"))?;
        return Ok(());
    }

    #[cfg(not(any(unix, target_os = "windows")))]
    {
        let _ = path;
        let _ = workspace_path;
        let _ = launch_as_admin;
        Err("当前平台暂不支持直接启动 Codex 应用".to_string())
    }
}

fn normalize_switch_refresh_error(raw_error: &str) -> String {
    let normalized = raw_error.to_ascii_lowercase();
    if normalized.contains("refresh_token_reused")
        || is_invalid_refresh_grant(&normalized)
        || normalized
            .contains("your refresh token has already been used to generate a new access token")
        || normalized.contains("refresh token expired")
        || normalized.contains("refresh_token expired")
        || normalized.contains("expired refresh token")
        || normalized.contains("refresh token is expired")
        || normalized.contains("refresh token revoked")
        || normalized.contains("refresh_token_revoked")
        || normalized.contains("refresh token invalid")
        || normalized.contains("invalid refresh token")
    {
        return "当前账号的 refresh_token 已失效或已被轮换，请重新登录授权。".to_string();
    }
    if normalized.contains("please try signing in again")
        || normalized.contains("provided authentication token is expired")
        || normalized.contains("token is expired")
    {
        return "当前账号授权已过期，请重新登录授权。".to_string();
    }
    raw_error.to_string()
}

fn is_invalid_refresh_grant(normalized_error: &str) -> bool {
    normalized_error.contains("invalid_grant")
        && (normalized_error.contains("refresh")
            || normalized_error.contains("expired")
            || normalized_error.contains("revoked")
            || normalized_error.contains("invalid"))
}

#[tauri::command]
async fn get_api_proxy_status(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<ApiProxyStatus, String> {
    proxy_service::get_api_proxy_status_internal(&app, state.inner()).await
}

#[tauri::command]
async fn start_api_proxy(
    app: AppHandle,
    state: State<'_, AppState>,
    port: Option<u16>,
) -> Result<ApiProxyStatus, String> {
    proxy_service::start_api_proxy_internal(&app, state.inner(), port).await
}

#[tauri::command]
async fn stop_api_proxy(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<ApiProxyStatus, String> {
    proxy_service::stop_api_proxy_internal(&app, state.inner()).await
}

#[tauri::command]
async fn refresh_api_proxy_key(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<ApiProxyStatus, String> {
    proxy_service::refresh_api_proxy_key_internal(&app, state.inner()).await
}

#[tauri::command]
async fn codex_fast_mode(
    state: State<'_, AppState>,
    enabled: Option<bool>,
) -> Result<Option<bool>, String> {
    proxy_service::codex_fast_mode_internal(state.inner(), enabled).await
}

#[tauri::command]
async fn bind_codex_to_api_proxy(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<ApiProxyStatus, String> {
    proxy_service::bind_codex_to_api_proxy_internal(&app, state.inner()).await
}

#[tauri::command]
async fn restore_codex_proxy_binding(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<ApiProxyStatus, String> {
    proxy_service::restore_codex_proxy_binding_internal(&app, state.inner()).await
}

#[tauri::command]
async fn list_api_proxy_keys(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Vec<ApiProxyKey>, String> {
    proxy_service::list_api_proxy_keys_internal(&app, state.inner()).await
}

#[tauri::command]
async fn create_api_proxy_key(
    app: AppHandle,
    state: State<'_, AppState>,
    input: CreateApiProxyKeyInput,
) -> Result<Vec<ApiProxyKey>, String> {
    proxy_service::create_api_proxy_key_internal(&app, state.inner(), input).await
}

#[tauri::command]
async fn update_api_proxy_key(
    app: AppHandle,
    state: State<'_, AppState>,
    input: UpdateApiProxyKeyInput,
) -> Result<Vec<ApiProxyKey>, String> {
    proxy_service::update_api_proxy_key_internal(&app, state.inner(), input).await
}

#[tauri::command]
async fn delete_api_proxy_key(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<Vec<ApiProxyKey>, String> {
    proxy_service::delete_api_proxy_key_internal(&app, state.inner(), id).await
}

#[tauri::command]
async fn regenerate_api_proxy_key(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<Vec<ApiProxyKey>, String> {
    proxy_service::regenerate_api_proxy_key_internal(&app, state.inner(), id).await
}

#[tauri::command]
async fn get_api_proxy_key_usage_logs(
    app: AppHandle,
    state: State<'_, AppState>,
    limit: Option<usize>,
) -> Result<Vec<ApiProxyKeyUsageLogEntry>, String> {
    proxy_service::get_api_proxy_key_usage_logs_internal(&app, state.inner(), limit).await
}

#[tauri::command]
async fn get_api_proxy_usage_stats(
    app: AppHandle,
    state: State<'_, AppState>,
    range_seconds: Option<i64>,
) -> Result<ApiProxyUsageStats, String> {
    proxy_service::get_api_proxy_usage_stats_internal(&app, state.inner(), range_seconds).await
}

#[tauri::command]
async fn export_api_proxy_usage(
    app: AppHandle,
    state: State<'_, AppState>,
    range_seconds: Option<i64>,
    key_id: Option<String>,
) -> Result<Option<String>, String> {
    let default_file_name = format!("api-proxy-usage-{}.csv", utils::now_unix_seconds());
    let selected_path = tauri::async_runtime::spawn_blocking(move || {
        FileDialog::new()
            .set_title("导出 API 反代用量")
            .add_filter("CSV", &["csv"])
            .set_file_name(&default_file_name)
            .save_file()
    })
    .await
    .map_err(|error| format!("打开 API 反代用量导出窗口失败: {error}"))?;
    let Some(selected_path) = selected_path else {
        return Ok(None);
    };
    let export_path = ensure_extension(selected_path, "csv");
    proxy_service::export_api_proxy_usage_internal(
        &app,
        state.inner(),
        range_seconds,
        key_id,
        export_path.clone(),
    )
    .await?;
    Ok(Some(export_path.to_string_lossy().to_string()))
}

#[tauri::command]
async fn clear_api_proxy_usage_stats(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    proxy_service::clear_api_proxy_usage_stats_internal(&app, state.inner()).await
}

#[tauri::command]
async fn get_api_proxy_supported_models(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Vec<String>, String> {
    proxy_service::refresh_desktop_proxy_models(&app, state.inner()).await
}

#[tauri::command]
async fn get_cloudflared_status(state: State<'_, AppState>) -> Result<CloudflaredStatus, String> {
    cloudflared_service::get_cloudflared_status_internal(state.inner()).await
}

#[tauri::command]
async fn install_cloudflared(state: State<'_, AppState>) -> Result<CloudflaredStatus, String> {
    cloudflared_service::install_cloudflared_internal(state.inner()).await
}

#[tauri::command]
async fn start_cloudflared_tunnel(
    app: AppHandle,
    state: State<'_, AppState>,
    input: StartCloudflaredTunnelInput,
) -> Result<CloudflaredStatus, String> {
    cloudflared_service::start_cloudflared_tunnel_internal(&app, state.inner(), input).await
}

#[tauri::command]
async fn stop_cloudflared_tunnel(state: State<'_, AppState>) -> Result<CloudflaredStatus, String> {
    cloudflared_service::stop_cloudflared_tunnel_internal(state.inner()).await
}

#[tauri::command]
async fn get_remote_proxy_status(server: RemoteServerConfig) -> Result<RemoteProxyStatus, String> {
    remote_service::get_remote_proxy_status_internal(server).await
}

#[tauri::command]
async fn deploy_remote_proxy(
    app: AppHandle,
    input: DeployRemoteProxyInput,
) -> Result<RemoteProxyStatus, String> {
    remote_service::deploy_remote_proxy_internal(&app, input).await
}

#[tauri::command]
async fn start_remote_proxy(server: RemoteServerConfig) -> Result<RemoteProxyStatus, String> {
    remote_service::start_remote_proxy_internal(server).await
}

#[tauri::command]
async fn stop_remote_proxy(server: RemoteServerConfig) -> Result<RemoteProxyStatus, String> {
    remote_service::stop_remote_proxy_internal(server).await
}

#[tauri::command]
async fn read_remote_proxy_logs(
    server: RemoteServerConfig,
    lines: Option<usize>,
) -> Result<String, String> {
    remote_service::read_remote_proxy_logs_internal(server, lines.unwrap_or(120)).await
}

#[tauri::command]
async fn pick_local_identity_file() -> Result<Option<String>, String> {
    remote_service::pick_local_identity_file_internal().await
}

#[tauri::command]
async fn is_sshpass_available() -> Result<bool, String> {
    Ok(remote_service::is_sshpass_available_internal().await)
}

#[tauri::command]
async fn install_sshpass() -> Result<(), String> {
    remote_service::install_sshpass_internal().await
}

fn force_stop_running_codex() -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        stop_running_macos_codex_processes()?;
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let _ = Command::new("pkill").args(["-9", "-x", "Codex"]).status();
    }

    Ok(())
}

fn handle_window_close_to_background(window: &tauri::Window, event: &WindowEvent) {
    window_state::on_event(window, event);
    if let WindowEvent::CloseRequested { api, .. } = event {
        api.prevent_close();
        if let Err(err) = window.hide() {
            log::warn!("隐藏窗口失败: {err}");
        } else {
            let _ = window
                .app_handle()
                .emit(MAIN_WINDOW_VISIBILITY_CHANGED_EVENT, false);
        }
        #[cfg(target_os = "macos")]
        {
            // 仅隐藏主窗口到后台时，同时隐藏 Dock 图标；
            // 应用仍继续运行，可从状态栏再次打开。
            if let Err(err) = window.app_handle().set_dock_visibility(false) {
                log::warn!("隐藏 Dock 图标失败: {err}");
            }
        }
    }
}

pub(crate) fn restore_main_window(app: &AppHandle) {
    #[cfg(target_os = "macos")]
    if let Err(err) = app.set_dock_visibility(true) {
        log::warn!("恢复 Dock 图标失败: {err}");
    }

    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
        let _ = app.emit(MAIN_WINDOW_VISIBILITY_CHANGED_EVENT, true);
    }
}

async fn auto_start_api_proxy_if_enabled(app: AppHandle) {
    let state = app.state::<AppState>();
    let (should_auto_start, saved_port) = {
        let _guard = state.store_lock.lock().await;
        match store::load_store(&app) {
            Ok(store) => (
                store.settings.auto_start_api_proxy,
                store.settings.api_proxy_port,
            ),
            Err(err) => {
                log::warn!("读取自动启动 API 反代设置失败: {err}");
                (false, 8787)
            }
        }
    };

    if !should_auto_start {
        return;
    }

    if let Err(err) =
        proxy_service::start_api_proxy_internal(&app, state.inner(), Some(saved_port)).await
    {
        log::warn!("应用启动时自动启动 API 反代失败: {err}");
    }
}

fn start_periodic_usage_refresh_loop(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        loop {
            tokio::time::sleep(Duration::from_secs(PERIODIC_USAGE_REFRESH_INTERVAL_SECS)).await;
            let state = app.state::<AppState>();
            account_service::detection::schedule(app.clone());
            log::info!("USAGE_REFRESH_SCHEDULE source=periodic-background action=request");
            match account_service::refresh_all_usage_coordinated(
                &app,
                state.inner(),
                false,
                "periodic-background",
            )
            .await
            {
                Ok(mut summaries) => {
                    match account_service::run_auto_account_warmups_internal(&app, state.inner())
                        .await
                    {
                        Ok(Some(warmed_summaries)) => summaries = warmed_summaries,
                        Ok(None) => {}
                        Err(error) => log::warn!(
                            "ACCOUNT_WARMUP trigger=auto action=cycle-failed error={error}"
                        ),
                    }
                    if let Err(error) = tray::update_usage_surfaces_snapshot(&app, &summaries) {
                        log::warn!("更新周期额度展示失败: {error}");
                    }
                    if let Err(error) = app.emit(PERIODIC_USAGE_REFRESHED_EVENT, &summaries) {
                        log::warn!("发送周期额度刷新事件失败: {error}");
                    }
                }
                Err(error) => {
                    tray::update_usage_surfaces_error(&app, &error);
                    log::warn!("周期额度刷新失败: {error}");
                }
            }
        }
    });
}

#[cfg(target_os = "macos")]
fn setup_macos_app_menu(app: &AppHandle) -> Result<(), String> {
    use tauri::menu::AboutMetadata;
    use tauri::menu::Menu;
    use tauri::menu::MenuItem;
    use tauri::menu::PredefinedMenuItem;
    use tauri::menu::Submenu;
    use tauri::menu::HELP_SUBMENU_ID;
    use tauri::menu::WINDOW_SUBMENU_ID;

    let locale = i18n::app_locale(app);
    let package_info = app.package_info();
    let app_name = package_info.name.clone();
    let app_version = package_info.version.to_string();
    let about_label = i18n::app_menu_about(locale, &app_name);
    let settings_label = i18n::app_menu_settings(locale);
    let check_updates_label = i18n::app_menu_check_updates(locale);
    let about_metadata = AboutMetadata {
        name: Some(app_name.clone()),
        version: Some(app_version.clone()),
        short_version: Some(app_version),
        copyright: app.config().bundle.copyright.clone(),
        authors: app
            .config()
            .bundle
            .publisher
            .clone()
            .map(|publisher| vec![publisher]),
        icon: Some(APP_MENU_ABOUT_ICON),
        ..Default::default()
    };

    let app_menu = Submenu::with_items(
        app,
        app_name,
        true,
        &[
            &PredefinedMenuItem::about(app, Some(&about_label), Some(about_metadata))
                .map_err(|e| format!("创建关于菜单失败: {e}"))?,
            &PredefinedMenuItem::separator(app).map_err(|e| format!("创建菜单分隔符失败: {e}"))?,
            &MenuItem::with_id(
                app,
                APP_MENU_SETTINGS_ID,
                settings_label,
                true,
                Some("CmdOrCtrl+,"),
            )
            .map_err(|e| format!("创建设置菜单失败: {e}"))?,
            &MenuItem::with_id(
                app,
                APP_MENU_CHECK_UPDATES_ID,
                check_updates_label,
                true,
                None::<&str>,
            )
            .map_err(|e| format!("创建更新菜单失败: {e}"))?,
            &PredefinedMenuItem::separator(app).map_err(|e| format!("创建菜单分隔符失败: {e}"))?,
            &PredefinedMenuItem::services(app, None)
                .map_err(|e| format!("创建服务菜单失败: {e}"))?,
            &PredefinedMenuItem::separator(app).map_err(|e| format!("创建菜单分隔符失败: {e}"))?,
            &PredefinedMenuItem::hide(app, None).map_err(|e| format!("创建隐藏菜单失败: {e}"))?,
            &PredefinedMenuItem::hide_others(app, None)
                .map_err(|e| format!("创建隐藏其他菜单失败: {e}"))?,
            &PredefinedMenuItem::show_all(app, None)
                .map_err(|e| format!("创建全部显示菜单失败: {e}"))?,
            &PredefinedMenuItem::separator(app).map_err(|e| format!("创建菜单分隔符失败: {e}"))?,
            &PredefinedMenuItem::quit(app, None).map_err(|e| format!("创建退出菜单失败: {e}"))?,
        ],
    )
    .map_err(|e| format!("创建应用菜单失败: {e}"))?;

    #[cfg(debug_assertions)]
    {
        let open_quota_onboarding = MenuItem::with_id(
            app,
            APP_MENU_OPEN_QUOTA_ONBOARDING_ID,
            "Open Quota Setup Preview",
            true,
            None::<&str>,
        )
        .map_err(|e| format!("创建额度首屏调试菜单失败: {e}"))?;
        // Keep the preview command next to Settings and Check for Updates. The
        // following production separator remains in place after this insertion.
        app_menu
            .insert(&open_quota_onboarding, 4)
            .map_err(|e| format!("插入额度首屏调试菜单失败: {e}"))?;
    }

    let file_menu = Submenu::with_items(
        app,
        "File",
        true,
        &[&PredefinedMenuItem::close_window(app, None)
            .map_err(|e| format!("创建关闭窗口菜单失败: {e}"))?],
    )
    .map_err(|e| format!("创建文件菜单失败: {e}"))?;

    let edit_menu = Submenu::with_items(
        app,
        "Edit",
        true,
        &[
            &PredefinedMenuItem::undo(app, None).map_err(|e| format!("创建撤销菜单失败: {e}"))?,
            &PredefinedMenuItem::redo(app, None).map_err(|e| format!("创建重做菜单失败: {e}"))?,
            &PredefinedMenuItem::separator(app).map_err(|e| format!("创建菜单分隔符失败: {e}"))?,
            &PredefinedMenuItem::cut(app, None).map_err(|e| format!("创建剪切菜单失败: {e}"))?,
            &PredefinedMenuItem::copy(app, None).map_err(|e| format!("创建复制菜单失败: {e}"))?,
            &PredefinedMenuItem::paste(app, None).map_err(|e| format!("创建粘贴菜单失败: {e}"))?,
            &PredefinedMenuItem::select_all(app, None)
                .map_err(|e| format!("创建全选菜单失败: {e}"))?,
        ],
    )
    .map_err(|e| format!("创建编辑菜单失败: {e}"))?;

    let view_menu = Submenu::with_items(
        app,
        "View",
        true,
        &[&PredefinedMenuItem::fullscreen(app, None)
            .map_err(|e| format!("创建全屏菜单失败: {e}"))?],
    )
    .map_err(|e| format!("创建视图菜单失败: {e}"))?;

    let window_menu = Submenu::with_id_and_items(
        app,
        WINDOW_SUBMENU_ID,
        "Window",
        true,
        &[
            &PredefinedMenuItem::minimize(app, None)
                .map_err(|e| format!("创建最小化菜单失败: {e}"))?,
            &PredefinedMenuItem::maximize(app, None)
                .map_err(|e| format!("创建缩放菜单失败: {e}"))?,
            &PredefinedMenuItem::separator(app).map_err(|e| format!("创建菜单分隔符失败: {e}"))?,
            &PredefinedMenuItem::close_window(app, None)
                .map_err(|e| format!("创建关闭窗口菜单失败: {e}"))?,
        ],
    )
    .map_err(|e| format!("创建窗口菜单失败: {e}"))?;

    let help_menu = Submenu::with_id_and_items(app, HELP_SUBMENU_ID, "Help", true, &[])
        .map_err(|e| format!("创建帮助菜单失败: {e}"))?;

    let menu = Menu::with_items(
        app,
        &[
            &app_menu,
            &file_menu,
            &edit_menu,
            &view_menu,
            &window_menu,
            &help_menu,
        ],
    )
    .map_err(|e| format!("创建顶部菜单失败: {e}"))?;

    app.set_menu(menu)
        .map(|_| ())
        .map_err(|e| format!("安装顶部菜单失败: {e}"))
}

#[cfg(not(target_os = "macos"))]
fn setup_macos_app_menu(_app: &AppHandle) -> Result<(), String> {
    Ok(())
}

fn handle_menu_event(app: &AppHandle, event: tauri::menu::MenuEvent) {
    let id = event.id().as_ref();
    if id == APP_MENU_SETTINGS_ID {
        restore_main_window(app);
        let _ = app.emit(APP_MENU_OPEN_SETTINGS_EVENT, ());
        return;
    }

    if id == APP_MENU_CHECK_UPDATES_ID {
        restore_main_window(app);
        let _ = app.emit(APP_MENU_CHECK_UPDATE_EVENT, ());
        return;
    }

    #[cfg(all(target_os = "macos", debug_assertions))]
    if id == APP_MENU_OPEN_QUOTA_ONBOARDING_ID {
        restore_main_window(app);
        let _ = app.emit(APP_MENU_OPEN_QUOTA_ONBOARDING_EVENT, ());
        return;
    }

    tray::handle_status_bar_menu_event(app, event);
}

/// Recovery-required is an interactive startup state, not a fatal setup error.
fn startup_store_ready(result: Result<(), String>) -> Result<bool, String> {
    match result {
        Ok(()) => Ok(true),
        Err(error) if error == "PROJECT_SHARING_RECOVERY_REQUIRED" => {
            log::warn!("PROJECT_SHARING_RECOVERY_REQUIRED");
            Ok(false)
        }
        Err(error) => Err(error),
    }
}

// ===== App Bootstrap =====

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            log::info!("检测到重复启动请求，切换到现有实例");
            restore_main_window(app);
        }))
        .manage(AppState::default())
        .manage(claude::ClaudeState::default())
        .manage(antigravity::AntigravityState::default())
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            None,
        ))
        .on_menu_event(handle_menu_event)
        .on_window_event(handle_window_close_to_background)
        .setup(|app| {
            utils::prepare_process_path();
            claude::start_maintenance(app.handle().clone());
            antigravity::warmup::start(app.handle().clone());
            window_state::restore(app.handle());

            if cfg!(debug_assertions) {
                app.handle().plugin(
                    tauri_plugin_log::Builder::default()
                        .level(log::LevelFilter::Info)
                        .build(),
                )?;
            }

            #[cfg(debug_assertions)]
            auth::log_current_auth_parse_diagnostic("startup");

            if let Err(err) = settings_service::sync_autostart_from_store(app.handle()) {
                log::warn!("启动时同步开机启动状态失败: {err}");
            }
            // 启动阶段先同步当前本机登录账号，再初始化状态栏，保证首次展示即一致。
            let store_ready =
                startup_store_ready(store::sync_current_auth_account_on_startup(app.handle()))?;
            setup_macos_app_menu(app.handle())?;
            if store_ready {
                tray::setup_system_tray(app.handle())?;
            }
            start_periodic_usage_refresh_loop(app.handle().clone());
            github_star::start();
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_tray_visual_previews,
            list_accounts,
            import_current_auth_account,
            create_api_account,
            update_api_account,
            test_api_account_connection,
            import_auth_json_accounts,
            export_accounts_zip,
            delete_account,
            update_account_label,
            update_account_api_proxy_enabled,
            refresh_all_usage,
            warmup_account,
            detect_account_model,
            use_reset_credit,
            get_codex_token_usage,
            get_codex_cost_analytics,
            get_cached_codex_cost_analytics,
            refresh_codex_cost_analytics,
            export_codex_cost_analytics,
            delete_codex_session,
            get_app_settings,
            update_app_settings,
            get_windows_widgets_enabled,
            open_windows_taskbar_settings,
            detect_codex_app,
            list_installed_editor_apps,
            is_opencode_desktop_app_installed,
            open_external_url,
            authorization_apps::list_authorization_apps,
            authorization_apps::choose_authorization_app,
            authorization_apps::open_authorization_url,
            claude::claude_list_accounts,
            antigravity::antigravity_list_accounts,
            antigravity::warmup::antigravity_get_warmup,
            antigravity::warmup::antigravity_set_warmup,
            antigravity::antigravity_refresh_quota,
            antigravity::antigravity_get_token_usage,
            antigravity::antigravity_prepare_oauth,
            antigravity::antigravity_complete_oauth,
            antigravity::antigravity_cancel_oauth,
            antigravity::antigravity_import_current,
            antigravity::antigravity_import_accounts,
            antigravity::antigravity_export_accounts,
            antigravity::antigravity_switch_account,
            antigravity::antigravity_delete_account,
            claude::claude_import_desktop_account,
            claude::claude_switch_desktop_account,
            claude::claude_prepare_oauth,
            claude::claude_cancel_oauth,
            claude::claude_complete_oauth,
            claude::claude_import_accounts,
            claude::claude_save_api_account,
            claude::claude_switch_account,
            claude::claude_refresh_usage,
            claude::claude_refresh_accounts,
            claude::claude_delete_account,
            pick_codex_launch_path,
            get_runtime_platform,
            is_debug_build,
            prepare_oauth_login,
            complete_oauth_callback_login,
            cancel_oauth_login,
            switch_account_and_launch,
            preview_local_project_switch,
            recover_local_project_switch,
            get_api_proxy_status,
            start_api_proxy,
            stop_api_proxy,
            refresh_api_proxy_key,
            codex_fast_mode,
            bind_codex_to_api_proxy,
            restore_codex_proxy_binding,
            list_api_proxy_keys,
            create_api_proxy_key,
            update_api_proxy_key,
            delete_api_proxy_key,
            regenerate_api_proxy_key,
            get_api_proxy_key_usage_logs,
            get_api_proxy_usage_stats,
            export_api_proxy_usage,
            clear_api_proxy_usage_stats,
            get_api_proxy_supported_models,
            get_cloudflared_status,
            install_cloudflared,
            start_cloudflared_tunnel,
            stop_cloudflared_tunnel,
            get_remote_proxy_status,
            deploy_remote_proxy,
            start_remote_proxy,
            stop_remote_proxy,
            read_remote_proxy_logs,
            pick_local_identity_file,
            is_sshpass_available,
            install_sshpass
        ])
        .build(tauri::generate_context!())
        .expect("error while building tauri application");

    app.run(|app_handle, event| match event {
        tauri::RunEvent::ExitRequested { .. } => window_state::save(app_handle),
        tauri::RunEvent::Ready => {
            let app_handle = app_handle.clone();
            tauri::async_runtime::spawn(async move {
                auto_start_api_proxy_if_enabled(app_handle).await;
            });
        }
        #[cfg(target_os = "macos")]
        tauri::RunEvent::Reopen { .. } => {
            restore_main_window(app_handle);
        }
        _ => {}
    });
}

pub fn try_run_cli_from_env() -> bool {
    command_line::try_run_from_env()
}

pub fn run_cli_from_env() -> ! {
    command_line::run_from_env_or_exit()
}

#[cfg(test)]
mod recovery_startup_tests {
    #[test]
    fn pending_store_keeps_interactive_startup_available_without_default_store() {
        assert_eq!(
            super::startup_store_ready(Err("PROJECT_SHARING_RECOVERY_REQUIRED".into())).unwrap(),
            false
        );
        assert_eq!(super::startup_store_ready(Ok(())).unwrap(), true);
        assert!(
            super::startup_store_ready(Err("synthetic unrelated startup failure".into())).is_err()
        );
    }
}
