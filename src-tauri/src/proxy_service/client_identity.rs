use axum::http::HeaderMap;
use semver::Version;
use serde::Deserialize;
use std::path::Path;
use std::sync::{Arc, OnceLock, RwLock};

pub(super) const BUNDLED_VERSION: &str = "0.177.4";
const SOURCE: &str = "https://registry.npmjs.org/@openai%2fcodex/latest";
const CACHE_FILE: &str = "upstream-codex-version";

#[derive(Deserialize)]
struct Release {
    version: String,
}

pub(super) struct ClientIdentity {
    pub version: String,
    pub user_agent: String,
}

impl ClientIdentity {
    fn new(version: &str) -> Self {
        Self {
            version: version.to_owned(),
            user_agent: format!("codex_cli_rs/{version}"),
        }
    }

    fn newer(&self, candidate: &str) -> Option<Self> {
        let parsed = Version::parse(candidate).ok()?;
        (parsed.pre.is_empty()
            && parsed.build.is_empty()
            && parsed > Version::parse(&self.version).unwrap())
        .then(|| Self::new(candidate))
    }

    fn cached_upgrade(&self, data_dir: &Path) -> Option<Self> {
        let version = std::fs::read_to_string(data_dir.join(CACHE_FILE)).ok()?;
        self.newer(version.trim())
    }

    async fn fetch_upgrade(
        &self,
        client: &reqwest::Client,
        source: &str,
        data_dir: &Path,
    ) -> Result<Option<Self>, String> {
        let release = client
            .get(source)
            .send()
            .await
            .and_then(reqwest::Response::error_for_status)
            .map_err(|e| e.to_string())?
            .json::<Release>()
            .await
            .map_err(|e| e.to_string())?;
        let upgrade = self.newer(&release.version);
        if let Some(next) = &upgrade {
            super::write_private_named_file_atomically(
                &data_dir.join(CACHE_FILE),
                next.version.as_bytes(),
                "Codex client version",
            )?;
        }
        Ok(upgrade)
    }

    pub(super) fn pair(&self) -> (&str, &str) {
        (&self.version, &self.user_agent)
    }

    pub(super) fn headers<'a>(
        &'a self,
        headers: &'a HeaderMap,
        uses_responses_lite: bool,
    ) -> (&'a str, &'a str) {
        if uses_responses_lite {
            return self.pair();
        }

        let version = headers
            .get("version")
            .and_then(|value| value.to_str().ok())
            .filter(|value| !value.trim().is_empty())
            .unwrap_or(&self.version);
        let user_agent = headers
            .get("user-agent")
            .and_then(|value| value.to_str().ok())
            .filter(|value| !value.trim().is_empty())
            .unwrap_or(&self.user_agent);
        (version, user_agent)
    }
}

fn active() -> &'static RwLock<Arc<ClientIdentity>> {
    static CLIENT: OnceLock<RwLock<Arc<ClientIdentity>>> = OnceLock::new();
    CLIENT.get_or_init(|| RwLock::new(Arc::new(ClientIdentity::new(BUNDLED_VERSION))))
}

pub(super) fn snapshot() -> Arc<ClientIdentity> {
    active().read().unwrap().clone()
}

pub(super) fn load_cache(data_dir: &Path) {
    if let Some(next) = snapshot().cached_upgrade(data_dir) {
        *active().write().unwrap() = Arc::new(next);
    }
}

pub(super) async fn refresh(client: &reqwest::Client, data_dir: &Path) -> Result<(), String> {
    if let Some(next) = snapshot().fetch_upgrade(client, SOURCE, data_dir).await? {
        *active().write().unwrap() = Arc::new(next);
    }
    Ok(())
}

#[cfg(test)]
#[path = "client_identity_tests.rs"]
mod tests;
