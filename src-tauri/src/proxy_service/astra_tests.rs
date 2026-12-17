use super::*;

#[test]
fn astra_persistent_preserves_codex_wire_effort_and_configuration_updates() {
    let update = json!({"type":"configuration_update", "reasoning":{"effort":"disabled"}});
    let request = json!({
        "model": "gpt-6.3-astra",
        "input": [{"type":"additional_tools", "role":"developer", "tools":[]}, update],
        "reasoning": {"effort":"disabled", "context":"all_turns"},
        "stream": true
    });
    let (payload, stream) = normalize_openai_responses_request(request.clone()).unwrap();
    assert!(stream);
    assert_eq!(payload["reasoning"], request["reasoning"]);
    assert_eq!(payload["input"][1], update);

    let mut create = request.clone();
    create["type"] = json!("response.create");
    let ws = normalize_responses_websocket_create(&serde_json::to_vec(&create).unwrap()).unwrap();
    assert_eq!(ws, payload);

    let mut compact = request.clone();
    compact["model"] = json!("gpt-6-3-astra-2026-12-13");
    let compact = normalize_openai_compact_request(compact).unwrap();
    assert_eq!(compact["reasoning"], request["reasoning"]);
    assert_eq!(compact["input"][1], update);
}

#[test]
fn persistent_wire_effort_is_specific_to_responses() {
    assert!(convert_openai_chat_request_to_codex(&json!({
        "model": "gpt-6.3-astra", "messages": [{"role":"user","content":"test"}],
        "reasoning_effort": "disabled"
    })).is_err());
    let request = json!({"output_config": {"effort":"disabled"}, "thinking":{"type":"enabled"}});
    assert_eq!(anthropic_reasoning_effort(request.as_object().unwrap()).unwrap(), "high");
}

#[test]
fn persistent_requires_catalog_support_and_unrestricted_reasoning() {
    for model in ["gpt-6.2-astra", "gpt-6-astra", "gpt-5.4", "unknown"] {
        let request = json!({
            "model": model, "input": [], "reasoning": {"effort": "disabled"}
        });
        assert!(normalize_openai_responses_request(request.clone()).is_err(), "{model}");
        assert!(normalize_openai_compact_request(request).is_err(), "{model}");
    }
    let (payload, _) = normalize_openai_responses_request(json!({
        "model": "gpt-6.3-astra", "input": [], "reasoning_effort": " Disabled "
    })).unwrap();
    assert_eq!(payload["reasoning"]["effort"], "disabled");
    let mut key = ApiProxyKey::default();
    assert!(ensure_api_proxy_key_allows_payload(&key, &payload).is_ok());
    assert_eq!(
        api_proxy_usage_metadata(&key, "/v1/responses", &payload).reasoning_effort.as_deref(),
        Some("disabled")
    );
    key.allowed_reasoning_efforts = vec!["xhigh".into(), "max".into()];
    assert!(ensure_api_proxy_key_allows_payload(&key, &payload).is_err());
    key.allowed_reasoning_efforts = API_PROXY_REASONING_EFFORTS.iter().map(|s| s.to_string()).collect();
    assert!(ensure_api_proxy_key_allows_payload(&key, &payload).is_ok());
}

#[test]
fn astra_6_3_chat_preserves_the_model_and_key_restrictions() {
    let key = ApiProxyKey {
        allowed_models: vec!["gpt-6.3-astra".into()],
        ..ApiProxyKey::default()
    };
    let older_key = ApiProxyKey {
        allowed_models: vec!["gpt-6.2-astra".into()],
        ..ApiProxyKey::default()
    };
    for (requested, expected) in [
        ("gpt-6.3-astra", "gpt-6.3-astra"),
        ("gpt6.3-astra", "gpt-6.3-astra"),
        ("gpt-6-3-astra-2026-12-13", "gpt-6.3-astra-2026-12-13"),
    ] {
        let (payload, _) = convert_openai_chat_request_to_codex(&json!({
            "model": requested, "messages": [{"role": "user", "content": "hello"}]
        }))
        .unwrap();
        assert_eq!(payload["model"], expected);
        assert!(payload_uses_responses_lite(&payload));
        assert!(ensure_api_proxy_key_allows_payload(&key, &payload).is_ok());
        assert!(ensure_api_proxy_key_allows_payload(&older_key, &payload).is_err());
    }
}

#[test]
fn astra_catalog_aliases_and_snapshots_are_consistent() {
    assert!(MODELS.contains(&"gpt-6-astra"));
    for alias in ["gpt-6-astra", "gpt6-astra", "gpt6", "gpt-6"] {
        assert_eq!(map_client_model_to_upstream(alias).unwrap(), "gpt-6-astra");
        assert_eq!(normalize_model_for_client(alias), "gpt-6-astra");
    }
    let model = map_client_model_to_upstream("gpt6-astra-2026-09-03").unwrap();
    assert_eq!(model, "gpt-6-astra-2026-09-03");
    assert!(is_responses_lite_model(&model));
    assert!(!is_responses_lite_model("gpt-6-astraish"));
    assert_eq!(
        map_client_model_to_upstream("custom-model").unwrap(),
        "custom-model"
    );
}

#[test]
fn sol_and_luna_use_codex_0155_responses_lite() {
    for (model, alias) in [("gpt-6-sol", "gpt6-sol"), ("gpt-6-luna", "gpt6-luna")] {
        assert!(MODELS.contains(&model));
        assert_eq!(map_client_model_to_upstream(alias).unwrap(), model);
        assert_eq!(normalize_model_for_client(alias), model);
        let (payload, _) = normalize_openai_responses_request(json!({
            "model": alias,
            "input": "hello",
            "reasoning": { "effort": "medium" }
        }))
        .unwrap();
        assert_eq!(payload["model"], model);
        assert_eq!(payload["input"][0]["type"], "additional_tools");
        assert_eq!(payload["reasoning"]["context"], "all_turns");
        assert!(payload_uses_responses_lite(&payload));
        assert!(normalize_openai_responses_request(json!({
            "model": model,
            "input": "hello",
            "reasoning": { "effort": "none" }
        }))
        .is_err());
    }
    assert_eq!(
        client_identity::snapshot().headers(&HeaderMap::new(), true),
        client_identity::snapshot().pair()
    );
}

fn assert_astra_lite(payload: &Value) {
    assert_eq!(payload["model"], "gpt-6-astra");
    assert_eq!(payload["input"][0]["type"], "additional_tools");
    assert_eq!(payload["reasoning"]["context"], "all_turns");
    assert_eq!(payload["parallel_tool_calls"], false);
    assert!(payload_uses_responses_lite(payload));
}

#[test]
fn astra_responses_supports_tools_and_all_documented_efforts() {
    for effort in ["low", "medium", "high", "xhigh", "max", "ultra"] {
        let (payload, _) = normalize_openai_responses_request(json!({
            "model": "gpt-6", "input": "hello", "instructions": "Be concise.",
            "reasoning": {"effort": effort},
            "tools": [{"type": "function", "name": "lookup", "parameters": {"type": "object"}}]
        }))
        .unwrap();
        assert_astra_lite(&payload);
        assert_eq!(payload["input"][0]["tools"][0]["name"], "lookup");
        assert_eq!(
            payload["reasoning"]["effort"],
            if effort == "ultra" { "max" } else { effort }
        );
        assert!(payload.get("instructions").is_none());
    }
}

#[test]
fn astra_rejects_none_and_minimal_before_upstream() {
    for effort in ["none", "minimal", " NONE "] {
        let error = normalize_openai_responses_request(json!({
            "model": "gpt-6-astra", "input": "hello", "reasoning": {"effort": effort}
        }))
        .unwrap_err();
        assert!(error.contains("GPT-6 Astra"), "{error}");
        assert!(normalize_openai_compact_request(json!({
            "model": "gpt-6-astra", "input": [], "reasoning": {"effort": effort}
        }))
        .is_err());
    }
}

#[test]
fn astra_chat_anthropic_and_websocket_share_the_lite_transport() {
    let (chat, _) = convert_openai_chat_request_to_codex(&json!({
        "model": "gpt6", "messages": [{"role": "user", "content": "hello"}]
    }))
    .unwrap();
    assert_astra_lite(&chat);
    let (anthropic, _) = convert_anthropic_messages_request_to_codex(&json!({
        "model": "gpt-6-astra", "max_tokens": 10,
        "output_config": {"effort": "low"},
        "messages": [{"role": "user", "content": "hello"}]
    }))
    .unwrap();
    assert_astra_lite(&anthropic);
    assert_eq!(anthropic["reasoning"]["effort"], "low");
    let request = serde_json::to_vec(&json!({
        "type": "response.create", "model": "gpt6-astra", "input": "hello"
    }))
    .unwrap();
    let websocket = normalize_responses_websocket_create(&request).unwrap();
    assert_astra_lite(&websocket);
    let upstream = websocket_response_create_payload(&websocket, Some("turn"));
    assert_eq!(
        upstream["client_metadata"]["ws_request_header_x_openai_internal_codex_responses_lite"],
        "true"
    );
    assert_eq!(upstream["client_metadata"][CODEX_TURN_STATE_HEADER], "turn");
}

#[test]
fn astra_uses_supported_client_version_even_for_old_downstream_clients() {
    let mut headers = HeaderMap::new();
    headers.insert("version", HeaderValue::from_static("0.144.0"));
    headers.insert("user-agent", HeaderValue::from_static("old-client"));
    assert_eq!(
        client_identity::snapshot().headers(&headers, true),
        client_identity::snapshot().pair()
    );
    assert_eq!(
        client_identity::snapshot().headers(&HeaderMap::new(), false),
        client_identity::snapshot().pair()
    );
}

#[test]
fn astra_compact_preserves_max_and_custom_fields() {
    let normalized = normalize_openai_compact_request(json!({
        "model": "gpt6-astra", "input": [], "prompt_cache_key": "session-1",
        "reasoning": {"effort": "ultra"}, "service_tier": "fast"
    }))
    .unwrap();
    let upstream = normalize_codex_compact_reasoning_effort(normalized);
    assert_eq!(upstream["model"], "gpt-6-astra");
    assert_eq!(upstream["reasoning"]["effort"], "max");
    assert_eq!(upstream["prompt_cache_key"], "session-1");
    assert_eq!(upstream["service_tier"], "priority");
}

#[test]
fn astra_aliases_and_snapshots_obey_catalog_family_permissions() {
    for configured in ["gpt-6-astra", "gpt6", "gpt6-astra-2026-09-03"] {
        let settings = AppSettings {
            api_proxy_disabled_models: vec![configured.to_string()],
            ..AppSettings::default()
        };
        let allowed_key = ApiProxyKey {
            allowed_models: vec![configured.to_string()],
            ..ApiProxyKey::default()
        };
        let other_key = ApiProxyKey {
            allowed_models: vec!["gpt-5.6-sol".to_string()],
            ..ApiProxyKey::default()
        };

        for (requested, upstream_model) in [
            ("gpt-6-astra", "gpt-6-astra"),
            ("gpt6", "gpt-6-astra"),
            ("gpt-6", "gpt-6-astra"),
            ("gpt6-astra", "gpt-6-astra"),
            ("gpt6-astra-2026-09-03", "gpt-6-astra-2026-09-03"),
            ("gpt-6-astra-2026-09-03", "gpt-6-astra-2026-09-03"),
        ] {
            let (payload, _) = normalize_openai_responses_request(json!({
                "model": requested,
                "input": "hello"
            }))
            .unwrap();
            assert_eq!(payload["model"], upstream_model);
            assert!(
                ensure_api_proxy_payload_models_enabled(&payload, &settings).is_err(),
                "disabled {configured} must reject {requested}"
            );
            assert!(
                ensure_api_proxy_key_allows_payload(&allowed_key, &payload).is_ok(),
                "allowed {configured} must accept {requested}"
            );
            assert!(ensure_api_proxy_key_allows_payload(&other_key, &payload).is_err());
        }
    }
}

#[test]
fn base_model_permissions_do_not_grant_distinct_pro_or_mini_variants() {
    for model in ["gpt-5.4-pro", "gpt-5.4-mini", "gpt-5.5-pro"] {
        assert_eq!(model_catalog::normalize_model_for_permissions(model), model);
    }
    assert_eq!(
        model_catalog::normalize_model_for_permissions("gpt-5.4-2026-03-05"),
        "gpt-5.4"
    );
}

#[test]
fn invalid_request_errors_are_not_retried_across_the_account_pool() {
    assert!(classify_retriable_failure(
        StatusCode::BAD_REQUEST,
        &Bytes::from_static(br#"{"error":{"message":"Unsupported parameter: temperature"}}"#)
    )
    .is_none());
}
