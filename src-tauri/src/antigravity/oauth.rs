use super::credentials::{Credentials, Token};
use axum::{extract::Query, http::StatusCode, response::Html, routing::get, Router};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{collections::HashMap, time::Duration};
use tokio::sync::watch;

const CLIENT_ID: &str = "1071006060591-tmhssin2h21lcre235vtolojh4g403ep.apps.googleusercontent.com";
const TOKEN_URL: &str = "https://oauth2.googleapis.com/token";
const SCOPES: &str = "openid https://www.googleapis.com/auth/cloud-platform https://www.googleapis.com/auth/userinfo.email https://www.googleapis.com/auth/userinfo.profile https://www.googleapis.com/auth/cclog https://www.googleapis.com/auth/experimentsandconfigs https://www.googleapis.com/auth/aicode";

#[derive(Clone)]
pub struct PendingLogin {
    pub id: String,
    redirect_uri: String,
    verifier: String,
    result: watch::Receiver<Option<Result<String, String>>>,
    sender: watch::Sender<Option<Result<String, String>>>,
    shutdown: watch::Sender<bool>,
}

impl PendingLogin {
    pub fn cancel(&self) {
        let _ = self.sender.send(Some(Err("Antigravity 授权已取消".into())));
        let _ = self.shutdown.send(true);
    }

    pub async fn complete(&mut self, client: &reqwest::Client) -> Result<Credentials, String> {
        let result = tokio::time::timeout(Duration::from_secs(600), async {
            loop {
                if let Some(result) = self.result.borrow().clone() {
                    break result;
                }
                self.result
                    .changed()
                    .await
                    .map_err(|_| "Antigravity 授权已结束")?;
            }
        })
        .await
        .map_err(|_| "Antigravity 授权超时，请重新授权")?;
        let _ = self.shutdown.send(true);
        let code = result?;
        let token = request_token(
            client,
            &[
                ("grant_type", "authorization_code"),
                ("code", &code),
                ("redirect_uri", &self.redirect_uri),
                ("code_verifier", &self.verifier),
            ],
        )
        .await?;
        let email = user_email(client, &token.access_token).await?;
        token.credentials(email, None)
    }
}

fn callback(params: &HashMap<String, String>, state: &str) -> Result<String, String> {
    if params.get("state").map(String::as_str) != Some(state) {
        return Err("Antigravity 授权 state 不匹配".into());
    }
    if params.contains_key("error") {
        return Err("Google 未完成授权，请重新登录".into());
    }
    params
        .get("code")
        .filter(|s| !s.is_empty())
        .cloned()
        .ok_or_else(|| "Google 回调缺少授权码".into())
}

fn auth_url(redirect_uri: &str, state: &str, verifier: &str) -> String {
    let mut url = reqwest::Url::parse("https://accounts.google.com/o/oauth2/v2/auth").unwrap();
    url.query_pairs_mut()
        .append_pair("client_id", CLIENT_ID)
        .append_pair("redirect_uri", redirect_uri)
        .append_pair("response_type", "code")
        .append_pair("scope", SCOPES)
        .append_pair("access_type", "offline")
        .append_pair("prompt", "consent select_account")
        .append_pair("state", state)
        .append_pair(
            "code_challenge",
            &URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes())),
        )
        .append_pair("code_challenge_method", "S256");
    url.into()
}

pub async fn prepare() -> Result<(PendingLogin, String), String> {
    super::client_secret::candidates().await?;
    prepare_callback().await
}

async fn prepare_callback() -> Result<(PendingLogin, String), String> {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .map_err(|e| e.to_string())?;
    let redirect_uri = format!(
        "http://localhost:{}/auth/callback",
        listener.local_addr().map_err(|e| e.to_string())?.port()
    );
    let id = uuid::Uuid::new_v4().to_string();
    let verifier = format!(
        "{}{}",
        uuid::Uuid::new_v4().simple(),
        uuid::Uuid::new_v4().simple()
    );
    let url = auth_url(&redirect_uri, &id, &verifier);
    let (sender, result) = watch::channel(None);
    let callback_sender = sender.clone();
    let callback_state = id.clone();
    let router = Router::new().route("/auth/callback", get(move |Query(params): Query<HashMap<String, String>>| {
        let sender = callback_sender.clone();
        let state = callback_state.clone();
        async move {
            match callback(&params, &state) {
                Ok(code) => {
                    let _ = sender.send(Some(Ok(code)));
                    (StatusCode::OK, Html("<!doctype html><meta charset=utf-8><title>Antigravity</title><p>授权已收到，请返回 Codex Tools。You can return to Codex Tools.</p>"))
                }
                Err(_) if params.get("state") != Some(&state) => (StatusCode::BAD_REQUEST, Html("Invalid OAuth state.")),
                Err(error) => {
                    let _ = sender.send(Some(Err(error)));
                    (StatusCode::BAD_REQUEST, Html("Authorization was not completed. Return to Codex Tools and try again."))
                }
            }
        }
    }));
    let (shutdown, mut stopping) = watch::channel(false);
    tokio::spawn(async move {
        let _ = axum::serve(listener, router)
            .with_graceful_shutdown(async move {
                let _ = stopping.changed().await;
            })
            .await;
    });
    Ok((
        PendingLogin {
            id,
            redirect_uri,
            verifier,
            result,
            sender,
            shutdown,
        },
        url,
    ))
}

#[derive(Deserialize)]
struct TokenResponse {
    access_token: String,
    refresh_token: Option<String>,
    expires_in: i64,
    token_type: String,
}

impl TokenResponse {
    fn credentials(
        self,
        email: String,
        previous: Option<&Credentials>,
    ) -> Result<Credentials, String> {
        Ok(Credentials {
            token: Token {
                access_token: self.access_token,
                refresh_token: self
                    .refresh_token
                    .or_else(|| previous.map(|p| p.token.refresh_token.clone()))
                    .ok_or("Google 未返回 refresh_token，请重新授权并同意离线访问")?,
                token_type: self.token_type,
                expiry: (chrono::Utc::now() + chrono::Duration::seconds(self.expires_in))
                    .to_rfc3339(),
            },
            auth_method: "consumer".into(),
            id_token_email: email,
        })
    }
}

async fn request_token(
    client: &reqwest::Client,
    params: &[(&str, &str)],
) -> Result<TokenResponse, String> {
    let mut response = None;
    for secret in super::client_secret::candidates().await? {
        let mut fields = vec![("client_id", CLIENT_ID), ("client_secret", secret.as_str())];
        fields.extend_from_slice(params);
        let attempt = client
            .post(TOKEN_URL)
            .form(&fields)
            .send()
            .await
            .map_err(|e| e.to_string())?;
        if attempt.status() != StatusCode::UNAUTHORIZED {
            if attempt.status().is_success() {
                super::client_secret::confirm(&secret);
            }
            response = Some(attempt);
            break;
        }
    }
    let response =
        response.ok_or("当前安装的 Antigravity 登录配置无法使用，请更新 Antigravity 后重试")?;
    if !response.status().is_success() {
        return Err(format!(
            "Antigravity 授权请求失败（HTTP {}），请重新授权",
            response.status().as_u16()
        ));
    }
    response
        .json()
        .await
        .map_err(|e| format!("Google 登录响应无法解析: {e}"))
}

pub async fn user_email(client: &reqwest::Client, token: &str) -> Result<String, String> {
    #[derive(Deserialize)]
    struct Profile {
        email: String,
    }
    let response = client
        .get("https://www.googleapis.com/oauth2/v2/userinfo")
        .bearer_auth(token)
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if !response.status().is_success() {
        return Err(format!(
            "读取 Google 账号失败（HTTP {}）",
            response.status().as_u16()
        ));
    }
    response
        .json::<Profile>()
        .await
        .map(|p| p.email)
        .map_err(|e| e.to_string())
}

pub async fn refresh(
    client: &reqwest::Client,
    credentials: &Credentials,
) -> Result<Credentials, String> {
    request_token(
        client,
        &[
            ("grant_type", "refresh_token"),
            ("refresh_token", &credentials.token.refresh_token),
        ],
    )
    .await?
    .credentials(credentials.id_token_email.clone(), Some(credentials))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn oauth_binds_pkce_state_offline_access_and_native_scopes() {
        let url = reqwest::Url::parse(&auth_url(
            "http://localhost:4567/auth/callback",
            "state",
            "verifier",
        ))
        .unwrap();
        let params: HashMap<_, _> = url.query_pairs().into_owned().collect();
        assert_eq!(
            params["code_challenge"],
            URL_SAFE_NO_PAD.encode(Sha256::digest(b"verifier"))
        );
        assert_eq!(params["access_type"], "offline");
        assert!(params["scope"]
            .split_whitespace()
            .any(|s| s == "https://www.googleapis.com/auth/aicode"));
        assert!(callback(
            &HashMap::from([
                ("state".into(), "wrong".into()),
                ("code".into(), "test".into())
            ]),
            "state"
        )
        .is_err());
    }
    #[tokio::test]
    async fn local_callback_rejects_other_sessions_and_cancel_releases_port() {
        let (mut pending, _) = prepare_callback().await.unwrap();
        let client = reqwest::Client::builder().no_proxy().build().unwrap();
        let response = client
            .get(&pending.redirect_uri)
            .query(&[("state", "wrong"), ("code", "test")])
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        assert!(pending.result.borrow().is_none());
        let response = client
            .get(&pending.redirect_uri)
            .query(&[("state", pending.id.as_str()), ("code", "synthetic")])
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(
            pending.result.borrow().as_ref().unwrap().as_ref().unwrap(),
            "synthetic"
        );
        pending.cancel();
        assert!(pending
            .complete(&client)
            .await
            .unwrap_err()
            .contains("取消"));
    }
}
