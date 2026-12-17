use super::native_status::AuthKind;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

const BASE_URL: &str = "https://daily-cloudcode-pa.googleapis.com/v1internal:";

pub struct FetchError {
    pub message: String,
    pub auth_kind: Option<AuthKind>,
}

impl From<String> for FetchError {
    fn from(message: String) -> Self {
        Self {
            message,
            auth_kind: None,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Quota {
    pub groups: Vec<QuotaGroup>,
    pub updated_at: i64,
}

fn parse_gemini_version(lower: &str) -> (u32, u32) {
    let Some(idx) = lower.find("gemini") else {
        return (0, 0);
    };
    let rest =
        lower[idx + "gemini".len()..].trim_start_matches(|c: char| matches!(c, ' ' | '-' | '_'));
    let mut digits = rest.chars().peekable();
    let mut major = 0u32;
    let mut has_major = false;
    while let Some(&ch) = digits.peek() {
        if let Some(d) = ch.to_digit(10) {
            major = major.saturating_mul(10).saturating_add(d);
            has_major = true;
            digits.next();
        } else {
            break;
        }
    }
    if !has_major {
        return (0, 0);
    }
    let mut minor = 0u32;
    if digits.peek() == Some(&'.') {
        digits.next();
        while let Some(&ch) = digits.peek() {
            if let Some(d) = ch.to_digit(10) {
                minor = minor.saturating_mul(10).saturating_add(d);
                digits.next();
            } else {
                break;
            }
        }
    }
    (major, minor)
}

fn has_token(lower: &str, token: &str) -> bool {
    lower
        .split(|c: char| !c.is_ascii_alphanumeric())
        .any(|part| part == token)
}

fn is_specialized_model(lower: &str) -> bool {
    [
        "image",
        "imagen",
        "audio",
        "tts",
        "video",
        "embedding",
        "veo",
        "lyria",
        "robotics",
    ]
    .iter()
    .any(|token| has_token(lower, token))
}

fn model_tier(lower: &str) -> u8 {
    if has_token(lower, "neon") || has_token(lower, "pro") || has_token(lower, "ultra") {
        5
    } else if has_token(lower, "hydrogen") {
        4
    } else if has_token(lower, "lite") || has_token(lower, "mini") {
        2
    } else if has_token(lower, "flash") {
        3
    } else {
        1
    }
}

pub(super) fn model_sort_key(
    name: &str,
) -> (
    bool,
    std::cmp::Reverse<(u32, u32)>,
    std::cmp::Reverse<u8>,
    String,
) {
    let lower = name.to_ascii_lowercase();
    (
        is_specialized_model(&lower),
        std::cmp::Reverse(parse_gemini_version(&lower)),
        std::cmp::Reverse(model_tier(&lower)),
        lower,
    )
}

impl Quota {
    pub fn gemini_only(mut self) -> Self {
        self.groups
            .retain(|group| group.name.to_ascii_lowercase().contains("gemini"));
        self.groups
            .sort_by_cached_key(|group| model_sort_key(&group.name));
        self.groups
            .dedup_by(|a, b| a.name == b.name && a.windows == b.windows);
        self
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct QuotaGroup {
    pub name: String,
    pub windows: Vec<QuotaWindow>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct QuotaWindow {
    pub label: String,
    pub remaining_percent: Option<f64>,
    pub reset_at: Option<i64>,
}

fn window(value: &Value, label: String) -> QuotaWindow {
    let reset_at = value["resetTime"]
        .as_str()
        .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok())
        .map(|v| v.timestamp());
    let remaining_percent = value["remainingFraction"]
        .as_f64()
        .map(|fraction| fraction * 100.0)
        .or_else(|| reset_at.map(|_| 0.0));
    QuotaWindow {
        label,
        remaining_percent,
        reset_at,
    }
}

fn parse_groups(value: Value) -> Result<Quota, String> {
    let groups = value["groups"]
        .as_array()
        .ok_or("Antigravity 额度响应缺少 groups")?;
    Ok(Quota {
        updated_at: crate::utils::now_unix_seconds(),
        groups: groups
            .iter()
            .map(|group| {
                let windows = group["buckets"]
                    .as_array()
                    .ok_or("Antigravity 额度响应缺少 buckets")?
                    .iter()
                    .map(|bucket| {
                        window(
                            bucket,
                            bucket["window"]
                                .as_str()
                                .or(bucket["displayName"].as_str())
                                .or(bucket["bucketId"].as_str())
                                .unwrap_or("Antigravity")
                                .to_string(),
                        )
                    })
                    .collect();
                Ok(QuotaGroup {
                    name: group["displayName"]
                        .as_str()
                        .unwrap_or("Antigravity")
                        .to_string(),
                    windows,
                })
            })
            .collect::<Result<_, String>>()?,
    }
    .gemini_only())
}

fn parse_models(value: Value) -> Result<Quota, String> {
    let models = value["models"]
        .as_object()
        .ok_or("Antigravity 额度响应缺少 models")?;
    Ok(Quota {
        updated_at: crate::utils::now_unix_seconds(),
        groups: models
            .iter()
            .filter(|(_, model)| model.get("quotaInfo").is_some())
            .map(|(id, model)| QuotaGroup {
                name: model["displayName"].as_str().unwrap_or(id).to_string(),
                windows: vec![window(&model["quotaInfo"], String::new())],
            })
            .collect(),
    }
    .gemini_only())
}

async fn request(
    client: &reqwest::Client,
    token: &str,
    method: &str,
) -> Result<(reqwest::StatusCode, Value), String> {
    let response = client
        .post(format!("{BASE_URL}{method}"))
        .bearer_auth(token)
        .header("User-Agent", "antigravity/2.38.0")
        .json(&if method == "loadCodeAssist" {
            json!({"metadata":{"ideType":"ANTIGRAVITY"}})
        } else {
            json!({})
        })
        .send()
        .await
        .map_err(|e| e.to_string())?;
    let status = response.status();
    if !status.is_success() {
        return Ok((status, Value::Null));
    }
    Ok((
        status,
        response
            .json()
            .await
            .map_err(|e| format!("Antigravity 额度响应无法解析: {e}"))?,
    ))
}

fn restriction(value: &Value) -> Option<FetchError> {
    let tiers = value["ineligibleTiers"].as_array()?;
    tiers
        .iter()
        .find(|tier| tier["reasonCode"].as_str() == Some("UNSUPPORTED_LOCATION"))
        .map(|_| FetchError {
            message: "当前账号所在地区无法使用 Antigravity".into(),
            auth_kind: Some(AuthKind::LocationRestricted),
        })
}

pub async fn fetch(client: &reqwest::Client, token: &str) -> Result<Quota, FetchError> {
    let (status, eligibility) = request(client, token, "loadCodeAssist").await?;
    if !status.is_success() {
        return Err(format!("Antigravity 账号状态查询失败（HTTP {}）", status.as_u16()).into());
    }
    if let Some(error) = restriction(&eligibility) {
        return Err(error);
    }
    let (status, value) = request(client, token, "retrieveUserQuotaSummary").await?;
    if status.is_success() {
        let quota = parse_groups(value)?;
        if !quota.groups.is_empty() {
            return Ok(quota);
        }
    }
    let (status, value) = request(client, token, "fetchAvailableModels").await?;
    if !status.is_success() {
        return Err(format!("Antigravity 模型额度查询失败（HTTP {}）", status.as_u16()).into());
    }
    parse_models(value).map_err(Into::into)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parses_grouped_five_hour_and_weekly_remaining_quota() {
        let quota = parse_groups(json!({"groups":[{"displayName":"Gemini Models", "buckets":[
            {"window":"5h", "remainingFraction":0.72, "resetTime":"2030-01-01T00:00:00Z"},
            {"window":"weekly", "remainingFraction":0.34, "resetTime":"2030-01-02T00:00:00Z"}
        ]}]}))
        .unwrap();
        assert_eq!(quota.groups[0].windows[0].remaining_percent, Some(72.0));
        assert_eq!(quota.groups[0].windows[1].remaining_percent, Some(34.0));
        assert_eq!(quota.groups[0].windows[0].reset_at, Some(1893456000));
    }
    #[test]
    fn exhausted_proto_zero_is_not_displayed_as_full_or_unknown() {
        let quota = parse_models(json!({"models":{
            "gemini-exhausted": {"displayName":"Gemini Pro", "quotaInfo":{"resetTime":"2030-01-01T00:00:00Z"}},
            "gemini-unknown": {"quotaInfo":{}}, "no-quota":{}
        }}))
        .unwrap();
        assert_eq!(quota.groups.len(), 2);
        assert_eq!(quota.groups[0].windows[0].remaining_percent, Some(0.0));
        assert_eq!(quota.groups[1].windows[0].remaining_percent, None);
    }

    #[test]
    fn gemini_tab_excludes_third_party_groups_and_models() {
        let quota = parse_groups(json!({"groups":[
            {"displayName":"Gemini Models", "buckets":[{"window":"5h", "remainingFraction":0.72}]},
            {"displayName":"Claude / GPT", "buckets":[{"window":"5h", "remainingFraction":0.63}]},
            {"displayName":"Gemini 4", "buckets":[{"window":"weekly", "remainingFraction":0.46}]}
        ]}))
        .unwrap();
        assert_eq!(
            quota
                .groups
                .iter()
                .map(|group| group.name.as_str())
                .collect::<Vec<_>>(),
            ["Gemini 4", "Gemini Models"]
        );
        let models = parse_models(json!({"models":{
            "claude": {"displayName":"Claude", "quotaInfo":{"remainingFraction":0.9}},
            "gpt": {"displayName":"GPT", "quotaInfo":{"remainingFraction":0.8}},
            "gemini-pro": {"displayName":"Gemini Pro", "quotaInfo":{"remainingFraction":0.7}}
        }}))
        .unwrap();
        assert_eq!(models.groups.len(), 1);
        assert_eq!(models.groups[0].name, "Gemini Pro");
    }

    #[test]
    fn aliases_with_identical_display_and_quota_are_one_model() {
        let quota = parse_models(json!({"models":{
            "gemini-old": {"displayName":"Gemini Flash Lite", "quotaInfo":{"remainingFraction":0.7}},
            "gemini-new": {"displayName":"Gemini Flash Lite", "quotaInfo":{"remainingFraction":0.7}},
            "gemini-other": {"displayName":"Gemini Flash Lite", "quotaInfo":{"remainingFraction":0.2}}
        }})).unwrap();
        assert_eq!(quota.groups.len(), 2);
    }

    #[test]
    fn unsupported_location_is_not_a_healthy_full_quota_account() {
        let error =
            restriction(&json!({"ineligibleTiers":[{"reasonCode":"UNSUPPORTED_LOCATION"}]}))
                .unwrap();
        assert_eq!(error.auth_kind, Some(AuthKind::LocationRestricted));
    }

    #[test]
    fn prioritizes_newest_and_popular_models_first() {
        let quota = parse_models(json!({"models":{
            "gemini-3-flash": {"displayName":"Gemini 3 Flash", "quotaInfo":{"remainingFraction":0.94}},
            "gemini-3.1-flash-image": {"displayName":"Gemini 3.1 Flash Image", "quotaInfo":{"remainingFraction":0.94}},
            "gemini-3.1-flash-lite": {"displayName":"Gemini 3.1 Flash Lite", "quotaInfo":{"remainingFraction":0.94}},
            "gemini-3.5-flash-lite": {"displayName":"Gemini 3.5 Flash Lite", "quotaInfo":{"remainingFraction":0.94}},
            "gemini-3.8-flash-tiered": {"quotaInfo":{"remainingFraction":0.94}},
            "gemini-4-hydrogen-sonar": {"quotaInfo":{"remainingFraction":0.94}}
        }}))
        .unwrap();
        let names = quota
            .groups
            .iter()
            .map(|group| group.name.as_str())
            .collect::<Vec<_>>();
        assert_eq!(
            names,
            [
                "gemini-4-hydrogen-sonar",
                "gemini-3.8-flash-tiered",
                "Gemini 3.5 Flash Lite",
                "Gemini 3.1 Flash Lite",
                "Gemini 3 Flash",
                "Gemini 3.1 Flash Image",
            ]
        );
    }
}
