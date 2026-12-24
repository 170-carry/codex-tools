//! One batch at a time. Fingerprints run serially, drawings finish independently.
use super::*;
use crate::models::{AppSettings, ModelDetectionResult, ModelWarning, PelicanPreview, PelicanResult};
use axum::{
    body::Body,
    http::{HeaderMap, StatusCode},
    response::IntoResponse,
    routing::post,
    Json, Router,
};
use serde_json::Value;
use tauri::Emitter;

#[derive(Clone, Copy, PartialEq, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase")]
enum DetectionMode {
    Fingerprint,
    Pelican,
}

#[derive(serde::Deserialize)]
pub(crate) struct DetectionRequest {
    ids: Vec<String>,
    mode: DetectionMode,
    model: String,
}

pub(crate) fn preview_path(dir: &Path, id: &str) -> PathBuf {
    let name = crate::store_lock::digest(id.as_bytes());
    dir.join("pelicans").join(format!("{name}.html"))
}

pub(crate) fn schedule(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        if let Err(error) = run(&app, app.state::<AppState>().inner(), None).await {
            log::warn!("Scheduled model check failed: {error}");
        }
    });
}

fn due(settings: &AppSettings, id: &str, now: i64) -> bool {
    let config = &settings.model_detection;
    config.enabled
        && config.interval_hours > 0
        && config.account_ids.iter().any(|selected| selected == id)
        && !settings.model_detection_results.get(id).is_some_and(|r| {
            r.model == config.model
                && now.saturating_sub(r.checked_at) < i64::from(config.interval_hours) * 3600
        })
}

pub(crate) async fn run(
    app: &AppHandle,
    state: &AppState,
    manual: Option<DetectionRequest>,
) -> Result<(), String> {
    let Ok(_operation) = state.model_detection_lock.try_lock() else {
        return if manual.is_some() {
            Err("已有检测正在进行".into())
        } else {
            Ok(())
        };
    };
    let result = run_batch(app, state, manual).await;
    let _ = app.emit("model-detection-running", Value::Null);
    result
}

async fn run_batch(
    app: &AppHandle,
    state: &AppState,
    manual: Option<DetectionRequest>,
) -> Result<(), String> {
    let automatic = manual.is_none();
    let request = match manual {
        Some(request) => request,
        None => {
            let _guard = state.store_lock.lock().await;
            let settings = load_store(app)?.settings;
            let now = now_unix_seconds();
            let ids = settings
                .model_detection
                .account_ids
                .iter()
                .filter(|id| due(&settings, id, now))
                .cloned()
                .collect();
            DetectionRequest {
                ids,
                mode: DetectionMode::Fingerprint,
                model: settings.model_detection.model,
            }
        }
    };
    if request.mode == DetectionMode::Fingerprint {
        for (index, id) in request.ids.iter().enumerate() {
            report_progress(app, request.mode, [id], index, request.ids.len());
            run_account(app, state, id, &request, automatic).await?;
        }
        return Ok(());
    }

    // One pending future per selected account. Only a ready response wakes its task.
    let mut running: HashSet<&str> = request.ids.iter().map(String::as_str).collect();
    let total = running.len();
    let mut jobs = stream::FuturesUnordered::new();
    for &id in &running {
        let job = run_account(app, state, id, &request, automatic);
        jobs.push(async move { (id, job.await) });
    }
    report_progress(app, request.mode, &running, 0, total);
    let mut batch_result = Ok(());
    while let Some((id, result)) = jobs.next().await {
        // A local save error must not cancel drawings already submitted elsewhere.
        batch_result = batch_result.and(result);
        running.remove(id);
        if !running.is_empty() {
            report_progress(app, request.mode, &running, total - running.len(), total);
        }
    }
    batch_result
}

fn report_progress(
    app: &AppHandle,
    mode: DetectionMode,
    running: impl serde::Serialize,
    completed: usize,
    total: usize,
) {
    let _ = app.emit("model-detection-running", serde_json::json!({
        "mode": mode, "runningIds": running, "completed": completed, "total": total,
    }));
}

async fn run_account(
    app: &AppHandle,
    state: &AppState,
    id: &str,
    request: &DetectionRequest,
    automatic: bool,
) -> Result<(), String> {
    let mode = request.mode;
    let model = &request.model;
    let account = {
        let _guard = state.store_lock.lock().await;
        let store = load_store(app)?;
        if automatic && !due(&store.settings, id, now_unix_seconds()) {
            return Ok(());
        }
        let Some(account) = store
            .accounts
            .into_iter()
            .find(|a| a.id == id && matches!(a.source_kind, AccountSourceKind::Chatgpt))
        else {
            if automatic || request.ids.len() > 1 {
                return Ok(());
            }
            return Err("找不到要检测的 ChatGPT 账号".into());
        };
        account
    };
    let outcome = check_account(app, state, &account, model, mode, automatic).await;
    if matches!(outcome, Err("cancelled")) {
        return Ok(());
    }
    let _guard = state.store_lock.lock().await;
    let mut store = load_store(app)?;
    if !store
        .accounts
        .iter()
        .any(|a| a.id == id && a.account_key() == account.account_key())
        || (mode == DetectionMode::Fingerprint && model != &store.settings.model_detection.model)
    {
        return Ok(());
    }
    let now = now_unix_seconds();
    match mode {
        DetectionMode::Fingerprint => {
            let result = classify(&store.settings, id, outcome, now);
            store.settings.model_detection_results.insert(id.to_owned(), result);
            save_store(app, &store)?;
            let _ = app.emit("model-detection-results", &store.settings.model_detection_results);
        }
        DetectionMode::Pelican => {
            let path = preview_path(&app_paths::app_data_dir(app)?, id);
            save_drawing(&mut store.settings, &path, id, model, outcome, now);
            save_store(app, &store)?;
            let _ = app.emit("pelican-results", &store.settings.pelican_results);
        }
    }
    Ok(())
}

fn save_drawing(
    settings: &mut AppSettings,
    path: &Path,
    id: &str,
    model: &str,
    outcome: Result<Value, &'static str>,
    now: i64,
) {
    let saved = outcome.and_then(|html| {
        let html = html.as_str().ok_or("invalid")?;
        crate::store_lock::atomic_write(path, html.as_bytes()).map_err(|_| "failed")
    });
    let preview = if saved.is_ok() {
        Some(PelicanPreview { model: model.to_owned(), checked_at: now })
    } else {
        settings.pelican_results.get(id).and_then(|r| r.preview.clone())
    };
    let result = PelicanResult {
        model: model.to_owned(),
        checked_at: now,
        status: saved.err().unwrap_or("drawn").into(),
        preview,
    };
    settings.pelican_results.insert(id.to_owned(), result);
}

async fn check_account(
    app: &AppHandle,
    state: &AppState,
    account: &StoredAccount,
    model: &str,
    mode: DetectionMode,
    automatic: bool,
) -> Result<Value, &'static str> {
    if account.auth_refresh_blocked {
        return Err("auth");
    }
    let key = account.account_key();
    let mut auth = refresh_latest_auth_json_if_newer(app, state, &key, &account.auth_json).await;
    if auth_tokens_need_refresh(&auth) {
        let refreshed = refresh_account_auth_with_operation_guard(app, state, &key, &auth)
            .await
            .map_err(|_| "auth")?;
        if refreshed.persist_error.is_some() {
            return Err("auth");
        }
        auth = refreshed.auth_json;
    }
    if extract_auth(&auth).is_err() {
        return Err("auth");
    }
    {
        let _guard = state.store_lock.lock().await;
        let mut store = load_store(app).map_err(|_| "failed")?;
        if (mode == DetectionMode::Fingerprint && store.settings.model_detection.model != model)
            || (automatic && !due(&store.settings, &account.id, now_unix_seconds()))
            || !store
                .accounts
                .iter()
                .any(|a| a.id == account.id && a.account_key() == key)
        {
            return Err("cancelled");
        }
        if mode == DetectionMode::Fingerprint {
            record_attempt(app, &mut store, &account.id)?;
        }
    }
    if mode == DetectionMode::Pelican {
        return proxy_service::draw_pelican(&auth, model).await.map(Value::String);
    }
    let resources = app.path().resource_dir().map_err(|_| "runtime")?;
    let script = resources.join("detector/node_modules/lmfpd/bin/fpd.js");
    #[cfg(debug_assertions)]
    let script = if script.is_file() {
        script
    } else {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("detector/node_modules/lmfpd/bin/fpd.js")
    };
    detect(&script, auth, model).await
}

fn record_attempt(
    app: &AppHandle,
    store: &mut AccountsStore,
    id: &str,
) -> Result<(), &'static str> {
    let attempt = classify(&store.settings, id, Err("interrupted"), now_unix_seconds());
    store
        .settings
        .model_detection_results
        .insert(id.to_owned(), attempt);
    save_store(app, store).map_err(|_| "failed")
}

// The CLI gets a random loopback credential, never the saved bearer or refresh token.
// Reuse the app's Responses transport without enabling the user's public proxy.
async fn detect(script: &Path, auth: Value, model: &str) -> Result<Value, &'static str> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(120))
        .build()
        .map_err(|_| "failed")?;
    let expected = model.to_string();
    with_detector(script, model, move |prompt| {
        let client = client.clone();
        let auth = auth.clone();
        let model = expected.clone();
        async move {
            let response = proxy_service::send_model_challenge(&client, &auth, &model, &prompt)
                .await
                .map_err(|_| StatusCode::BAD_GATEWAY)?;
            if !response.status().is_success() {
                return Err(response.status());
            }
            Ok(Body::from_stream(response.bytes_stream()))
        }
    })
    .await
}

async fn with_detector<F, Fut>(
    script: &Path,
    model: &str,
    forward: F,
) -> Result<Value, &'static str>
where
    F: Fn(String) -> Fut + Clone + Send + Sync + 'static,
    Fut: std::future::Future<Output = Result<Body, StatusCode>> + Send + 'static,
{
    if !script.is_file() {
        return Err("runtime");
    }
    let key = uuid::Uuid::new_v4().to_string();
    let authorization = format!("Bearer {key}");
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
        .await
        .map_err(|_| "failed")?;
    let address = listener.local_addr().map_err(|_| "failed")?;
    let remaining = std::sync::Arc::new(tokio::sync::Semaphore::new(3));
    let router = Router::new().route(
        "/v1/responses",
        post(
            move |headers: HeaderMap, Json(body): Json<Value>| async move {
                if headers.get("authorization").and_then(|h| h.to_str().ok())
                    != Some(authorization.as_str())
                {
                    return Err(StatusCode::UNAUTHORIZED);
                }
                let prompt = body["input"][0]["content"]
                    .as_str()
                    .ok_or(StatusCode::BAD_REQUEST)?;
                remaining
                    .try_acquire()
                    .map_err(|_| StatusCode::TOO_MANY_REQUESTS)?
                    .forget();
                let stream = forward(prompt.to_owned()).await?;
                Ok((
                    [
                        ("content-type", "text/event-stream"),
                        ("connection", "close"),
                    ],
                    stream,
                )
                    .into_response())
            },
        ),
    );
    let node = crate::utils::find_command_path("node").ok_or("runtime")?;
    let mut command = tokio::process::Command::from(crate::utils::new_background_command(node));
    command
        .arg(script)
        .args([
            "--model",
            model,
            "--json",
            "--no-update-check",
            "--count",
            "3",
            "--parallel",
            "3",
            "--retries",
            "0",
            "--timeout",
            "120",
            "--effort",
            "low",
        ])
        .env_clear()
        .env("BASE_URL", format!("http://{address}/v1"))
        .env("API_KEY", key)
        .kill_on_drop(true);
    for name in ["SystemRoot", "PATH", "TEMP", "TMP", "HOME", "USERPROFILE"] {
        if let Some(value) = std::env::var_os(name) {
            command.env(name, value);
        }
    }
    let output = tokio::select! {
        _ = axum::serve(listener, router) => return Err("failed"),
        result = tokio::time::timeout(Duration::from_secs(150), command.output()) =>
            result.map_err(|_| "timeout")?.map_err(|_| "runtime")?,
    };
    if !output.status.success() {
        return Err(if output.stdout.is_empty() {
            "runtime"
        } else {
            "failed"
        });
    }
    serde_json::from_slice(&output.stdout).map_err(|_| "failed")
}

fn reference(model: &str) -> &str {
    // The pinned bank groups these two endpoints under one reference fingerprint.
    if model == "gpt-6.1-sol" {
        "gpt-6-astra"
    } else {
        model
    }
}

fn reliable_sample(text: &str) -> bool {
    // Dubias flags a sample if the smallest valid number in the longest run is >= 200.
    let mut longest = (0, false);
    for run in text.split(char::is_alphabetic) {
        let numbers = run
            .split(|c: char| !c.is_ascii_digit())
            .filter_map(|n| n.parse::<u16>().ok())
            .filter(|n| (1..=355).contains(n));
        let mut current = (0, false);
        for value in numbers {
            current.0 += 1;
            current.1 |= value < 200;
        }
        if current.0 > longest.0 {
            longest = current;
        }
    }
    longest.1
}

fn ranking<'a>(report: &'a Value, model: &str) -> Option<(&'a str, f64)> {
    let analysis = &report["analysis"];
    let outputs = report["outputs"].as_array()?;
    let results = analysis["results"].as_array()?;
    if report["schema"] != "fpd-detection-v1"
        || report["cancelled"] != false
        || report["request"]["model"] != model
        || report["scored_rounds"] != 1
        || analysis["used_outputs"] != 3
        || analysis["probability_status"] != "reference_calibrated"
        || outputs.len() != 3
        || !outputs
            .iter()
            .all(|o| o["text"].as_str().is_some_and(reliable_sample))
        || !results.iter().any(|r| r["model"] == reference(model))
    {
        return None;
    }
    let first = results.first()?;
    let candidate = first["model"].as_str()?;
    let probability = first["probability"].as_f64()?;
    (!candidate.is_empty() && (0.0..=1.0).contains(&probability))
        .then_some((candidate, probability))
}

fn classify(
    settings: &AppSettings,
    id: &str,
    outcome: Result<Value, &'static str>,
    now: i64,
) -> ModelDetectionResult {
    let config = &settings.model_detection;
    let mut result = ModelDetectionResult {
        model: config.model.clone(),
        checked_at: now,
        status: outcome
            .as_ref()
            .err()
            .copied()
            .unwrap_or("uncertain")
            .into(),
        candidate: None,
        probability: None,
        warning: settings
            .model_detection_results
            .get(id)
            .filter(|r| r.model == config.model)
            .and_then(|r| r.warning.clone()),
    };
    if let Some((candidate, probability)) = outcome
        .as_ref()
        .ok()
        .and_then(|r| ranking(r, &config.model))
    {
        result.candidate = Some(candidate.into());
        result.probability = Some(probability);
        if probability * 100.0 >= f64::from(config.min_confidence) {
            if reference(candidate) == reference(&config.model) {
                result.status = "matched".into();
                result.warning = None;
            } else {
                result.status = "suspected".into();
                result.warning = Some(ModelWarning {
                    checked_at: now,
                    candidate: candidate.into(),
                    probability,
                });
            }
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn report(candidate: &str, probability: f64) -> Value {
        json!({
            "schema":"fpd-detection-v1", "cancelled":false, "scored_rounds":1,
            "request":{"model":"gpt-6.2-sol"},
            "outputs":[{"text":"1 225"},{"text":"12 236"},{"text":"123 205"}],
            "analysis":{"used_outputs":3, "probability_status":"reference_calibrated",
                "results":[{"model":candidate,"probability":probability},{"model":"gpt-6.2-sol"}]}
        })
    }

    #[test]
    fn only_confident_calibrated_mismatches_warn() {
        let settings = AppSettings::default();
        let check = |r| classify(&settings, "a", Ok(r), 1);
        assert!(check(report("gpt-6-luna", 0.9)).warning.is_some());
        assert!(check(report("gpt-6-luna", 0.899)).warning.is_none());
        assert!(check(report("gpt-6.2-sol", 0.99)).warning.is_none());
        for (pointer, value) in [
            ("/analysis/used_outputs", json!(2)),
            ("/analysis/probability_status", json!("unavailable")),
            ("/analysis/results/0/probability", Value::Null),
            ("/analysis/results/1/model", json!("unsupported")),
            ("/outputs/0/text", json!("1 example 211 333 224")),
            ("/cancelled", json!(true)),
            ("/request/model", json!("gpt-6-astra")),
        ] {
            let mut r = report("gpt-6-luna", 0.99);
            *r.pointer_mut(pointer).unwrap() = value;
            assert_eq!(check(r).status, "uncertain", "{pointer}");
        }
        assert_eq!(reference("gpt-6.1-sol"), reference("gpt-6-astra"));
    }

    #[test]
    fn inconclusive_checks_keep_warning_until_match() {
        let mut settings = AppSettings::default();
        let failed = classify(&settings, "a", Ok(report("gpt-6-luna", 0.99)), 10);
        settings.model_detection_results.insert("a".into(), failed);
        assert!(classify(&settings, "b", Err("failed"), 20)
            .warning
            .is_none());
        let timeout = classify(&settings, "a", Err("timeout"), 20);
        assert_eq!(timeout.warning.unwrap().checked_at, 10);
        let matched = classify(&settings, "a", Ok(report("gpt-6.2-sol", 0.95)), 30);
        assert!(matched.warning.is_none());
        assert_eq!(matched.status, "matched");
    }

    #[test]
    fn scheduler_respects_selection_and_keeps_cooldown_after_reload() {
        let mut settings: AppSettings = serde_json::from_value(json!({})).unwrap();
        settings.model_detection.account_ids.push("a".into());
        assert!(!due(&settings, "a", 100));
        settings.model_detection.enabled = true;
        assert!(due(&settings, "a", 100));
        assert!(!due(&settings, "b", 100));
        let attempt = classify(&settings, "a", Err("interrupted"), 100);
        settings.model_detection_results.insert("a".into(), attempt);
        let restored = serde_json::from_value(serde_json::to_value(settings).unwrap()).unwrap();
        assert!(!due(&restored, "a", 100 + 86399));
        assert!(due(&restored, "a", 100 + 86400));
    }

    #[test]
    fn pelican_keeps_last_success_separate_from_fingerprints() {
        let mut settings: AppSettings = serde_json::from_value(json!({})).unwrap();
        let dir = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        let path = preview_path(&dir, "../account");
        assert_eq!(path.parent().unwrap(), dir.join("pelicans"));
        let html = "<svg>pelican</svg>";
        save_drawing(&mut settings, &path, "a", "first", Ok(json!(html)), 10);
        assert_eq!(settings.pelican_results["a"].status, "drawn");
        save_drawing(&mut settings, &path, "a", "second", Err("timeout"), 20);
        let saved = &settings.pelican_results["a"];
        assert_eq!(saved.status, "timeout");
        assert_eq!(saved.model, "second");
        assert_eq!(saved.preview.as_ref().unwrap().model, "first");
        assert_eq!(fs::read_to_string(&path).unwrap(), html);
        assert!(settings.model_detection_results.is_empty());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn deletion_removes_schedule_and_result() {
        let mut store: AccountsStore = serde_json::from_value(json!({
            "accounts": [{"id":"a","label":"test","accountId":"account",
                "authJson":{}, "addedAt":0, "updatedAt":0}]
        }))
        .unwrap();
        store.settings.model_detection.account_ids.push("a".into());
        let result = classify(&store.settings, "a", Ok(report("gpt-6-luna", 0.97)), 10);
        store
            .settings
            .model_detection_results
            .insert("a".into(), result);
        store.settings.pelican_results.insert("a".into(), serde_json::from_value(json!({
            "model":"test", "checkedAt":10, "status":"drawn",
            "preview":{"model":"test", "checkedAt":10}
        })).unwrap());
        store.delete_account_by_id("a").unwrap();
        assert!(store.settings.pelican_results.is_empty());
        assert!(store.settings.model_detection.account_ids.is_empty());
        assert!(store.settings.model_detection_results.is_empty());
    }

    #[tokio::test]
    #[ignore = "requires npm run detector:install and Node 22, no upstream traffic"]
    async fn real_lmfpd_with_synthetic_responses() {
        let script =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("detector/node_modules/lmfpd/bin/fpd.js");
        let calls = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let count = calls.clone();
        let report = with_detector(&script, "gpt-6.2-sol", move |prompt| {
            assert!(!prompt.is_empty());
            let seed = count.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            async move {
                let text = (0..600).map(|i| (1 + i%3 * 90 + (i*47 + i*i + seed*19) % 82).to_string())
                    .collect::<Vec<_>>().join(" ");
                let delta = json!({"type":"response.output_text.delta","delta":text});
                let done = json!({"type":"response.completed","response":{"status":"completed"}});
                Ok(Body::from(format!("event: response.output_text.delta\ndata: {delta}\n\nevent: response.completed\ndata: {done}\n\n")))
            }
        }).await.unwrap();
        assert_eq!(calls.load(std::sync::atomic::Ordering::Relaxed), 3);
        assert!(ranking(&report, "gpt-6.2-sol").is_some());
    }
}
