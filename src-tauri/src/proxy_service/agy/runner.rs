use std::{
    path::{Path, PathBuf},
    process::Stdio,
    time::Duration,
};

use serde_json::{json, Value};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader, Lines},
    process::{Child, ChildStdin, ChildStdout, Command},
    time::{timeout_at, Instant},
};

pub(in crate::proxy_service) fn executable() -> Option<PathBuf> {
    let path = crate::utils::find_command_path("agy");
    #[cfg(target_os = "windows")]
    let path = path.or_else(|| {
        let candidate = PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("agy/bin/agy.exe");
        crate::utils::is_executable_file(&candidate).then_some(candidate)
    });
    path
}

pub(super) struct Turn {
    child: Child,
    stdin: ChildStdin,
    lines: Lines<BufReader<ChildStdout>>,
    deadline: Instant,
}

impl Turn {
    pub(super) async fn start(
        binary: &Path,
        cwd: &Path,
        model: Option<&str>,
        prompt: &str,
        compact: bool,
    ) -> Result<Self, String> {
        let mut command = Command::from(crate::utils::new_background_command(binary));
        command
            .args([
                "--input-format",
                "stream-json",
                "--output-format",
                "stream-json",
                "--disable-slash-commands",
            ])
            .current_dir(cwd)
            .env_remove("GEMINI_API_KEY")
            .env_remove("GOOGLE_API_KEY")
            .env_remove("GOOGLE_GEMINI_BASE_URL")
            .env_remove("AGY_ADC_AUTH")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true);
        if let Some(model) = model {
            command.args(["--model", model]);
        }
        if compact {
            command.args(["--mode", "plan"]);
        }
        let mut child = command
            .spawn()
            .map_err(|error| format!("Could not start Antigravity CLI: {error}"))?;
        let stdout = child.stdout.take().expect("piped agy stdout");
        let stdin = child.stdin.take().expect("piped agy stdin");
        let deadline = Instant::now() + Duration::from_secs(600);
        let mut turn = Self {
            child,
            stdin,
            lines: BufReader::new(stdout).lines(),
            deadline,
        };
        let input = json!({"event":"user","message":{"role":"user","content":prompt}});
        timeout_at(
            deadline,
            turn.stdin.write_all(format!("{input}\n").as_bytes()),
        )
        .await
        .map_err(|_| "Antigravity timed out sending input.".to_owned())?
        .map_err(|error| format!("Could not send input to Antigravity: {error}"))?;
        Ok(turn)
    }

    pub(super) async fn next(&mut self) -> Result<Value, String> {
        loop {
            let line = timeout_at(self.deadline, self.lines.next_line())
                .await
                .map_err(|_| "Antigravity did not finish before the request timeout.".to_owned())?
                .map_err(|error| format!("Could not read Antigravity output: {error}"))?;
            let Some(line) = line else {
                let status = self
                    .child
                    .try_wait()
                    .ok()
                    .flatten()
                    .map(|status| format!(" ({status})"))
                    .unwrap_or_default();
                return Err(format!("Antigravity exited before returning a result{status}. Check the agy sign-in and model availability."));
            };
            if let Ok(value) = serde_json::from_str(&line) {
                return Ok(value);
            }
        }
    }
}

#[cfg(feature = "desktop")]
pub(crate) async fn warmup(cwd: &Path) -> Result<(), String> {
    let binary = executable().ok_or("agy CLI not found")?;
    std::fs::create_dir_all(cwd).map_err(|error| error.to_string())?;
    send_warmup(&binary, cwd).await
}

#[cfg(feature = "desktop")]
async fn send_warmup(binary: &Path, cwd: &Path) -> Result<(), String> {
    let mut turn = Turn::start(binary, cwd, None, "Reply only OK. Do not use tools.", true).await?;
    loop {
        let event = turn.next().await?;
        if event["event"] == "result" {
            return if event["result"]["status"] == "SUCCESS" {
                Ok(())
            } else {
                Err("agy did not complete the warm-up request".into())
            };
        }
    }
}

#[cfg(all(test, unix, feature = "desktop"))]
#[tokio::test]
async fn warmup_uses_cli_login_and_requires_a_successful_turn() {
    use std::os::unix::fs::PermissionsExt;
    let cwd = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
    std::fs::create_dir(&cwd).unwrap();
    let binary = cwd.join("agy");
    std::fs::write(
        &binary,
        r#"#!/bin/sh
set -eu
test -z "${GEMINI_API_KEY-}${GOOGLE_API_KEY-}${AGY_ADC_AUTH-}"
case "$*" in *"--mode plan"*) ;; *) exit 2 ;; esac
case "$*" in *"--model"*|*"--dangerously-skip-permissions"*) exit 3 ;; esac
read -r prompt
case "$prompt" in *"Reply only OK"*) ;; *) exit 4 ;; esac
printf '{"event":"result","result":{"status":"%s"}}\n' "$(cat status)"
"#,
    )
    .unwrap();
    std::fs::set_permissions(&binary, std::fs::Permissions::from_mode(0o700)).unwrap();
    for status in ["SUCCESS", "ERROR"] {
        std::fs::write(cwd.join("status"), status).unwrap();
        assert_eq!(
            send_warmup(&binary, &cwd).await.is_ok(),
            status == "SUCCESS"
        );
    }
    std::fs::remove_dir_all(cwd).unwrap();
}
