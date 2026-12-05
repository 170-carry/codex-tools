use serde_json::{Map, Value};

const PROVIDER_PREFIX: &str = "codex_tools_relay_";
const ORIGINAL_PROVIDER: &str = "codex_tools_original_model_provider";

pub(crate) fn provider_id(account_id: &str) -> String {
    format!("{PROVIDER_PREFIX}{account_id}")
}

pub(crate) fn session_account_id(payload: &Value) -> Option<String> {
    if let Some(account_id) = payload
        .get("creator_account_id")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        return Some(account_id.to_string());
    }

    let provider = payload
        .get(ORIGINAL_PROVIDER)
        .or_else(|| payload.get("model_provider"))?
        .as_str()?;
    let account_id = provider.strip_prefix(PROVIDER_PREFIX)?;
    Some(super::relay_account_id(account_id))
}

pub(crate) fn preserve_original_provider(payload: &mut Map<String, Value>, provider: &str) {
    payload
        .entry(ORIGINAL_PROVIDER)
        .or_insert_with(|| Value::String(provider.to_string()));
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn resolves_api_accounts_without_native_creator_metadata() {
        assert_eq!(
            session_account_id(&json!({"model_provider": provider_id("api-a")})),
            Some("relay:api-a".into())
        );
        assert_eq!(
            session_account_id(&json!({"model_provider": "codex_tools_relay"})),
            None
        );
    }

    #[test]
    fn same_endpoint_accounts_get_distinct_stable_provider_routes() {
        let first = super::super::build_relay_profile_config(
            None,
            "api-a",
            "https://relay.invalid/v1",
            "test-model",
        );
        let second = super::super::build_relay_profile_config(
            Some(&first),
            "api-b",
            "https://relay.invalid/v1",
            "test-model",
        );
        let document = second.parse::<toml_edit::DocumentMut>().unwrap();
        assert_eq!(
            document["model_provider"].as_str(),
            Some(provider_id("api-b").as_str())
        );
        for account in ["api-a", "api-b"] {
            assert_eq!(
                document["model_providers"][&provider_id(account)]["base_url"].as_str(),
                Some("https://relay.invalid/v1")
            );
        }
        let rebuilt = super::super::build_relay_profile_config(
            Some(&second),
            "api-a",
            "https://relay.invalid/v1",
            "test-model",
        );
        assert_eq!(
            rebuilt.parse::<toml_edit::DocumentMut>().unwrap()["model_provider"].as_str(),
            Some(provider_id("api-a").as_str())
        );
    }

    #[test]
    fn preserves_the_original_identity_across_provider_switches() {
        let mut payload = json!({"model_provider": provider_id("api-a")});
        preserve_original_provider(payload.as_object_mut().unwrap(), &provider_id("api-a"));
        payload["model_provider"] = json!(provider_id("api-b"));
        preserve_original_provider(payload.as_object_mut().unwrap(), &provider_id("api-b"));
        assert_eq!(session_account_id(&payload), Some("relay:api-a".into()));
    }

    #[test]
    fn provider_sync_does_not_claim_unknown_or_native_sessions_for_an_api_account() {
        let mut payload = json!({"model_provider": "openai"});
        preserve_original_provider(payload.as_object_mut().unwrap(), "openai");
        payload["model_provider"] = json!(provider_id("api-a"));
        assert_eq!(session_account_id(&payload), None);
        payload["creator_account_id"] = json!("native-account");
        assert_eq!(session_account_id(&payload), Some("native-account".into()));
    }
}
