use serde_json::{json, Value};

pub(super) const MODELS: [(&str, &str); 2] = [
    ("gemini-4-hydrogen", "Gemini 4 Hydrogen"),
    ("gemini-4-neon", "Gemini 4 Neon"),
];
const INSTRUCTIONS: &str = "You are Codex, a coding assistant in a shared workspace. Follow the user's request and applicable workspace instructions. Use the available tools to inspect, edit, and verify your work.";

pub(in crate::proxy_service) fn names() -> impl Iterator<Item = &'static str> {
    MODELS.into_iter().map(|(slug, _)| slug)
}

pub(in crate::proxy_service) fn routes(model: &str) -> bool {
    names().any(|slug| slug == model)
}

pub(in crate::proxy_service) fn entries() -> impl Iterator<Item = Value> {
    MODELS.into_iter().enumerate().map(|(index, (slug, name))| {
        json!({
            "slug": slug,
            "display_name": name,
            "description": "Antigravity CLI",
            "visibility": "list",
            "supported_in_api": true,
            "priority": 100 + index,
            "shell_type": "shell_command",
            "apply_patch_tool_type": "freeform",
            "base_instructions": INSTRUCTIONS,
            "model_messages": {"instructions_template":INSTRUCTIONS},
            "support_verbosity": false,
            "default_reasoning_level": "medium",
            "supports_reasoning_summary_parameter": false,
            "supported_reasoning_levels": [
                {"effort":"low","description":"Low"},
                {"effort":"medium","description":"Medium"},
                {"effort":"high","description":"High"},
                {"effort":"xhigh","description":"Extra high"}
            ],
            "input_modalities": ["text"],
            "context_window": 512000,
            "truncation_policy": {"mode":"tokens","limit":10000},
            "experimental_supported_tools": [],
            "use_responses_lite": false
        })
    })
}
