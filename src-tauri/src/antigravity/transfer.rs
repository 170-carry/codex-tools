use super::{credentials, oauth, store, AntigravityState};
use rfd::FileDialog;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::PathBuf;
use tauri::{AppHandle, State};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportAccount {
    pub label: String,
    pub credentials: credentials::Credentials,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportBundle {
    pub version: u32,
    pub accounts: Vec<ExportAccount>,
}

fn parse_entry_value(value: &Value) -> Result<(Option<String>, credentials::Credentials), String> {
    if let Some(creds_val) = value.get("credentials") {
        let creds: credentials::Credentials = serde_json::from_value(creds_val.clone())
            .map_err(|e| format!("Antigravity 凭据格式无效: {e}"))?;
        let label = value
            .get("label")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned);
        return Ok((label, creds));
    }
    let creds: credentials::Credentials = serde_json::from_value(value.clone())
        .map_err(|e| format!("Antigravity 凭据格式无效: {e}"))?;
    Ok((None, creds))
}

pub(super) fn parse_import_entries(
    raw: &str,
) -> Result<Vec<(Option<String>, credentials::Credentials)>, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("导入内容不能为空".into());
    }
    if trimmed.starts_with("go-keyring-base64:") {
        let creds = credentials::decode(trimmed.as_bytes())?;
        return Ok(vec![(None, creds)]);
    }
    let value: Value =
        serde_json::from_str(trimmed).map_err(|e| format!("Antigravity JSON 无法解析: {e}"))?;
    if let Some(accounts) = value.get("accounts").and_then(Value::as_array) {
        if accounts.is_empty() {
            return Err("导入文件中没有账号".into());
        }
        return accounts.iter().map(parse_entry_value).collect();
    }
    if let Some(items) = value.as_array() {
        if items.is_empty() {
            return Err("导入内容中没有账号".into());
        }
        return items.iter().map(parse_entry_value).collect();
    }
    Ok(vec![parse_entry_value(&value)?])
}

fn ensure_json_extension(path: PathBuf) -> PathBuf {
    if path
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("json"))
    {
        path
    } else {
        path.with_extension("json")
    }
}

fn build_export_bundle(
    data: &store::Store,
    account_id: Option<&str>,
) -> Result<(ExportBundle, String), String> {
    let selected = match account_id.map(str::trim).filter(|id| !id.is_empty()) {
        Some(id) => {
            let account = data
                .accounts
                .iter()
                .find(|a| a.id == id)
                .ok_or("Antigravity 账号不存在")?;
            vec![account]
        }
        None => data.accounts.iter().collect(),
    };
    if selected.is_empty() {
        return Err("没有可导出的 Antigravity 账号".into());
    }
    let ts = crate::utils::now_unix_seconds();
    let default_name = if selected.len() == 1 && account_id.is_some() {
        let slug: String = selected[0]
            .credentials
            .id_token_email
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                    c
                } else {
                    '-'
                }
            })
            .collect();
        format!("antigravity-{slug}-{ts}.json")
    } else {
        format!("antigravity-accounts-{ts}.json")
    };
    let bundle = ExportBundle {
        version: 1,
        accounts: selected
            .into_iter()
            .map(|a| ExportAccount {
                label: a.label.clone(),
                credentials: a.credentials.clone(),
            })
            .collect(),
    };
    Ok((bundle, default_name))
}

#[tauri::command]
pub async fn antigravity_import_accounts(
    app: AppHandle,
    state: State<'_, AntigravityState>,
    contents: Vec<String>,
    label: Option<String>,
) -> Result<Value, String> {
    if contents.is_empty() {
        return Err("请选择或粘贴要导入的 Antigravity 账号".into());
    }
    let mut parsed = Vec::new();
    for raw in &contents {
        parsed.extend(parse_import_entries(raw)?);
    }
    let custom_label = label.map(|s| s.trim().to_owned()).filter(|s| !s.is_empty());
    let single = parsed.len() == 1;

    let mut resolved = Vec::with_capacity(parsed.len());
    for (entry_label, mut creds) in parsed {
        let expires_at = creds.expires_at()?;
        if creds.id_token_email.trim().is_empty() {
            if expires_at <= crate::utils::now_unix_seconds() + 60 {
                creds = oauth::refresh(&state.client, &creds).await?;
            }
            creds.id_token_email =
                oauth::user_email(&state.client, &creds.token.access_token).await?;
        }
        let effective_label = if single {
            custom_label.clone().or(entry_label)
        } else {
            entry_label
        };
        resolved.push((effective_label, creds));
    }

    let _guard = state.operations.lock().await;
    let mut data = store::read(&app)?;
    for (entry_label, creds) in resolved {
        data.upsert(creds, entry_label);
    }
    store::save(&app, &data)?;
    data.summary()
}

#[tauri::command]
pub async fn antigravity_export_accounts(
    app: AppHandle,
    state: State<'_, AntigravityState>,
    account_id: Option<String>,
) -> Result<Option<String>, String> {
    let (bundle, default_name) = {
        let _guard = state.operations.lock().await;
        let data = store::read(&app)?;
        build_export_bundle(&data, account_id.as_deref())?
    };

    tauri::async_runtime::spawn_blocking(move || {
        let Some(selected_path) = FileDialog::new()
            .set_title("导出 Antigravity 账号")
            .add_filter("JSON", &["json"])
            .set_file_name(&default_name)
            .save_file()
        else {
            return Ok(None);
        };
        let path = ensure_json_extension(selected_path);
        store::write_json(&path, &bundle)?;
        Ok(Some(path.to_string_lossy().to_string()))
    })
    .await
    .map_err(|e| format!("导出 Antigravity 账号失败: {e}"))?
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::{engine::general_purpose::STANDARD, Engine};

    fn sample_creds(email: &str) -> credentials::Credentials {
        credentials::Credentials {
            token: credentials::Token {
                access_token: "access-token".into(),
                refresh_token: format!("refresh-{email}"),
                token_type: "Bearer".into(),
                expiry: "2030-01-01T00:00:00Z".into(),
            },
            auth_method: "consumer".into(),
            id_token_email: email.into(),
        }
    }

    #[test]
    fn round_trips_export_bundle_and_preserves_labels() {
        let mut data = store::Store::default();
        let id = data.upsert(sample_creds("a@example.com"), Some("Main".into()));
        data.upsert(sample_creds("b@example.com"), None);

        let (all_bundle, _) = build_export_bundle(&data, None).unwrap();
        assert_eq!(all_bundle.accounts.len(), 2);
        let serialized = serde_json::to_string_pretty(&all_bundle).unwrap();
        let entries = parse_import_entries(&serialized).unwrap();
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].0.as_deref(), Some("Main"));
        assert_eq!(entries[0].1.id_token_email, "a@example.com");
        assert_eq!(entries[1].1.id_token_email, "b@example.com");

        let (single_bundle, single_name) = build_export_bundle(&data, Some(&id)).unwrap();
        assert_eq!(single_bundle.accounts.len(), 1);
        assert!(single_name.starts_with("antigravity-a-example-com-"));
        assert!(single_name.ends_with(".json"));
    }

    #[test]
    fn parses_native_credentials_and_keyring_payloads() {
        let creds = sample_creds("native@example.com");
        let raw_json = serde_json::to_string(&creds).unwrap();
        let from_json = parse_import_entries(&raw_json).unwrap();
        assert_eq!(from_json.len(), 1);
        assert_eq!(from_json[0].1.id_token_email, "native@example.com");

        let keyring = format!("go-keyring-base64:{}", STANDARD.encode(raw_json.as_bytes()));
        let from_keyring = parse_import_entries(&keyring).unwrap();
        assert_eq!(from_keyring.len(), 1);
        assert_eq!(
            from_keyring[0].1.token.refresh_token,
            "refresh-native@example.com"
        );
    }
}
