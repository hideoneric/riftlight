//! `LiveClient` against a tiny local HTTP server.

use rl_live_client::{Error, LiveClient};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

const FIXTURE: &str = include_str!("fixtures/allgamedata.json");

/// Serves one request with the given status line and body, and returns the
/// base URL plus a handle yielding the request line.
async fn serve_once(
    status: &'static str,
    body: &'static str,
) -> (String, tokio::task::JoinHandle<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("addr");
    let handle = tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.expect("accept");
        let mut buf = vec![0u8; 4096];
        let n = socket.read(&mut buf).await.expect("read");
        let request = String::from_utf8_lossy(&buf[..n]).to_string();
        let response = format!(
            "HTTP/1.1 {status}\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
            body.len()
        );
        socket.write_all(response.as_bytes()).await.expect("write");
        socket.shutdown().await.ok();
        request.lines().next().unwrap_or_default().to_owned()
    });
    (format!("http://{addr}"), handle)
}

#[tokio::test]
async fn parses_game_data() {
    let (base, server) = serve_once("200 OK", FIXTURE).await;
    let client = LiveClient::with_base_url(&base).expect("client");
    let data = client.all_game_data().await.expect("ok").expect("some");
    assert_eq!(data.all_players.len(), 10);
    assert_eq!(
        server.await.expect("join"),
        "GET /liveclientdata/allgamedata HTTP/1.1"
    );
}

#[tokio::test]
async fn not_found_is_none() {
    let (base, _server) = serve_once("404 Not Found", "").await;
    let client = LiveClient::with_base_url(&base).expect("client");
    assert!(client.all_game_data().await.expect("ok").is_none());
}

#[tokio::test]
async fn unavailable_is_none() {
    let (base, _server) = serve_once("503 Service Unavailable", "").await;
    let client = LiveClient::with_base_url(&base).expect("client");
    assert!(client.all_game_data().await.expect("ok").is_none());
}

#[tokio::test]
async fn error_body_is_none() {
    let body = r#"{"errorCode":"RESOURCE_NOT_FOUND","httpStatus":404,"message":"not ready"}"#;
    let (base, _server) = serve_once("200 OK", body).await;
    let client = LiveClient::with_base_url(&base).expect("client");
    assert!(client.all_game_data().await.expect("ok").is_none());
}

#[tokio::test]
async fn connection_refused_is_none() {
    // Bind to get a free port, then close it so nothing is listening.
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("addr");
    drop(listener);
    let client = LiveClient::with_base_url(&format!("http://{addr}")).expect("client");
    assert!(client.all_game_data().await.expect("ok").is_none());
}

#[tokio::test]
async fn server_error_is_err() {
    let (base, _server) = serve_once("500 Internal Server Error", "").await;
    let client = LiveClient::with_base_url(&base).expect("client");
    assert!(matches!(
        client.all_game_data().await,
        Err(Error::Status(500))
    ));
}

#[tokio::test]
async fn invalid_json_is_err() {
    let (base, _server) = serve_once("200 OK", "{not json").await;
    let client = LiveClient::with_base_url(&base).expect("client");
    assert!(matches!(client.all_game_data().await, Err(Error::Json(_))));
}

#[test]
fn only_localhost_allowed() {
    assert!(LiveClient::new().is_ok());
    assert!(matches!(
        LiveClient::with_base_url("https://example.com:2999"),
        Err(Error::HostNotAllowed(_))
    ));
    assert!(matches!(
        LiveClient::with_base_url("https://localhost:2999"),
        Err(Error::HostNotAllowed(_))
    ));
    assert!(matches!(
        LiveClient::with_base_url("not a url"),
        Err(Error::InvalidUrl { .. })
    ));
}
