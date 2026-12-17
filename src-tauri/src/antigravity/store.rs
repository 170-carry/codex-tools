use super::credentials::Credentials;
use serde::{Deserialize, Serialize};
use std::{fs, path::Path};
use tauri::AppHandle;

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Account {
    pub id: String,
    pub label: String,
    pub credentials: Credentials,
    #[serde(default)]
    pub quota: Option<super::quota::Quota>,
    #[serde(default)]
    pub quota_error: Option<String>,
    #[serde(default)]
    pub native_auth: Option<super::native_status::AuthStatus>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AccountSwitchEvent {
    pub account_id: String,
    pub switched_at: i64,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Store {
    pub accounts: Vec<Account>,
    pub current_id: Option<String>,
    #[serde(default)]
    pub switch_history: Vec<AccountSwitchEvent>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountSummary<'a> {
    id: &'a str,
    label: &'a str,
    email: &'a str,
    is_current: bool,
    expires_at: i64,
    quota: Option<super::quota::Quota>,
    quota_error: &'a Option<String>,
    native_auth: &'a Option<super::native_status::AuthStatus>,
}

#[derive(Serialize)]
pub struct Summary<'a> {
    accounts: Vec<AccountSummary<'a>>,
}

impl Store {
    pub fn summary(&self) -> Result<serde_json::Value, String> {
        let accounts = self
            .accounts
            .iter()
            .map(|a| {
                Ok(AccountSummary {
                    id: &a.id,
                    label: &a.label,
                    email: &a.credentials.id_token_email,
                    is_current: self.current_id.as_deref() == Some(&a.id),
                    expires_at: a.credentials.expires_at()?,
                    quota: a.quota.clone().map(super::quota::Quota::gemini_only),
                    quota_error: &a.quota_error,
                    native_auth: &a.native_auth,
                })
            })
            .collect::<Result<_, String>>()?;
        serde_json::to_value(Summary { accounts }).map_err(|e| e.to_string())
    }

    pub fn record_active(&mut self, account_id: &str) {
        if self
            .switch_history
            .last()
            .is_some_and(|entry| entry.account_id == account_id)
        {
            return;
        }
        self.switch_history.push(AccountSwitchEvent {
            account_id: account_id.to_owned(),
            switched_at: crate::utils::now_unix_seconds(),
        });
    }

    pub fn upsert(&mut self, credentials: Credentials, label: Option<String>) -> String {
        if let Some(account) = self.accounts.iter_mut().find(|a| {
            a.credentials
                .id_token_email
                .eq_ignore_ascii_case(&credentials.id_token_email)
        }) {
            account.credentials = credentials;
            if let Some(label) = label.filter(|s| !s.trim().is_empty()) {
                account.label = label.trim().into();
            }
            return account.id.clone();
        }
        let id = uuid::Uuid::new_v4().to_string();
        self.accounts.push(Account {
            id: id.clone(),
            label: label
                .filter(|s| !s.trim().is_empty())
                .map(|s| s.trim().into())
                .unwrap_or_else(|| credentials.id_token_email.clone()),
            credentials,
            quota: None,
            quota_error: None,
            native_auth: None,
        });
        id
    }
}

pub fn read(app: &AppHandle) -> Result<Store, String> {
    let path = crate::app_paths::app_data_dir(app)?.join("antigravity-accounts.json");
    match fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(|e| e.to_string()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Store::default()),
        Err(e) => Err(e.to_string()),
    }
}

pub fn write_json(path: &Path, value: &impl Serialize) -> Result<(), String> {
    fs::create_dir_all(path.parent().ok_or("无效路径")?).map_err(|e| e.to_string())?;
    crate::auth::write_auth_file_atomically(
        path,
        &serde_json::to_vec_pretty(value).map_err(|e| e.to_string())?,
    )
}

pub fn save(app: &AppHandle, data: &Store) -> Result<(), String> {
    write_json(
        &crate::app_paths::app_data_dir(app)?.join("antigravity-accounts.json"),
        data,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    fn credentials(email: &str) -> Credentials {
        super::super::credentials::decode(format!(r#"{{"token":{{"access_token":"secret","refresh_token":"refresh","token_type":"Bearer","expiry":"2030-01-01T00:00:00Z"}},"auth_method":"consumer","id_token_email":"{email}"}}"#).as_bytes()).unwrap()
    }
    #[test]
    fn reauthorization_keeps_id_label_and_selection_without_exposing_tokens() {
        let mut data = Store::default();
        let id = data.upsert(credentials("a@example.com"), Some("Work".into()));
        data.current_id = Some(id.clone());
        assert_eq!(data.upsert(credentials("A@example.com"), None), id);
        data.upsert(credentials("b@example.com"), None);
        let summary = data.summary().unwrap();
        assert_eq!(summary["accounts"].as_array().unwrap().len(), 2);
        assert_eq!(summary["accounts"][0]["label"], "Work");
        assert_eq!(summary["accounts"][0]["isCurrent"], true);
        let json = summary.to_string();
        assert!(!json.contains("secret"));
        assert!(!json.contains("refresh_token"));
    }

    #[test]
    fn cached_account_summary_exposes_only_gemini_quotas() {
        let mut data = Store::default();
        data.upsert(credentials("a@example.com"), None);
        data.accounts[0].quota = Some(serde_json::from_value(serde_json::json!({
            "updatedAt": 1, "groups": [
                {"name":"Gemini Models", "windows":[{"label":"5h", "remainingPercent":72,"resetAt":null}]},
                {"name":"Claude / GPT", "windows":[{"label":"5h", "remainingPercent":63,"resetAt":null}]}
            ]
        })).unwrap());
        let summary = data.summary().unwrap();
        let groups = summary["accounts"][0]["quota"]["groups"]
            .as_array()
            .unwrap();
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0]["name"], "Gemini Models");
        assert_eq!(data.accounts[0].quota.as_ref().unwrap().groups.len(), 2);
    }
}
