//! Bounded, non-retrying single-account requests for warm-up and model checks.
use super::*;

pub(super) fn minimal_account_warmup_payload() -> Result<Value, String> {
    normalize_openai_responses_request(json!({
        "model": DEFAULT_API_PROXY_MODEL,
        "input": "hello",
        "stream": true,
        "store": false,
        "reasoning": {"effort": "none", "summary": "auto"},
        "text": {"verbosity": "low"},
        "service_tier": "default"
    }))
    .map(|(payload, _)| payload)
}

/// Sends the smallest supported real inference request for intentionally
/// activating an account's short usage window. The fixed prompt contains no
/// user data, disables storage and reasoning, and never retries by itself.
pub(crate) async fn send_minimal_account_warmup_request(auth_json: &Value) -> Result<(), String> {
    let payload = minimal_account_warmup_payload()?;
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(ACCOUNT_WARMUP_TIMEOUT_SECS))
        .build()
        .map_err(|error| format!("创建账号预热客户端失败: {error}"))?;
    let response = send_account_request(&client, auth_json, payload).await?;
    check_warmup_response(response).await
}

// Pin each challenge to the selected account. Pool fallback would misattribute a fingerprint.
pub(crate) async fn send_model_challenge(
    client: &reqwest::Client,
    auth_json: &Value,
    model: &str,
    prompt: &str,
) -> Result<reqwest::Response, String> {
    let (payload, _) = normalize_openai_responses_request(json!({
        "model": model, "input": prompt, "stream": true, "store": false,
        "reasoning": { "effort": "low" }
    }))?;
    send_account_request(client, auth_json, payload).await
}

const PELICAN_PROMPT: &str = "创建一个 HTML，内容是 SVG 绘制一个鹈鹕骑自行车的 2D 动画，不需要测试，不要联网。\
只输出完整的 HTML 源码，不要解释或 Markdown。将全部画面和样式放在一个带 viewBox 的内联 SVG 中，\
使用 SVG SMIL 或 CSS 实现循环动画，不使用 JavaScript 或外部资源。";

const PELICAN_IDLE_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(15 * 60);

pub(crate) async fn draw_pelican(auth: &Value, model: &str) -> Result<String, &'static str> {
    let client = reqwest::Client::new();
    let response = tokio::time::timeout(
        PELICAN_IDLE_TIMEOUT,
        send_model_challenge(&client, auth, model, PELICAN_PROMPT),
    )
    .await
    .map_err(|_| "timeout")?
    .map_err(|_| "failed")?;
    if response.status() == StatusCode::UNAUTHORIZED {
        return Err("auth");
    }
    if !response.status().is_success() {
        return Err("failed");
    }
    read_pelican_html(response).await
}

// Keep the drawing, not a copy of the full SSE transcript for every token.
async fn read_pelican_html(mut response: reqwest::Response) -> Result<String, &'static str> {
    let mut decoder = SseDecoder::default();
    let mut deltas = String::new();
    let mut items = Vec::new();
    let mut deadline = tokio::time::Instant::now() + PELICAN_IDLE_TIMEOUT;
    loop {
        // Await the existing stream. Heartbeats alone do not extend the idle deadline.
        let chunk = tokio::time::timeout_at(deadline, response.chunk())
            .await
            .map_err(|_| "timeout")?
            .map_err(|_| "failed")?;
        let events = match &chunk {
            Some(bytes) => decoder.push(bytes),
            None => decoder.finish(),
        };
        for event in events {
            let Ok(mut value) = serde_json::from_str::<Value>(&event.data) else {
                continue;
            };
            if value["type"].as_str().is_some_and(|kind| {
                kind.ends_with(".delta")
                    || matches!(kind, "response.output_item.added" | "response.output_item.done")
            }) {
                deadline = tokio::time::Instant::now() + PELICAN_IDLE_TIMEOUT;
            }
            collect_output_text_delta(&value, &mut deltas);
            collect_completed_output_item(&value, &mut items);
            let Some(result) = account_terminal_result(&value) else {
                continue;
            };
            result.map_err(|_| "failed")?;
            let completed = ensure_completed_response_output_items(value["response"].take(), &items);
            let completed = ensure_completed_response_output(completed, &deltas);
            let output = completed["output"].as_array().ok_or("invalid")?;
            let html: String = output
                .iter()
                .filter(|item| item["type"] == "message")
                .filter_map(|item| item["content"].as_array())
                .flatten()
                .filter(|part| part["type"] == "output_text")
                .filter_map(|part| part["text"].as_str())
                .collect();
            return pelican_document(&html);
        }
        if chunk.is_none() {
            return Err("failed");
        }
    }
}

fn pelican_document(html: &str) -> Result<String, &'static str> {
    let lower = html.to_ascii_lowercase();
    let start = lower.find("<!doctype html").or_else(|| lower.find("<html")).unwrap_or(0);
    let end = lower.rfind("</html>").map_or(html.len(), |i| i + "</html>".len());
    let source = lower.get(start..end).ok_or("invalid")?;
    if !source.contains("<svg") || !source.contains("</svg>") {
        return Err("invalid");
    }
    Ok(html[start..end].to_owned())
}

async fn send_account_request(
    client: &reqwest::Client,
    auth_json: &Value,
    payload: Value,
) -> Result<reqwest::Response, String> {
    let auth = extract_auth(auth_json)?;
    let url = format!(
        "{}/responses",
        resolve_codex_upstream_base_url().trim_end_matches('/')
    );
    let identity = client_identity::snapshot();
    let mut request = client
        .post(&url)
        .header("Authorization", format!("Bearer {}", auth.access_token))
        .header("ChatGPT-Account-Id", auth.account_id)
        .header("Accept", "text/event-stream")
        .header("Content-Type", "application/json")
        .header("User-Agent", identity.user_agent.as_str())
        .header("Originator", "codex_cli_rs")
        .header("Version", identity.version.as_str())
        .header("session-id", uuid::Uuid::new_v4().to_string());
    if payload_uses_responses_lite(&payload) {
        request = request.header(RESPONSES_LITE_HEADER, "true");
    }
    request
        .json(&payload_for_upstream(&payload))
        .send()
        .await
        .map_err(|error| format!("发送账号请求失败: {error}"))
}

async fn check_warmup_response(response: reqwest::Response) -> Result<(), String> {
    let status = response.status();
    let response_body = read_account_warmup_response_limited(response).await?;
    let response_text = String::from_utf8_lossy(&response_body);

    if !status.is_success() {
        return Err(format!(
            "账号预热请求被上游拒绝 HTTP {}: {}",
            status.as_u16(),
            truncate_for_error(response_text.trim(), 240)
        ));
    }
    let mut decoder = SseDecoder::default();
    for event in decoder
        .push(&response_body)
        .into_iter()
        .chain(decoder.finish())
    {
        if let Some(result) = warmup_terminal_result(&event) {
            return result;
        }
    }
    Err("账号预热响应未包含完整的成功完成事件".to_string())
}

async fn read_account_warmup_response_limited(
    response: reqwest::Response,
) -> Result<Vec<u8>, String> {
    let mut body = Vec::new();
    let mut decoder = SseDecoder::default();
    let mut stream = response.bytes_stream();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|error| format!("读取账号预热响应失败: {error}"))?;
        if body.len().saturating_add(chunk.len()) > MAX_ACCOUNT_WARMUP_RESPONSE_BYTES {
            return Err("账号预热响应超过 1 MiB 安全上限".to_string());
        }
        body.extend_from_slice(&chunk);
        if decoder
            .push(&chunk)
            .iter()
            .any(|event| warmup_terminal_result(event).is_some())
        {
            break;
        }
    }
    Ok(body)
}

fn warmup_terminal_result(event: &SseEvent) -> Option<Result<(), String>> {
    let value: Value = serde_json::from_str(&event.data).ok()?;
    account_terminal_result(&value)
}

fn account_terminal_result(value: &Value) -> Option<Result<(), String>> {
    let kind = value.get("type").and_then(Value::as_str)?;
    if !matches!(
        kind,
        "response.completed"
            | "response.done"
            | "response.failed"
            | "response.incomplete"
            | "error"
            | "response.cancelled"
            | "response.canceled"
    ) {
        return None;
    }
    let response = value.get("response");
    let status = response
        .and_then(|r| r.get("status"))
        .and_then(Value::as_str);
    if matches!(kind, "response.completed" | "response.done")
        && response.is_some()
        && status == Some("completed")
    {
        Some(Ok(()))
    } else {
        Some(Err(format!(
            "账号预热推理未成功完成: {}",
            truncate_for_error(&value.to_string(), 500)
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    async fn drawing(events: &[Value]) -> Result<String, &'static str> {
        let body: String = events.iter().map(|v| format!("data: {v}\n\n")).collect();
        read_pelican_html(tauri::http::Response::new(body).into()).await
    }

    #[tokio::test]
    async fn pelican_collects_text_once_and_requires_a_successful_response() {
        let start = json!({"type":"response.output_text.delta","delta":"```html\n<html><svg>"});
        let end = json!({"type":"response.output_text.delta","delta":"鹈鹕</svg></html>\n```"});
        let complete = json!({"type":"response.completed","response":{"status":"completed"}});
        let failed = json!({"type":"response.failed","response":{"status":"failed"}});
        let expected = "<html><svg>鹈鹕</svg></html>";
        assert_eq!(drawing(&[start.clone(), end.clone(), complete.clone()]).await.unwrap(), expected);
        assert_eq!(drawing(&[start.clone(), end.clone()]).await, Err("failed"));
        assert_eq!(drawing(&[start.clone(), end.clone(), failed]).await, Err("failed"));
        assert_eq!(drawing(&[start.clone(), complete.clone()]).await, Err("invalid"));

        let item = json!({"type":"message","content":[{"type":"output_text","text":expected}]});
        let done = json!({"type":"response.output_item.done","item":item});
        assert_eq!(drawing(&[done.clone(), complete]).await.unwrap(), expected);
        let full = json!({"type":"response.done","response":{"status":"completed","output":[item]}});
        assert_eq!(drawing(&[start, end, done, full]).await.unwrap(), expected);
    }

    #[test]
    fn warmup_requires_complete_structured_terminal_event() {
        let mut decoder = SseDecoder::default();
        assert!(decoder
            .push(b"event: response.completed\ndata: ")
            .is_empty());
        let events = decoder
            .push(b"{\"type\":\"response.completed\",\"response\":{\"status\":\"completed\"}}\n\n");
        assert!(warmup_terminal_result(&events[0]).unwrap().is_ok());
        let delta = SseEvent {
            event: None,
            data: json!({"type":"response.output_text.delta", "delta":"response.completed"})
                .to_string(),
        };
        assert!(warmup_terminal_result(&delta).is_none());
    }
    #[test]
    fn warmup_accepts_done_but_rejects_failed_status() {
        for (kind, status, success) in [
            ("response.done", "completed", true),
            ("response.done", "failed", false),
            ("response.failed", "failed", false),
            ("response.incomplete", "incomplete", false),
        ] {
            let event = SseEvent {
                event: None,
                data: json!({"type":kind, "response":{"status":status}}).to_string(),
            };
            assert_eq!(warmup_terminal_result(&event).unwrap().is_ok(), success);
        }
    }
}
