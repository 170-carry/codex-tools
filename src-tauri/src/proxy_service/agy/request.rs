use std::{
    fmt::Write,
    path::{Path, PathBuf},
};

use axum::http::HeaderMap;
use serde_json::Value;

pub(super) const COMPACTION_PREFIX: &str = "agy-compaction:";
const LEGACY_COMPACTION_PREFIX: &str = "gemini-compaction:";
const COMPACTION_PROMPT: &str = "Summarize this coding conversation for a later turn. Preserve the user's requirements, completed work, decisions, relevant file paths and outstanding work. Return just the summary.";

pub(super) fn summary(item: &Value) -> Option<&str> {
    let data = item["encrypted_content"].as_str()?;
    data.strip_prefix(COMPACTION_PREFIX)
        .or_else(|| data.strip_prefix(LEGACY_COMPACTION_PREFIX))
}

pub(super) fn effort(payload: &Value) -> &str {
    match payload["reasoning"]["effort"].as_str() {
        Some("none" | "minimal" | "low") => "low",
        Some("high") => "high",
        Some("xhigh" | "max") => "xhigh",
        _ => "medium",
    }
}

pub(super) fn metadata(headers: &HeaderMap, payload: &Value) -> Value {
    payload["client_metadata"]["x-codex-turn-metadata"]
        .as_str()
        .or_else(|| headers.get("x-codex-turn-metadata")?.to_str().ok())
        .and_then(|value| serde_json::from_str(value).ok())
        .unwrap_or(Value::Null)
}

pub(super) fn cwd(metadata: &Value, payload: &Value) -> Option<PathBuf> {
    let input = payload["input"].as_array();
    let environment_cwd = input
        .into_iter()
        .flatten()
        .filter(|item| matches!(item["role"].as_str(), Some("developer" | "user")))
        .flat_map(|item| text_parts(&item["content"]))
        .filter_map(|text| {
            let (_, context) = text.split_once("<environment_context>")?;
            let (context, _) = context.split_once("</environment_context>")?;
            let (_, path) = context.split_once("<cwd>")?;
            let (path, _) = path.split_once("</cwd>")?;
            Some(path.trim())
        })
        .last();
    let workspace = metadata["workspaces"].as_object().and_then(|paths| {
        (paths.len() == 1)
            .then(|| paths.keys().next())
            .flatten()
            .map(String::as_str)
    });

    environment_cwd
        .or(workspace)
        .map(Path::new)
        .filter(|path| path.is_absolute() && path.is_dir())
        .map(Path::to_path_buf)
}

pub(super) fn prompt(payload: &Value, compact: bool) -> Result<String, String> {
    let mut output = String::new();
    if let Some(instructions) = payload["instructions"]
        .as_str()
        .filter(|text| !text.is_empty())
    {
        writeln!(output, "{instructions}\n").unwrap();
    }
    if let Some(text) = payload["input"].as_str() {
        writeln!(output, "User:\n{text}\n").unwrap();
    }
    if let Some(items) = payload["input"].as_array() {
        for item in items {
            match item["type"].as_str() {
                Some("reasoning" | "additional_tools" | "configuration_update") => {}
                Some("compaction") => {
                    if let Some(text) = summary(item) {
                        writeln!(output, "Conversation summary:\n{text}\n").unwrap();
                    }
                }
                Some("function_call" | "custom_tool_call") => {
                    let name = item["name"].as_str().unwrap_or("tool");
                    let input = item["arguments"]
                        .as_str()
                        .or_else(|| item["input"].as_str())
                        .unwrap_or("");
                    writeln!(output, "Previous tool call {name}: {input}\n").unwrap();
                }
                Some("function_call_output" | "custom_tool_call_output") => {
                    for text in text_parts(&item["output"]) {
                        writeln!(output, "Previous tool result:\n{text}\n").unwrap();
                    }
                }
                _ => {
                    let role = item["role"].as_str().unwrap_or("Context");
                    for text in text_parts(&item["content"]) {
                        writeln!(output, "{role}:\n{text}\n").unwrap();
                    }
                }
            }
        }
    }
    if output.trim().is_empty() {
        return Err("Antigravity requires the full conversation input.".into());
    }
    output.push_str(if compact {
        COMPACTION_PROMPT
    } else {
        "Use the tools provided by Antigravity when the task calls for them. Return the result to the user in this turn."
    });
    Ok(output)
}

fn text_parts(content: &Value) -> impl Iterator<Item = &str> {
    content.as_str().into_iter().chain(
        content
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|part| part["text"].as_str()),
    )
}
