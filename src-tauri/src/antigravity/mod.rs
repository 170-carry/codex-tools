mod client_secret;
mod commands;
mod credentials;
mod desktop;
mod keychain;
mod native_status;
mod oauth;
mod quota;
mod quota_commands;
mod store;
pub(crate) mod warmup;
mod token_usage;
mod transfer;

pub use commands::*;
pub use quota_commands::*;
pub use token_usage::*;
pub use transfer::*;
use tokio::sync::Mutex;

pub struct AntigravityState {
    operations: Mutex<()>,
    pending: Mutex<Option<oauth::PendingLogin>>,
    client: reqwest::Client,
}

impl Default for AntigravityState {
    fn default() -> Self {
        Self {
            operations: Mutex::new(()),
            pending: Mutex::new(None),
            client: reqwest::Client::builder()
                .timeout(std::time::Duration::from_secs(30))
                .build()
                .expect("HTTP client"),
        }
    }
}
