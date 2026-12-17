use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    fs,
    time::{Duration, Instant},
};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum AuthKind {
    Ready,
    LocationRestricted,
    Blocked,
    NeedsLogin,
    Unverified,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuthStatus {
    pub kind: AuthKind,
    pub message: Option<String>,
    pub checked_at: i64,
}

pub struct Probe {
    pub email: Option<String>,
    pub status: AuthStatus,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Endpoint {
    http_port: u16,
    csrf_token: String,
}

fn endpoint() -> Result<Option<Endpoint>, String> {
    let directory = dirs::home_dir()
        .ok_or("无法读取用户目录")?
        .join(".gemini/antigravity/daemon");
    let entries = match fs::read_dir(directory) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.to_string()),
    };
    let mut files = entries
        .filter_map(Result::ok)
        .filter(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            name.starts_with("hub_") && name.ends_with(".json")
        })
        .collect::<Vec<_>>();
    files.sort_by_key(|entry| entry.metadata().and_then(|m| m.modified()).ok());
    files
        .last()
        .map(|file| {
            serde_json::from_slice(&fs::read(file.path()).map_err(|e| e.to_string())?)
                .map_err(|e| e.to_string())
        })
        .transpose()
}

fn parse(auth: Value, user: Value) -> Result<Probe, String> {
    let result = auth.get("authResult").ok_or("Antigravity 未返回登录状态")?;
    let message = result["uiMessage"]
        .as_str()
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    let kind = if result["hasValidAuth"].as_bool() == Some(true) {
        AuthKind::Ready
    } else if result.get("ineligible").is_some() {
        if message
            .as_deref()
            .is_some_and(|s| s.to_ascii_lowercase().contains("location"))
        {
            AuthKind::LocationRestricted
        } else {
            AuthKind::Blocked
        }
    } else if [
        "verificationRequired",
        "tosViolation",
        "generalError",
        "projectRequired",
        "licenseRequired",
    ]
    .iter()
    .any(|key| result.get(*key).is_some())
    {
        AuthKind::Blocked
    } else {
        AuthKind::NeedsLogin
    };
    Ok(Probe {
        email: user
            .pointer("/userStatus/email")
            .and_then(Value::as_str)
            .map(str::to_owned),
        status: AuthStatus {
            kind,
            message,
            checked_at: crate::utils::now_unix_seconds(),
        },
    })
}

pub async fn read() -> Result<Option<Probe>, String> {
    let Some(endpoint) = endpoint()? else {
        return Ok(None);
    };
    let client = reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(2))
        .build()
        .map_err(|e| e.to_string())?;
    let request = |method: &str| {
        client
            .post(format!(
                "http://127.0.0.1:{}/exa.language_server_pb.LanguageServerService/{method}",
                endpoint.http_port
            ))
            .header("x-codeium-csrf-token", &endpoint.csrf_token)
            .header("Connect-Protocol-Version", "1")
            .json(&serde_json::json!({}))
            .send()
    };
    let (auth, user) = tokio::try_join!(request("GetAuthStatus"), request("GetUserStatus"))
        .map_err(|e| e.to_string())?;
    let auth = auth
        .error_for_status()
        .map_err(|e| e.to_string())?
        .json::<Value>()
        .await
        .map_err(|e| e.to_string())?;
    let user = user
        .error_for_status()
        .map_err(|e| e.to_string())?
        .json::<Value>()
        .await
        .map_err(|e| e.to_string())?;
    parse(auth, user).map(Some)
}

pub async fn wait_for(email: &str) -> AuthStatus {
    let deadline = Instant::now() + Duration::from_secs(15);
    let mut last_status = None;
    loop {
        if let Ok(Some(probe)) = read().await {
            if probe
                .email
                .as_deref()
                .is_some_and(|actual| actual.eq_ignore_ascii_case(email))
            {
                if matches!(
                    probe.status.kind,
                    AuthKind::Ready | AuthKind::LocationRestricted | AuthKind::Blocked
                ) {
                    return probe.status;
                }
                last_status = Some(probe.status);
            }
        }
        if Instant::now() >= deadline {
            return last_status.unwrap_or(AuthStatus {
                kind: AuthKind::Unverified,
                message: Some("Antigravity 未确认目标账号的登录状态".into()),
                checked_at: crate::utils::now_unix_seconds(),
            });
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
}

pub fn apply(store: &mut super::store::Store, probe: Probe) {
    let target = store
        .accounts
        .iter_mut()
        .find(|account| match &probe.email {
            Some(email) => account
                .credentials
                .id_token_email
                .eq_ignore_ascii_case(email),
            None => store.current_id.as_ref() == Some(&account.id),
        });
    if let Some(account) = target {
        let id = account.id.clone();
        if probe.status.kind != AuthKind::Ready {
            account.quota = None;
        }
        account.native_auth = Some(probe.status);
        store.current_id = Some(id.clone());
        store.record_active(&id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn recognized_credentials_with_region_rejection_are_not_ready() {
        let probe = parse(json!({"authResult":{"uiMessage":"not currently available in your location", "ineligible":{}}}), json!({"userStatus":{"email":"user@example.com"}})).unwrap();
        assert_eq!(probe.email.as_deref(), Some("user@example.com"));
        assert_eq!(probe.status.kind, AuthKind::LocationRestricted);
    }
    #[test]
    fn only_native_has_valid_auth_confirms_ready() {
        let user = json!({"userStatus":{"email":"user@example.com"}});
        assert_eq!(
            parse(json!({"authResult":{"hasValidAuth":true}}), user.clone())
                .unwrap()
                .status
                .kind,
            AuthKind::Ready
        );
        assert_eq!(
            parse(json!({"authResult":{}}), user).unwrap().status.kind,
            AuthKind::NeedsLogin
        );
    }
}
