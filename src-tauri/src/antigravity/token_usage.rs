use super::{store, AntigravityState};
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::SystemTime;
use tauri::{AppHandle, State};
use time::format_description::well_known::Rfc3339;
use time::OffsetDateTime;

const DAY_SECONDS: i64 = 24 * 60 * 60;
const TAIL_SIGNATURE_BYTES: u64 = 128;
const TPS_MIN_RESPONSE_MS: i64 = 200;
const TPS_MAX_RESPONSE_MS: i64 = 10 * 60 * 1000;
const TPS_MIN_TOTAL_DURATION_MS: i64 = 1000;

#[derive(Debug, Clone, Default, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TokenTotals {
    pub input_tokens: u64,
    pub cached_input_tokens: u64,
    pub output_tokens: u64,
    pub reasoning_output_tokens: u64,
    pub total_tokens: u64,
}

impl TokenTotals {
    fn add(&mut self, event: &PlannerEvent) {
        self.input_tokens = self.input_tokens.saturating_add(event.input_tokens);
        self.cached_input_tokens = self
            .cached_input_tokens
            .saturating_add(event.cached_input_tokens);
        self.output_tokens = self.output_tokens.saturating_add(event.output_tokens);
        self.total_tokens = self.total_tokens.saturating_add(event.total_tokens);
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct TpsAccumulator {
    output_tokens: u64,
    duration_ms: i64,
}

impl TpsAccumulator {
    fn add(&mut self, output_tokens: u64, duration_ms: i64) {
        self.output_tokens = self.output_tokens.saturating_add(output_tokens);
        self.duration_ms = self.duration_ms.saturating_add(duration_ms);
    }

    fn rate(&self) -> Option<f64> {
        (self.duration_ms >= TPS_MIN_TOTAL_DURATION_MS && self.output_tokens > 0)
            .then(|| round_tps(self.output_tokens as f64 * 1000.0 / self.duration_ms as f64))
    }
}

#[derive(Debug, Clone, Default, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AntigravityAccountTokenUsage {
    pub account_id: String,
    pub last_24h: TokenTotals,
    pub last_7d: TokenTotals,
    pub last_30d: TokenTotals,
    pub last_active_at: Option<i64>,
    pub response_count_24h: usize,
    pub output_tps_24h: Option<f64>,
    pub output_tps_7d: Option<f64>,
    pub latest_output_tps: Option<f64>,
    #[serde(skip)]
    tps_24h: TpsAccumulator,
    #[serde(skip)]
    tps_7d: TpsAccumulator,
    #[serde(skip)]
    latest_tps_at: Option<i64>,
}

impl AntigravityAccountTokenUsage {
    fn new(account_id: String) -> Self {
        Self {
            account_id,
            ..Self::default()
        }
    }

    fn observe(
        &mut self,
        event: &PlannerEvent,
        last_24h_start: i64,
        last_7d_start: i64,
        last_30d_start: i64,
    ) {
        if event.timestamp_s < last_30d_start {
            return;
        }
        self.last_30d.add(event);
        self.last_active_at = Some(
            self.last_active_at
                .map_or(event.timestamp_s, |prev| prev.max(event.timestamp_s)),
        );
        if event.timestamp_s >= last_7d_start {
            self.last_7d.add(event);
        }
        if event.timestamp_s >= last_24h_start {
            self.last_24h.add(event);
            self.response_count_24h += 1;
        }
        let Some(duration_ms) = event.duration_ms else {
            return;
        };
        if event.output_tokens == 0 {
            return;
        }
        if event.timestamp_s >= last_7d_start {
            self.tps_7d.add(event.output_tokens, duration_ms);
        }
        if event.timestamp_s >= last_24h_start {
            self.tps_24h.add(event.output_tokens, duration_ms);
        }
        if self
            .latest_tps_at
            .map_or(true, |prev| event.timestamp_ms >= prev)
        {
            self.latest_tps_at = Some(event.timestamp_ms);
            self.latest_output_tps = Some(round_tps(
                event.output_tokens as f64 * 1000.0 / duration_ms as f64,
            ));
        }
    }
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AntigravityTokenUsageSnapshot {
    pub updated_at: i64,
    pub accounts: Vec<AntigravityAccountTokenUsage>,
}

#[derive(Debug, Clone)]
struct PlannerEvent {
    timestamp_s: i64,
    timestamp_ms: i64,
    input_tokens: u64,
    cached_input_tokens: u64,
    output_tokens: u64,
    total_tokens: u64,
    duration_ms: Option<i64>,
}

#[derive(Debug, Clone, Copy)]
struct PendingPlanner {
    event_index: usize,
    start_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct FileFingerprint {
    length: u64,
    modified_at: Option<SystemTime>,
}

#[derive(Debug, Clone)]
struct CachedTranscript {
    fingerprint: FileFingerprint,
    tail_signature: Vec<u8>,
    events: Vec<PlannerEvent>,
    pending: Option<PendingPlanner>,
}

#[derive(Default)]
struct TranscriptCache {
    files: HashMap<PathBuf, CachedTranscript>,
}

static TRANSCRIPT_CACHE: OnceLock<Mutex<TranscriptCache>> = OnceLock::new();

#[derive(Deserialize)]
struct TranscriptStep<'a> {
    #[serde(rename = "type", borrow)]
    kind: Cow<'a, str>,
    #[serde(borrow)]
    created_at: Option<Cow<'a, str>>,
    #[serde(default)]
    input_tokens: u64,
    #[serde(default)]
    cache_read_tokens: u64,
    #[serde(default)]
    output_tokens: u64,
}

fn round_tps(value: f64) -> f64 {
    (value * 10.0).round() / 10.0
}

fn parse_rfc3339_ms(raw: &str) -> Option<(i64, i64)> {
    let dt = OffsetDateTime::parse(raw, &Rfc3339).ok()?;
    let ms = i64::try_from(dt.unix_timestamp_nanos() / 1_000_000).ok()?;
    Some((dt.unix_timestamp(), ms))
}

fn read_tail_signature(file: &mut File, length: u64) -> std::io::Result<Vec<u8>> {
    let sig_len = length.min(TAIL_SIGNATURE_BYTES) as usize;
    if sig_len == 0 {
        return Ok(Vec::new());
    }
    file.seek(SeekFrom::Start(length - sig_len as u64))?;
    let mut buf = vec![0u8; sig_len];
    file.read_exact(&mut buf)?;
    Ok(buf)
}

fn parse_lines(
    reader: impl BufRead,
    events: &mut Vec<PlannerEvent>,
    pending: &mut Option<PendingPlanner>,
) {
    let mut buf = String::new();
    let mut reader = reader;
    loop {
        buf.clear();
        let Ok(read) = reader.read_line(&mut buf) else {
            break;
        };
        if read == 0 {
            break;
        }
        let is_planner_hint = buf.contains("\"PLANNER_RESPONSE\"");
        if pending.is_none() && !is_planner_hint {
            continue;
        }
        let Ok(step) = serde_json::from_str::<TranscriptStep<'_>>(&buf) else {
            continue;
        };
        let parsed_ts = step.created_at.as_deref().and_then(parse_rfc3339_ms);
        if let Some(prev) = pending.take() {
            if step.kind != "USER_INPUT" && step.kind != "SYSTEM_MESSAGE" {
                if let Some((_, next_ms)) = parsed_ts {
                    let duration = next_ms.saturating_sub(prev.start_ms);
                    if (TPS_MIN_RESPONSE_MS..=TPS_MAX_RESPONSE_MS).contains(&duration) {
                        if let Some(target) = events.get_mut(prev.event_index) {
                            target.duration_ms = Some(duration);
                        }
                    }
                }
            }
        }
        if step.kind == "PLANNER_RESPONSE" {
            let Some((timestamp_s, timestamp_ms)) = parsed_ts else {
                continue;
            };
            let input_tokens = step.input_tokens.saturating_add(step.cache_read_tokens);
            let total_tokens = input_tokens.saturating_add(step.output_tokens);
            let event_index = events.len();
            events.push(PlannerEvent {
                timestamp_s,
                timestamp_ms,
                input_tokens,
                cached_input_tokens: step.cache_read_tokens,
                output_tokens: step.output_tokens,
                total_tokens,
                duration_ms: None,
            });
            if step.output_tokens > 0 {
                *pending = Some(PendingPlanner {
                    event_index,
                    start_ms: timestamp_ms,
                });
            }
        }
    }
}

fn parse_transcript_file(
    path: &Path,
    fingerprint: FileFingerprint,
) -> std::io::Result<CachedTranscript> {
    let mut file = File::open(path)?;
    let tail_signature = read_tail_signature(&mut file, fingerprint.length)?;
    file.seek(SeekFrom::Start(0))?;
    let mut events = Vec::new();
    let mut pending = None;
    parse_lines(
        BufReader::new(file.take(fingerprint.length)),
        &mut events,
        &mut pending,
    );
    Ok(CachedTranscript {
        fingerprint,
        tail_signature,
        events,
        pending,
    })
}

fn append_transcript_file(
    path: &Path,
    fingerprint: &FileFingerprint,
    cached: &mut CachedTranscript,
) -> std::io::Result<bool> {
    if fingerprint.length <= cached.fingerprint.length
        || cached.tail_signature.last() != Some(&b'\n')
    {
        return Ok(false);
    }
    let mut file = File::open(path)?;
    let prev_tail = read_tail_signature(&mut file, cached.fingerprint.length)?;
    if prev_tail != cached.tail_signature {
        return Ok(false);
    }
    let new_tail = read_tail_signature(&mut file, fingerprint.length)?;
    file.seek(SeekFrom::Start(cached.fingerprint.length))?;
    parse_lines(
        BufReader::new(file.take(fingerprint.length - cached.fingerprint.length)),
        &mut cached.events,
        &mut cached.pending,
    );
    cached.fingerprint = fingerprint.clone();
    cached.tail_signature = new_tail;
    Ok(true)
}

fn collect_transcript_paths(brain_dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(brain_dir) else {
        return Vec::new();
    };
    let mut paths = Vec::new();
    for entry in entries.flatten() {
        let candidate = entry
            .path()
            .join(".system_generated")
            .join("logs")
            .join("transcript.jsonl");
        if candidate.is_file() {
            paths.push(candidate);
        }
    }
    paths.sort();
    paths
}

fn resolve_account_id<'a>(
    timestamp_s: i64,
    switch_history: &'a [store::AccountSwitchEvent],
    fallback_account_id: Option<&'a str>,
) -> Option<&'a str> {
    if switch_history.is_empty() {
        return fallback_account_id;
    }
    let end = switch_history.partition_point(|entry| entry.switched_at <= timestamp_s);
    Some(&switch_history[end.saturating_sub(1)].account_id)
}

fn scan_brain_dir_with_cache(
    brain_dir: &Path,
    now: i64,
    switch_history: &[store::AccountSwitchEvent],
    fallback_account_id: Option<&str>,
    cache: &mut TranscriptCache,
) -> AntigravityTokenUsageSnapshot {
    let paths = collect_transcript_paths(brain_dir);
    let cutoff_secs = now.saturating_sub(31 * DAY_SECONDS).max(0) as u64;
    let mut active_sources = Vec::with_capacity(paths.len());
    for path in paths {
        let Ok(metadata) = fs::metadata(&path) else {
            continue;
        };
        if !metadata.is_file() {
            continue;
        }
        let modified_at = metadata.modified().ok();
        if let Some(modified) = modified_at {
            if let Ok(since_epoch) = modified.duration_since(SystemTime::UNIX_EPOCH) {
                if since_epoch.as_secs() < cutoff_secs {
                    continue;
                }
            }
        }
        active_sources.push((
            path,
            FileFingerprint {
                length: metadata.len(),
                modified_at,
            },
        ));
    }

    let active_set: HashSet<&PathBuf> = active_sources.iter().map(|(p, _)| p).collect();
    cache.files.retain(|path, _| active_set.contains(path));

    for (path, fingerprint) in &active_sources {
        if cache
            .files
            .get(path)
            .is_some_and(|cached| cached.fingerprint == *fingerprint)
        {
            continue;
        }
        let appended = cache
            .files
            .get_mut(path)
            .and_then(|cached| append_transcript_file(path, fingerprint, cached).ok())
            .unwrap_or(false);
        if appended {
            continue;
        }
        match parse_transcript_file(path, fingerprint.clone()) {
            Ok(parsed) => {
                cache.files.insert(path.clone(), parsed);
            }
            Err(_) => {
                cache.files.remove(path);
            }
        }
    }

    let last_24h_start = now.saturating_sub(DAY_SECONDS);
    let last_7d_start = now.saturating_sub(7 * DAY_SECONDS);
    let last_30d_start = now.saturating_sub(30 * DAY_SECONDS);
    let mut accounts: HashMap<String, AntigravityAccountTokenUsage> = HashMap::new();

    for (path, _) in &active_sources {
        let Some(cached) = cache.files.get(path) else {
            continue;
        };
        for event in &cached.events {
            if event.timestamp_s < last_30d_start {
                continue;
            }
            let Some(account_id) =
                resolve_account_id(event.timestamp_s, switch_history, fallback_account_id)
            else {
                continue;
            };
            accounts
                .entry(account_id.to_owned())
                .or_insert_with(|| AntigravityAccountTokenUsage::new(account_id.to_owned()))
                .observe(event, last_24h_start, last_7d_start, last_30d_start);
        }
    }

    let mut account_list = accounts
        .into_values()
        .filter(|account| account.last_30d.total_tokens > 0)
        .map(|mut account| {
            account.output_tps_24h = account.tps_24h.rate();
            account.output_tps_7d = account.tps_7d.rate();
            account
        })
        .collect::<Vec<_>>();
    account_list.sort_by(|a, b| a.account_id.cmp(&b.account_id));

    AntigravityTokenUsageSnapshot {
        updated_at: now,
        accounts: account_list,
    }
}

#[tauri::command]
pub async fn antigravity_get_token_usage(
    app: AppHandle,
    state: State<'_, AntigravityState>,
) -> Result<AntigravityTokenUsageSnapshot, String> {
    let (switch_history, fallback_account_id) = {
        let _guard = state.operations.lock().await;
        let data = store::read(&app)?;
        let fallback = data
            .current_id
            .clone()
            .or_else(|| (data.accounts.len() == 1).then(|| data.accounts[0].id.clone()));
        (data.switch_history, fallback)
    };
    let brain_dir = dirs::home_dir()
        .ok_or("无法读取用户目录")?
        .join(".gemini/antigravity/brain");
    tauri::async_runtime::spawn_blocking(move || {
        let mut cache = TRANSCRIPT_CACHE
            .get_or_init(|| Mutex::new(TranscriptCache::default()))
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        scan_brain_dir_with_cache(
            &brain_dir,
            crate::utils::now_unix_seconds(),
            &switch_history,
            fallback_account_id.as_deref(),
            &mut cache,
        )
    })
    .await
    .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn write_transcript(root: &Path, conv: &str, lines: &[serde_json::Value]) -> PathBuf {
        let dir = root.join(conv).join(".system_generated").join("logs");
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("transcript.jsonl");
        let content = lines
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("\n")
            + "\n";
        fs::write(&path, content).unwrap();
        path
    }

    #[test]
    fn calculates_tokens_and_output_tps_ignoring_user_idle_time() {
        let root = std::env::temp_dir().join(format!("ag-tps-test-{}", uuid::Uuid::new_v4()));
        let now = OffsetDateTime::parse("2026-12-11T12:00:00Z", &Rfc3339)
            .unwrap()
            .unix_timestamp();
        write_transcript(
            &root,
            "conv-1",
            &[
                json!({"type":"USER_INPUT","created_at":"2026-12-11T10:00:00Z"}),
                json!({"type":"PLANNER_RESPONSE","created_at":"2026-12-11T10:00:00Z","input_tokens":1000,"cache_read_tokens":500,"output_tokens":200}),
                json!({"type":"GENERIC","created_at":"2026-12-11T10:00:02Z"}),
                json!({"type":"PLANNER_RESPONSE","created_at":"2026-12-11T10:00:03Z","input_tokens":400,"cache_read_tokens":1200,"output_tokens":300}),
                json!({"type":"GENERIC","created_at":"2026-12-11T10:00:06Z"}),
                json!({"type":"PLANNER_RESPONSE","created_at":"2026-12-11T10:00:06Z","input_tokens":100,"cache_read_tokens":0,"output_tokens":50}),
                json!({"type":"USER_INPUT","created_at":"2026-12-11T10:05:00Z"}),
            ],
        );

        let mut cache = TranscriptCache::default();
        let snapshot = scan_brain_dir_with_cache(&root, now, &[], Some("acct-1"), &mut cache);
        assert_eq!(snapshot.accounts.len(), 1);
        let usage = &snapshot.accounts[0];
        assert_eq!(usage.account_id, "acct-1");
        assert_eq!(usage.response_count_24h, 3);
        assert_eq!(usage.last_24h.total_tokens, 3750);
        // 500 output tokens over 5s (2s + 3s); final response followed by USER_INPUT is excluded from TPS
        assert_eq!(usage.output_tps_24h, Some(100.0));
        assert_eq!(usage.latest_output_tps, Some(100.0));
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn supports_incremental_append_and_switch_history_attribution() {
        let root = std::env::temp_dir().join(format!("ag-tps-inc-{}", uuid::Uuid::new_v4()));
        let now = OffsetDateTime::parse("2026-12-11T12:00:00Z", &Rfc3339)
            .unwrap()
            .unix_timestamp();
        let switch_at = OffsetDateTime::parse("2026-12-11T11:00:00Z", &Rfc3339)
            .unwrap()
            .unix_timestamp();
        let history = vec![
            store::AccountSwitchEvent {
                account_id: "acct-a".into(),
                switched_at: switch_at - 7200,
            },
            store::AccountSwitchEvent {
                account_id: "acct-b".into(),
                switched_at: switch_at,
            },
        ];
        let path = write_transcript(
            &root,
            "conv-1",
            &[
                json!({"type":"PLANNER_RESPONSE","created_at":"2026-12-11T10:00:00Z","input_tokens":100,"cache_read_tokens":0,"output_tokens":100}),
                json!({"type":"GENERIC","created_at":"2026-12-11T10:00:02Z"}),
                json!({"type":"PLANNER_RESPONSE","created_at":"2026-12-11T11:10:00Z","input_tokens":200,"cache_read_tokens":0,"output_tokens":400}),
            ],
        );

        let mut cache = TranscriptCache::default();
        let initial = scan_brain_dir_with_cache(&root, now, &history, Some("acct-b"), &mut cache);
        assert_eq!(initial.accounts.len(), 2);
        assert_eq!(initial.accounts[0].account_id, "acct-a");
        assert_eq!(initial.accounts[0].output_tps_24h, Some(50.0));
        assert_eq!(initial.accounts[1].account_id, "acct-b");
        assert_eq!(initial.accounts[1].output_tps_24h, None);

        // Append next step resolving acct-b's pending response
        let mut appended = fs::read_to_string(&path).unwrap();
        appended.push_str(&format!(
            "{}\n",
            json!({"type":"GENERIC","created_at":"2026-12-11T11:10:04Z"})
        ));
        fs::write(&path, appended).unwrap();

        let updated = scan_brain_dir_with_cache(&root, now, &history, Some("acct-b"), &mut cache);
        assert_eq!(updated.accounts[1].output_tps_24h, Some(100.0));
        let _ = fs::remove_dir_all(root);
    }
}
