use super::*;
use crate::profile_files::relay_identity::provider_id;
use std::io::Write;

struct Fixture {
    home: PathBuf,
    roots: Vec<PathBuf>,
    cache: TokenUsageCache,
    now: i64,
}

impl Fixture {
    fn new() -> Self {
        let home = tests::unique_temp_dir();
        let roots = vec![home.join("sessions"), home.join("archived_sessions")];
        for root in &roots {
            fs::create_dir_all(root).unwrap();
        }
        fs::write(
            home.join("config.toml"),
            format!(
                "[model_providers.openai]\n[model_providers.{}]\n[model_providers.{}]\n",
                provider_id("api-a"),
                provider_id("api-b"),
            ),
        )
        .unwrap();
        Self {
            home,
            roots,
            cache: TokenUsageCache::default(),
            now: parse_timestamp("2026-12-05T06:10:00Z").unwrap(),
        }
    }

    fn write_session(
        &self,
        id: &str,
        payload: Value,
        events: &[String],
        archived: bool,
    ) -> PathBuf {
        let path = self.roots[usize::from(archived)].join(format!("rollout-{id}.jsonl"));
        let mut lines = vec![serde_json::json!({
            "type": "session_meta",
            "timestamp": "2026-12-05T06:00:00Z",
            "payload": payload,
        })
        .to_string()];
        lines.extend_from_slice(events);
        fs::write(&path, format!("{}\n", lines.join("\n"))).unwrap();
        path
    }

    fn snapshot(&mut self) -> CodexTokenUsageSnapshot {
        scan_codex_token_usage_roots_with_cache(&self.roots, self.now, &mut self.cache)
    }

    fn switch_history_provider(&self, provider: &str) {
        // No state database is present: this fixture exercises JSONL migration only.
        let result = crate::provider_sync::sync_provider(Some(&self.home), provider).unwrap();
        assert!(!result.sqlite_present);
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.home);
    }
}

fn token(second: u8, total: u64, output: u64) -> String {
    serde_json::json!({
        "timestamp": format!("2026-12-05T06:00:{second:02}.000Z"),
        "type": "event_msg",
        "payload": {
            "type": "token_count",
            "info": {"total_token_usage": {
                "input_tokens": total - output,
                "output_tokens": output,
                "total_tokens": total,
            }},
        },
    })
    .to_string()
}

fn account<'a>(snapshot: &'a CodexTokenUsageSnapshot, id: &str) -> &'a CodexAccountTokenUsage {
    snapshot
        .accounts
        .iter()
        .find(|usage| usage.account_id == id)
        .unwrap()
}

#[test]
fn api_totals_and_speed_survive_multiple_provider_switches_and_cache_refreshes() {
    let mut fixture = Fixture::new();
    fixture.write_session(
        "api-a",
        serde_json::json!({
            "id": "session-a", "model_provider": provider_id("api-a"),
        }),
        &[token(2, 1_000, 100), token(4, 1_500, 200)],
        false,
    );
    fixture.write_session(
        "api-b",
        serde_json::json!({
            "id": "session-b", "model_provider": provider_id("api-b"),
        }),
        &[token(5, 2_000, 500)],
        false,
    );
    fixture.write_session(
        "native",
        serde_json::json!({
            "id": "session-native", "model_provider": "openai", "creator_account_id": "native",
        }),
        &[token(3, 3_000, 300)],
        false,
    );
    fixture.write_session(
        "unknown",
        serde_json::json!({
            "id": "session-unknown", "model_provider": "codex_tools_relay",
        }),
        &[token(2, 700, 70)],
        true,
    );

    let initial = fixture.snapshot();
    assert_eq!(initial.last_24h.total_tokens, 7_200);
    assert_eq!(initial.accounts.len(), 3);
    assert_eq!(
        account(&initial, "relay:api-a").last_24h.total_tokens,
        1_500
    );
    assert_eq!(account(&initial, "relay:api-a").output_tps_24h, Some(50.0));
    assert_eq!(
        account(&initial, "relay:api-b").last_24h.total_tokens,
        2_000
    );
    assert_eq!(account(&initial, "relay:api-b").output_tps_24h, Some(100.0));

    for provider in [
        provider_id("api-b"),
        "openai".to_string(),
        provider_id("api-a"),
    ] {
        fixture.switch_history_provider(&provider);
        let after = fixture.snapshot();
        assert_eq!(after.accounts, initial.accounts);
        assert_eq!(after.last_24h, initial.last_24h);
        assert_eq!(after.event_count, initial.event_count);
    }
}

#[test]
fn resumed_api_session_stays_with_its_creator_and_archived_usage_is_included() {
    let mut fixture = Fixture::new();
    let path = fixture.write_session(
        "api-a",
        serde_json::json!({
            "id": "session-a", "model_provider": provider_id("api-a"),
        }),
        &[token(2, 1_000, 100)],
        true,
    );
    fixture.snapshot();
    fixture.switch_history_provider("openai");
    writeln!(
        fs::OpenOptions::new().append(true).open(path).unwrap(),
        "{}",
        token(4, 1_500, 200)
    )
    .unwrap();
    fixture.write_session(
        "api-b",
        serde_json::json!({
            "id": "session-b", "model_provider": provider_id("api-b"),
        }),
        &[token(2, 2_000, 200)],
        false,
    );
    let snapshot = fixture.snapshot();
    assert_eq!(snapshot.accounts.len(), 2);
    assert_eq!(
        account(&snapshot, "relay:api-a").last_24h.total_tokens,
        1_500
    );
    assert_eq!(account(&snapshot, "relay:api-a").response_count_24h, 2);
    assert_eq!(
        account(&snapshot, "relay:api-b").last_24h.total_tokens,
        2_000
    );
}

#[test]
fn api_forks_charge_only_new_tokens_to_the_childs_creator() {
    let mut fixture = Fixture::new();
    let inherited = vec![token(1, 100, 10), token(2, 200, 20)];
    fixture.write_session(
        "parent",
        serde_json::json!({
            "id": "parent", "model_provider": provider_id("api-a"),
        }),
        &inherited,
        false,
    );
    let mut child_events = inherited;
    child_events.push(token(3, 250, 25));
    fixture.write_session(
        "child",
        serde_json::json!({
            "id": "child", "forked_from_id": "parent", "model_provider": provider_id("api-b"),
        }),
        &child_events,
        false,
    );

    let before = fixture.snapshot();
    assert_eq!(before.last_24h.total_tokens, 250);
    assert_eq!(account(&before, "relay:api-a").last_24h.total_tokens, 200);
    assert_eq!(account(&before, "relay:api-b").last_24h.total_tokens, 50);
    fixture.switch_history_provider("openai");
    let after = fixture.snapshot();
    assert_eq!(after.accounts, before.accounts);
    assert_eq!(after.last_24h, before.last_24h);
    assert_eq!(after.unresolved_fork_count, 0);
}
