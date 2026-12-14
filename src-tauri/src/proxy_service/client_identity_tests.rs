use super::*;
use axum::{routing::get, Json, Router};
use serde_json::json;

#[test]
fn only_newer_stable_versions_change_the_client() {
    let current = ClientIdentity::new("0.99.9");
    for value in ["0.98.0", "0.99.9", "0.100.0-alpha.1", "latest"] {
        assert!(current.newer(value).is_none(), "{value}");
    }
    let next = current.newer("0.100.0").unwrap();
    assert_eq!(next.pair(), ("0.100.0", "codex_cli_rs/0.100.0"));
}

#[tokio::test]
async fn stable_release_updates_both_headers_and_survives_offline_restart() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/latest", listener.local_addr().unwrap());
    let app = Router::new().route(
        "/latest",
        get(|| async { Json(json!({"name":"@openai/codex", "version":"0.178.1"})) }),
    );
    let server = tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    let path = std::env::temp_dir().join(format!("codex-version-{}", uuid::Uuid::new_v4()));
    let client = reqwest::Client::builder()
        .no_proxy()
        .pool_max_idle_per_host(0)
        .build()
        .unwrap();
    let initial = ClientIdentity::new("0.177.4");
    let next = initial
        .fetch_upgrade(&client, &url, &path)
        .await
        .unwrap()
        .unwrap();
    let mut headers = HeaderMap::new();
    headers.insert("version", "0.169.0".parse().unwrap());
    headers.insert("user-agent", "old-client".parse().unwrap());
    let expected = ("0.178.1", "codex_cli_rs/0.178.1");
    assert_eq!(next.headers(&headers, true), expected);
    assert_eq!(next.headers(&HeaderMap::new(), false), expected);
    assert_eq!(next.headers(&headers, false), ("0.169.0", "old-client"));
    assert!(next
        .fetch_upgrade(&client, &url, &path)
        .await
        .unwrap()
        .is_none());
    server.abort();
    let _ = server.await;
    assert!(next.fetch_upgrade(&client, &url, &path).await.is_err());
    assert_eq!(initial.cached_upgrade(&path).unwrap().pair(), expected);
    assert!(ClientIdentity::new("0.180.0")
        .cached_upgrade(&path)
        .is_none());
    std::fs::remove_dir_all(path).unwrap();
}
