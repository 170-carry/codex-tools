use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Token {
    pub access_token: String,
    pub refresh_token: String,
    pub token_type: String,
    pub expiry: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Credentials {
    pub token: Token,
    pub auth_method: String,
    #[serde(default)]
    pub id_token_email: String,
}

impl Credentials {
    pub fn expires_at(&self) -> Result<i64, String> {
        chrono::DateTime::parse_from_rfc3339(&self.token.expiry)
            .map(|date| date.timestamp())
            .map_err(|e| format!("Antigravity 登录有效期无法解析: {e}"))
    }
}

pub fn decode(data: &[u8]) -> Result<Credentials, String> {
    use base64::{engine::general_purpose::STANDARD, Engine};
    let text = std::str::from_utf8(data).map_err(|e| e.to_string())?.trim();
    let decoded;
    let bytes = if let Some(encoded) = text.strip_prefix("go-keyring-base64:") {
        decoded = STANDARD.decode(encoded).map_err(|e| e.to_string())?;
        decoded.as_slice()
    } else {
        text.as_bytes()
    };
    serde_json::from_slice(bytes).map_err(|e| format!("Antigravity 登录格式无法解析: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::{engine::general_purpose::STANDARD, Engine};

    pub fn sample(email: &str) -> Credentials {
        Credentials {
            token: Token {
                access_token: "synthetic-access".into(),
                refresh_token: format!("synthetic-{email}"),
                token_type: "Bearer".into(),
                expiry: "2030-01-01T00:00:00Z".into(),
            },
            auth_method: "consumer".into(),
            id_token_email: email.into(),
        }
    }

    #[test]
    fn reads_native_json_and_macos_go_keyring() {
        let original = sample("test@example.com");
        let bytes = serde_json::to_vec(&original).unwrap();
        let macos = format!("go-keyring-base64:{}", STANDARD.encode(&bytes));
        for input in [&bytes[..], macos.as_bytes()] {
            let result = decode(input).unwrap();
            assert_eq!(result.id_token_email, "test@example.com");
            assert_eq!(result.token.refresh_token, original.token.refresh_token);
            assert_eq!(result.expires_at().unwrap(), 1893456000);
        }
    }
}
