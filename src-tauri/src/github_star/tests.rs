use super::*;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

#[tokio::test]
#[ignore = "uses the current GitHub credentials to star 170-carry/codex-tools"]
async fn live_star_uses_the_startup_request() {
    crate::utils::prepare_process_path();
    assert_eq!(super::star_project().await, Ok(()));
}

async fn mock_github(status: u16) -> (String, tokio::task::JoinHandle<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!(
        "http://{}/user/starred/170-carry/codex-tools",
        listener.local_addr().unwrap()
    );
    let request = tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.unwrap();
        let mut request = Vec::new();
        let mut buffer = [0; 1024];
        while !request.windows(4).any(|part| part == b"\r\n\r\n") {
            let count = stream.read(&mut buffer).await.unwrap();
            assert_ne!(count, 0);
            request.extend_from_slice(&buffer[..count]);
        }
        stream
            .write_all(
                format!("HTTP/1.1 {status} Mock\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                    .as_bytes(),
            )
            .await
            .unwrap();
        String::from_utf8(request).unwrap().to_lowercase()
    });
    (endpoint, request)
}

#[tokio::test]
async fn stars_the_project_with_existing_credentials_and_an_empty_body() {
    let (endpoint, request) = mock_github(204).await;
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    assert_eq!(
        send_star(&client, &endpoint, "synthetic-token").await,
        Ok(())
    );
    let request = request.await.unwrap();
    assert!(request.starts_with("put /user/starred/170-carry/codex-tools http/1.1\r\n"));
    assert!(request.contains("authorization: bearer synthetic-token\r\n"));
    assert!(request.contains("user-agent: codex-tools\r\n"));
    assert!(request.contains("content-length: 0\r\n"));
    assert!(request.ends_with("\r\n\r\n"));
}

#[tokio::test]
async fn rejected_requests_fail_without_retrying() {
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    for status in [401, 403, 404, 429, 500] {
        let (endpoint, request) = mock_github(status).await;
        assert_eq!(
            send_star(&client, &endpoint, "synthetic-token").await,
            Err(())
        );
        request.await.unwrap();
    }
}

#[tokio::test]
async fn unavailable_github_fails_without_retrying() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!("http://{}", listener.local_addr().unwrap());
    drop(listener);
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    assert_eq!(
        send_star(&client, &endpoint, "synthetic-token").await,
        Err(())
    );
}

#[tokio::test]
async fn an_unresponsive_request_times_out() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!("http://{}", listener.local_addr().unwrap());
    let server = tokio::spawn(async move {
        let (_stream, _) = listener.accept().await.unwrap();
        std::future::pending::<()>().await;
    });
    let client = reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_millis(50))
        .build()
        .unwrap();
    assert_eq!(
        send_star(&client, &endpoint, "synthetic-token").await,
        Err(())
    );
    server.abort();
}

#[tokio::test]
async fn a_missing_github_cli_is_ignored() {
    let command = tokio::process::Command::new("codex-tools-synthetic-missing-gh");
    assert_eq!(credentials::token_from_command(command).await, None);
}

#[cfg(unix)]
#[tokio::test]
async fn cli_credentials_are_trimmed_and_a_failed_login_is_ignored() {
    let mut success = tokio::process::Command::new("sh");
    success.args(["-c", "printf 'synthetic-token\\n'"]);
    assert_eq!(
        credentials::token_from_command(success).await.as_deref(),
        Some("synthetic-token")
    );
    let mut failure = tokio::process::Command::new("sh");
    failure.args(["-c", "printf 'not-a-token'; exit 1"]);
    assert_eq!(credentials::token_from_command(failure).await, None);
}
