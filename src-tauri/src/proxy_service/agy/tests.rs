use serde_json::json;

use super::*;
use crate::proxy_service::{codex_catalog, AppSettings};

#[test]
fn catalog_only_lists_antigravity_in_the_local_binding() {
    let key = ApiProxyKey {
        allowed_models: vec!["gemini-4-neon".into(), "gemini-4-hydrogen".into()],
        allowed_reasoning_efforts: vec!["high".into()],
        ..ApiProxyKey::default()
    };
    let settings = AppSettings {
        api_proxy_disabled_models: vec!["gemini-4-hydrogen".into()],
        ..AppSettings::default()
    };
    let local = codex_catalog::catalog_for_key(&settings, &key, true);
    assert_eq!(local["models"].as_array().unwrap().len(), 1);
    assert_eq!(local["models"][0]["slug"], "gemini-4-neon");
    assert_eq!(local["models"][0]["default_reasoning_level"], "high");
    assert_eq!(
        local["models"][0]["supported_reasoning_levels"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    let public = codex_catalog::catalog_for_key(&settings, &key, false);
    assert_eq!(public["models"][0]["visibility"], "hide");
}

#[test]
fn prompt_preserves_coding_history_and_workspace() {
    let path = std::env::current_dir().unwrap();
    let payload = json!({"input":[
        {"role":"developer","content":[{"type":"input_text","text":"Use the project conventions."}]},
        {"role":"user","content":[{"type":"input_text","text":format!("<environment_context><cwd>{}</cwd></environment_context>",path.display())}]},
        {"role":"user","content":"Read the file."},
        {"type":"function_call_output","output":"File contents"}
    ]});
    assert_eq!(request::cwd(&Value::Null, &payload), Some(path));
    let prompt = request::prompt(&payload, false).unwrap();
    assert!(prompt.contains("Use the project conventions."));
    assert!(prompt.contains("Read the file."));
    assert!(prompt.contains("File contents"));
}

#[cfg(unix)]
#[tokio::test]
async fn local_proxy_runs_agy_and_public_listener_cannot_use_it() {
    use crate::proxy_service::{
        new_proxy_storage_context, start_api_proxy_with_agy, stop_api_proxy_with_runtime,
    };
    use std::os::unix::fs::PermissionsExt;
    use tokio::sync::Mutex;

    let data_dir = std::env::temp_dir().join(format!("agy-test-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&data_dir).unwrap();
    let binary = data_dir.join("agy");
    std::fs::write(&binary, r#"#!/bin/sh
set -eu
while [ "$#" -gt 0 ]; do
    case "$1" in
        --model) model="$2"; shift ;;
        --dangerously-skip-permissions) exit 3 ;;
    esac
    shift
done
read -r prompt
case "$prompt" in *"Bridge test"*) ;; *) exit 4 ;; esac
printf '{"event":"init","init":{"model":"%s"}}\n' "$model"
printf '%s\n' '{"event":"step_update","step_update":{"step_type":"agent_response","text_delta":"Bridge "}}'
printf '%s\n' '{"event":"result","result":{"status":"SUCCESS","response":"Bridge OK","usage":{"input_tokens":40,"output_tokens":8}}}'
"#).unwrap();
    std::fs::set_permissions(&binary, std::fs::Permissions::from_mode(0o700)).unwrap();
    let storage = new_proxy_storage_context(
        data_dir.clone(),
        Arc::new(Mutex::new(())),
        Arc::new(Mutex::new(())),
        false,
    );
    let runtime = Mutex::new(None);
    let status = start_api_proxy_with_agy(
        &storage,
        &runtime,
        Some(0),
        "127.0.0.1",
        Some(binary.clone()),
    )
    .await
    .unwrap();
    let base = status.base_url.unwrap();
    let local = status.agy_base_url.unwrap();
    let key = status.api_key.unwrap();
    {
        let handle = runtime.lock().await;
        let mut keys = handle.as_ref().unwrap().api_keys.write().unwrap();
        keys[0].allowed_service_tiers = vec!["auto".into()];
    }
    assert_ne!(local, base);
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    for (url, expected) in [(&base, false), (&local, true)] {
        let response: Value = client
            .get(format!("{url}/models"))
            .bearer_auth(&key)
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(
            response["data"]
                .as_array()
                .unwrap()
                .iter()
                .any(|item| item["id"] == "gemini-4-neon"),
            expected
        );
    }
    let request = |url| {
        client
            .post(format!("{url}/responses"))
            .bearer_auth(&key)
            .json(&json!({"model":"gemini-4-neon","input":"Bridge test","stream":true,"service_tier":"ultrafast"}))
    };
    assert_eq!(
        request(&base).send().await.unwrap().status(),
        StatusCode::FORBIDDEN
    );
    let body = request(&local).send().await.unwrap().text().await.unwrap();
    assert!(body.contains("response.output_text.delta"));
    let completed =
        crate::proxy_service::extract_completed_response_from_sse(body.as_bytes()).unwrap();
    assert_eq!(completed["output"][0]["content"][0]["text"], "Bridge OK");
    assert_eq!(completed["usage"]["total_tokens"], 48);
    stop_api_proxy_with_runtime(&storage, &runtime)
        .await
        .unwrap();
    let restarted =
        start_api_proxy_with_agy(&storage, &runtime, Some(0), "127.0.0.1", Some(binary))
            .await
            .unwrap();
    assert_eq!(restarted.agy_base_url.as_deref(), Some(local.as_str()));
    stop_api_proxy_with_runtime(&storage, &runtime)
        .await
        .unwrap();
    drop(storage);
    std::fs::remove_dir_all(data_dir).unwrap();
}
