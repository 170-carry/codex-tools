use axum::http::HeaderMap;

// Match the Codex client version supporting the bundled catalog.
// Keep the HTTP and WebSocket version/user-agent headers aligned.
pub(super) const CODEX_CLIENT_VERSION: &str = "0.177.4";
pub(super) const CODEX_USER_AGENT: &str = "codex_cli_rs/0.177.4";

pub(super) const MODELS: &[&str] = &[
    "gpt-6.3-astra",
    "gpt-6.2-sol",
    "gpt-6.2-astra",
    "gpt-6-astra",
    "gpt-6.1-sol",
    "gpt-6.1-terra",
    "gpt-6-sol",
    "gpt-6-luna",
    "gpt-5.6-sol",
    "gpt-5.6-terra",
    "gpt-5.6-luna",
    "gpt-5.5",
    "gpt-5.4",
    "gpt-image-2",
    "gpt-image-2.5-sunburst",
    "gpt-image-2.5-flare",
];
const MODEL_MAPPINGS: &[(&str, &str)] = &[
    ("gpt6.3-astra", "gpt-6.3-astra"),
    ("gpt-6-3-astra", "gpt-6.3-astra"),
    ("gpt6.2-sol", "gpt-6.2-sol"),
    ("gpt-6-2-sol", "gpt-6.2-sol"),
    ("gpt6.2-astra", "gpt-6.2-astra"),
    ("gpt-6-2-astra", "gpt-6.2-astra"),
    ("gpt-6.1-terra", "gpt-6.1-terra"),
    ("gpt6.1-terra", "gpt-6.1-terra"),
    ("gpt-6-1-terra", "gpt-6.1-terra"),
    ("gpt-6.1-sol", "gpt-6.1-sol"),
    ("gpt6.1-sol", "gpt-6.1-sol"),
    ("gpt-6-1-sol", "gpt-6.1-sol"),
    ("gpt-6.1", "gpt-6.1-sol"),
    ("gpt6.1", "gpt-6.1-sol"),
    ("gpt-6-1", "gpt-6.1-sol"),
    ("gpt-6-astra", "gpt-6-astra"),
    ("gpt6-astra", "gpt-6-astra"),
    ("gpt-6-sol", "gpt-6-sol"),
    ("gpt6-sol", "gpt-6-sol"),
    ("gpt-6-luna", "gpt-6-luna"),
    ("gpt6-luna", "gpt-6-luna"),
    ("gpt6", "gpt-6-astra"),
    ("gpt-6", "gpt-6-astra"),
    ("gpt-5.6-sol", "gpt-5.6-sol"),
    ("gpt-5.6-terra", "gpt-5.6-terra"),
    ("gpt-5.6-luna", "gpt-5.6-luna"),
    ("gpt5.6-sol", "gpt-5.6-sol"),
    ("gpt-5-6-sol", "gpt-5.6-sol"),
    ("gpt5.6-terra", "gpt-5.6-terra"),
    ("gpt-5-6-terra", "gpt-5.6-terra"),
    ("gpt5.6-luna", "gpt-5.6-luna"),
    ("gpt-5-6-luna", "gpt-5.6-luna"),
    ("gpt5.6", "gpt-5.6-sol"),
    ("gpt-5-6", "gpt-5.6-sol"),
    ("gpt-5.6", "gpt-5.6-sol"),
    ("gpt5.5", "gpt-5.5"),
    ("gpt-5-5", "gpt-5.5"),
    ("gpt5.4", "gpt-5.4"),
    ("gpt-5-4", "gpt-5.4"),
];

pub(super) fn map_client_model_to_upstream(model: &str) -> Result<String, String> {
    Ok(normalize_model_for_client(model))
}

pub(super) fn normalize_model_for_client(model: &str) -> String {
    if super::discovery::snapshot()
        .metadata(snapshot_family(model))
        .is_some()
    {
        return model.to_owned();
    }
    remap_model_name(model, MODEL_MAPPINGS).unwrap_or_else(|| model.to_string())
}

pub(super) fn normalize_model_for_permissions(model: &str) -> String {
    let normalized = normalize_model_for_client(model);
    // Controls select catalog families. Resolve aliases and dated variants to
    // that family only for permission checks; preserve the wire model elsewhere.
    snapshot_family(&normalized).to_owned()
}

pub(super) fn is_supported_image_model(model: &str) -> bool {
    let family = normalize_model_for_permissions(model);
    matches!(
        family.as_str(),
        "gpt-image-2" | "gpt-image-2.5-sunburst" | "gpt-image-2.5-flare"
    )
}

fn snapshot_family(model: &str) -> &str {
    model
        .get(model.len().saturating_sub(11)..)
        .filter(|suffix| is_dated_snapshot_suffix(suffix))
        .map_or(model, |suffix| &model[..model.len() - suffix.len()])
}

fn is_dated_snapshot_suffix(suffix: &str) -> bool {
    let bytes = suffix.as_bytes();
    bytes.len() == 11
        && bytes[0] == b'-'
        && bytes[5] == b'-'
        && bytes[8] == b'-'
        && bytes
            .iter()
            .enumerate()
            .all(|(index, byte)| matches!(index, 0 | 5 | 8) || byte.is_ascii_digit())
}

fn remap_model_name(model: &str, mappings: &[(&str, &str)]) -> Option<String> {
    for (from, to) in mappings {
        if model == *from {
            return Some((*to).to_string());
        }
        if let Some(rest) = model.strip_prefix(from) {
            if rest.starts_with('-') {
                return Some(format!("{to}{rest}"));
            }
        }
    }

    None
}

pub(super) fn is_responses_lite_model(model: &str) -> bool {
    if let Some(metadata) = super::discovery::snapshot().metadata(snapshot_family(model)) {
        return metadata["use_responses_lite"].as_bool().unwrap_or(false);
    }
    [
        "gpt-6-astra",
        "gpt-6.1-sol",
        "gpt-6.1-terra",
        "gpt-6-sol",
        "gpt-6-luna",
        "gpt-5.6-sol",
        "gpt-5.6-terra",
        "gpt-5.6-luna",
    ]
    .iter()
    .any(|prefix| model == *prefix || model.starts_with(&format!("{prefix}-")))
}

pub(super) fn upstream_codex_client_identity(
    headers: &HeaderMap,
    uses_responses_lite: bool,
) -> (&str, &str) {
    if uses_responses_lite {
        return (CODEX_CLIENT_VERSION, CODEX_USER_AGENT);
    }

    let version = headers
        .get("version")
        .and_then(|value| value.to_str().ok())
        .filter(|value| !value.trim().is_empty())
        .unwrap_or(CODEX_CLIENT_VERSION);
    let user_agent = headers
        .get("user-agent")
        .and_then(|value| value.to_str().ok())
        .filter(|value| !value.trim().is_empty())
        .unwrap_or(CODEX_USER_AGENT);
    (version, user_agent)
}

pub(super) fn is_astra_model(model: &str) -> bool {
    model == "gpt-6-astra" || model.starts_with("gpt-6-astra-")
}

pub(super) fn is_gpt6_sol_or_luna_model(model: &str) -> bool {
    ["gpt-6-sol", "gpt-6-luna"]
        .iter()
        .any(|prefix| model == *prefix || model.starts_with(&format!("{prefix}-")))
}

pub(super) fn validate_reasoning(model: &str, effort: Option<&str>) -> Result<(), String> {
    let normalized = effort.map(|value| value.trim().to_ascii_lowercase());
    let effort = normalized.as_deref();
    if (model == "gpt-6.1-terra" || model.starts_with("gpt-6.1-terra-"))
        && matches!(effort, Some("none" | "minimal"))
    {
        return Err("GPT-6.1 Terra 的 Codex 模型目录支持 low、medium、high、xhigh、max 推理强度；ultra 映射为 max".to_string());
    }
    if (model == "gpt-6.1-sol" || model.starts_with("gpt-6.1-sol-"))
        && matches!(effort, Some("none" | "minimal"))
    {
        return Err(
            "GPT-6.1 Sol 支持 low、medium、high、xhigh、max 推理强度；ultra 映射为 max".to_string(),
        );
    }
    if is_astra_model(model) && matches!(effort, Some("none" | "minimal")) {
        return Err(
            "GPT-6 Astra 支持 low、medium、high、xhigh、max 推理强度；ultra 映射为 max".to_string(),
        );
    }
    if is_gpt6_sol_or_luna_model(model) && matches!(effort, Some("none" | "minimal")) {
        return Err(
            "GPT-6 Sol/Luna 的 Codex 模型目录支持 low、medium、high、xhigh、max 推理强度；ultra 映射为 max".to_string(),
        );
    }
    if let (Some(effort), Some(metadata)) = (
        effort,
        super::discovery::snapshot().metadata(snapshot_family(model)),
    ) {
        let family = snapshot_family(model);
        let newly_supported = family == "gpt-6.3-astra"
            || family.starts_with("gpt-6.2-")
            || !MODELS.contains(&family);
        if newly_supported
            && metadata["supported_reasoning_levels"]
                .as_array()
                .is_some_and(|levels| !levels.iter().any(|level| level["effort"] == effort))
        {
            return Err(format!("{model} 不支持推理强度 {effort}"));
        }
    }
    if is_responses_lite_model(model) && effort == Some("minimal") {
        return Err(
            "此模型不支持 minimal 推理强度；请使用 none、low、medium、high、xhigh 或 max"
                .to_string(),
        );
    }
    Ok(())
}
