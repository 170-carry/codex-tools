use std::process::Stdio;
use std::time::Duration;

use tokio::process::Command;

pub(super) async fn github_token() -> Option<String> {
    if let Ok(token) = std::env::var("GH_TOKEN").or_else(|_| std::env::var("GITHUB_TOKEN")) {
        return Some(token);
    }

    let mut command = Command::from(crate::utils::new_resolved_command("gh"));
    command.args(["auth", "token", "--hostname", "github.com"]);
    token_from_command(command).await
}

pub(super) async fn token_from_command(mut command: Command) -> Option<String> {
    command
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    let output = tokio::time::timeout(Duration::from_secs(5), command.output())
        .await
        .ok()?
        .ok()?;
    if !output.status.success() {
        return None;
    }
    Some(String::from_utf8(output.stdout).ok()?.trim().to_owned())
}
