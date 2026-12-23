mod catalog;
mod listener;
mod request;
mod response;
mod runner;

pub(super) use catalog::{entries, names, routes};
pub(super) use listener::bind;
pub(super) use runner::executable;
#[cfg(feature = "desktop")]
pub(crate) use runner::warmup;
#[cfg(test)]
mod tests;

use std::{path::PathBuf, sync::Arc};

use super::{
    ensure_api_proxy_key_allows_model_and_effort, ensure_api_proxy_payload_models_enabled,
    invalid_request_response, json_error_response, load_api_proxy_settings,
    log_proxy_request_route, ApiProxyKey, CodexUpstreamResponse, ProxyContext,
};
use axum::{
    body::Body,
    http::{HeaderMap, Response, StatusCode},
};
use serde_json::{json, Value};

#[derive(Clone)]
pub(super) struct LocalRoute(pub(super) Arc<PathBuf>);

#[cfg(feature = "desktop")]
pub(super) fn saved_base_url(data_dir: &std::path::Path) -> Option<String> {
    listener::saved_port(data_dir).map(super::proxy_base_url)
}

pub(super) fn convert_history_for_openai(payload: &mut Value) {
    if let Some(input) = payload.get_mut("input").and_then(Value::as_array_mut) {
        input.retain_mut(|item| {
            if item["type"] == "reasoning" && item["encrypted_content"].as_str()
                .is_some_and(|text| text.starts_with("gemini-signature:"))
            {
                return false;
            }
            if item["type"] == "compaction" {
                if let Some(summary) = request::summary(item) {
                    *item = json!({
                        "type":"message","role":"user",
                        "content":[{"type":"input_text","text":format!("Conversation summary:\n{summary}")}]
                    });
                }
            }
            true
        });
    }
}

pub(super) async fn send(
    context: &ProxyContext,
    key: &ApiProxyKey,
    route: &str,
    local: Option<&LocalRoute>,
    headers: &HeaderMap,
    payload: &Value,
    force_compaction: bool,
) -> Result<CodexUpstreamResponse, Response<Body>> {
    let local = local.ok_or_else(|| {
        json_error_response(
            StatusCode::FORBIDDEN,
            "Antigravity models are available through the local Codex binding.",
        )
    })?;
    let settings = load_api_proxy_settings(&context.storage)
        .await
        .map_err(|error| json_error_response(StatusCode::BAD_GATEWAY, &error))?;
    ensure_api_proxy_payload_models_enabled(payload, &settings)
        .map_err(|error| invalid_request_response(&error))?;
    ensure_api_proxy_key_allows_model_and_effort(key, payload)
        .map_err(|error| json_error_response(StatusCode::FORBIDDEN, &error))?;

    let metadata = request::metadata(headers, payload);
    let compact = force_compaction
        || metadata["request_kind"] == "compaction"
        || payload["client_metadata"]["request_kind"] == "compaction";
    let prompt =
        request::prompt(payload, compact).map_err(|error| invalid_request_response(&error))?;
    let cwd = match request::cwd(&metadata, payload) {
        Some(path) => path,
        None => {
            let path = context.storage.data_dir.join("agy-workspace");
            std::fs::create_dir_all(&path).map_err(|error| {
                json_error_response(
                    StatusCode::BAD_GATEWAY,
                    &format!("Could not create Antigravity workspace: {error}"),
                )
            })?;
            path
        }
    };
    let model = payload["model"].as_str().unwrap();
    let requested = format!("{model}-{}", request::effort(payload));
    log_proxy_request_route(route);
    let turn = runner::Turn::start(&local.0, &cwd, Some(&requested), &prompt, compact)
        .await
        .map_err(|error| json_error_response(StatusCode::BAD_GATEWAY, &error))?;
    let translated = response::translate(turn, model.to_owned(), requested, compact);
    let storage = context.storage.clone();
    let metadata = super::api_proxy_usage_metadata(key, route, payload);
    let stream = async_stream::stream! {
        use futures_util::StreamExt;
        let mut translated = translated;
        while let Some(chunk) = translated.next().await {
            if chunk.as_ref().is_ok_and(|bytes| bytes.starts_with(b"event: response.completed\n")) {
                super::record_api_proxy_call(&storage, &metadata).await;
            }
            yield chunk;
        }
    };
    Ok(CodexUpstreamResponse::EventStream {
        headers: HeaderMap::new(),
        stream: Box::pin(stream),
    })
}

pub(super) async fn compact(
    context: &ProxyContext,
    key: &ApiProxyKey,
    route: &str,
    local: Option<&LocalRoute>,
    headers: &HeaderMap,
    payload: &Value,
    client_wants_stream: bool,
) -> Response<Body> {
    let upstream = match send(context, key, route, local, headers, payload, true).await {
        Ok(upstream) => upstream,
        Err(response) => return response,
    };
    let response = async {
        let (_, bytes) = upstream.into_bytes().await?;
        super::extract_completed_response_from_sse(&bytes)
    }
    .await;
    match response {
        Ok(mut response) => {
            response["object"] = json!("response.compaction");
            super::build_compact_client_response(
                context,
                None,
                key,
                route,
                payload,
                response,
                HeaderMap::new(),
                client_wants_stream,
            )
            .await
        }
        Err(error) => json_error_response(StatusCode::BAD_GATEWAY, &error),
    }
}
