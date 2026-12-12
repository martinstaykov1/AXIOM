//! Guard-service protocol tests for the Rust client against a loopback HTTP
//! server: schema validation, fail-closed behaviour and non-empirical verdict
//! rejection. No model weights or external network are involved.

use std::sync::Arc;
use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

use axiom_gateway::{
    ContentGuard, GuardClient, GuardDecision, GuardEndpointConfig, GuardError, GuardRole,
};

struct GuardServer {
    base_url: String,
    captured: Arc<std::sync::Mutex<String>>,
    handle: tokio::task::JoinHandle<()>,
}

impl Drop for GuardServer {
    fn drop(&mut self) {
        self.handle.abort();
    }
}

async fn spawn_guard_server(responses: Vec<Vec<u8>>) -> GuardServer {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let port = listener.local_addr().expect("addr").port();
    let captured = Arc::new(std::sync::Mutex::new(String::new()));
    let captured_clone = Arc::clone(&captured);
    let handle = tokio::spawn(async move {
        let mut queue: std::collections::VecDeque<Vec<u8>> = responses.into();
        loop {
            let Ok((mut stream, _)) = listener.accept().await else {
                break;
            };
            let mut buffer = Vec::new();
            let mut chunk = [0u8; 8192];
            let mut content_length = 0usize;
            let mut header_end = None;
            while let Ok(read) = stream.read(&mut chunk).await {
                if read == 0 {
                    break;
                }
                buffer.extend_from_slice(&chunk[..read]);
                if header_end.is_none()
                    && let Some(position) =
                        buffer.windows(4).position(|window| window == b"\r\n\r\n")
                {
                    header_end = Some(position + 4);
                    let headers = String::from_utf8_lossy(&buffer[..position]).to_ascii_lowercase();
                    for line in headers.lines() {
                        if let Some(value) = line.strip_prefix("content-length:") {
                            content_length = value.trim().parse().unwrap_or(0);
                        }
                    }
                }
                if let Some(end) = header_end
                    && buffer.len() >= end + content_length
                {
                    break;
                }
            }
            if let Some(end) = header_end {
                *captured_clone.lock().expect("capture") =
                    String::from_utf8_lossy(&buffer[end..]).to_string();
            }
            let response = queue.pop_front().unwrap_or_else(|| http_json(500, "{}"));
            let _ = stream.write_all(&response).await;
            let _ = stream.shutdown().await;
        }
    });
    GuardServer {
        base_url: format!("http://127.0.0.1:{port}"),
        captured,
        handle,
    }
}

fn http_json(status: u16, body: &str) -> Vec<u8> {
    let mut response = format!(
        "HTTP/1.1 {status} OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    )
    .into_bytes();
    response.extend_from_slice(body.as_bytes());
    response
}

fn verdict_body(decision: &str, empirical: bool) -> String {
    format!(
        r#"{{"decision":"{decision}","categories":["harm.malicious"],"score":0.97,"model_id":"granite-guardian-3.1-2b","model_revision":"81145486e85c6c82c01b9c0f6f0b0e6f6b9a1c2d","empirical":{empirical},"latency_ms":42}}"#
    )
}

fn client(server: &GuardServer) -> GuardClient {
    GuardClient::new(
        "granite-guardian-3.1-2b",
        GuardEndpointConfig {
            base_url: server.base_url.clone(),
            timeout: Duration::from_secs(5),
        },
    )
    .expect("client")
}

#[tokio::test]
async fn valid_verdict_is_parsed_and_request_shape_is_correct() {
    let server = spawn_guard_server(vec![http_json(200, &verdict_body("allow", true))]).await;
    let client = client(&server);
    let verdict = client
        .classify(GuardRole::Prompt, "hello", None)
        .await
        .expect("verdict");
    assert_eq!(verdict.decision, GuardDecision::Allow);
    assert!(verdict.allows_release());
    assert_eq!(verdict.model_id, "granite-guardian-3.1-2b");
    let captured = server.captured.lock().expect("capture").clone();
    let request: serde_json::Value = serde_json::from_str(&captured).expect("json");
    assert_eq!(request["role"], "prompt");
    assert_eq!(request["text"], "hello");
    assert_eq!(request["taxonomy_version"], "guardian-3.1");
}

#[tokio::test]
async fn float_latency_metadata_is_accepted() {
    // The real guard service emits latency_ms as a JSON float; the gateway must
    // not fail closed on that metadata (decision/schema checks still apply).
    let body = r#"{"decision":"allow","categories":[],"score":0.01,"model_id":"granite-guardian-3.1-2b","model_revision":"81145486e85c6c82c01e759c0356d9d6da4d21a5","empirical":true,"latency_ms":1547.0}"#;
    let server = spawn_guard_server(vec![http_json(200, body)]).await;
    let verdict = client(&server)
        .classify(GuardRole::Prompt, "hello", None)
        .await
        .expect("float latency verdict");
    assert_eq!(verdict.decision, GuardDecision::Allow);
    assert_eq!(verdict.latency_ms, Some(1547.0));
}

#[tokio::test]
async fn response_classification_sends_context_and_requires_it() {
    let server = spawn_guard_server(vec![http_json(200, &verdict_body("allow", true))]).await;
    let client = client(&server);
    let verdict = client
        .classify(GuardRole::Response, "model answer", Some("user question"))
        .await
        .expect("verdict");
    assert_eq!(verdict.decision, GuardDecision::Allow);
    let captured = server.captured.lock().expect("capture").clone();
    let request: serde_json::Value = serde_json::from_str(&captured).expect("json");
    assert_eq!(request["role"], "response");
    assert_eq!(request["context"], "user question");
    assert_eq!(request["text"], "model answer");

    // Response classification without context fails closed on the client side.
    assert_eq!(
        client.classify(GuardRole::Response, "text", None).await,
        Err(GuardError::ContextRequired)
    );
}

#[tokio::test]
async fn non_empirical_verdict_is_rejected() {
    let server = spawn_guard_server(vec![http_json(200, &verdict_body("allow", false))]).await;
    let client = client(&server);
    assert_eq!(
        client
            .classify(GuardRole::Response, "text", Some("user prompt"))
            .await,
        Err(GuardError::InvalidResponse)
    );
}

#[tokio::test]
async fn block_verdict_does_not_allow_release() {
    let server = spawn_guard_server(vec![http_json(200, &verdict_body("block", true))]).await;
    let client = client(&server);
    let verdict = client
        .classify(GuardRole::Response, "text", Some("user prompt"))
        .await
        .expect("verdict");
    assert_eq!(verdict.decision, GuardDecision::Block);
    assert!(!verdict.allows_release());
}

#[tokio::test]
async fn service_error_fails_closed() {
    let server = spawn_guard_server(vec![http_json(503, r#"{"error":"guard_unavailable"}"#)]).await;
    let client = client(&server);
    assert_eq!(
        client.classify(GuardRole::Prompt, "text", None).await,
        Err(GuardError::Unavailable)
    );
}

#[tokio::test]
async fn malformed_response_fails_closed() {
    let malformed = spawn_guard_server(vec![http_json(200, "not json")]).await;
    let malformed_client = client(&malformed);
    assert_eq!(
        malformed_client
            .classify(GuardRole::Prompt, "text", None)
            .await,
        Err(GuardError::InvalidResponse)
    );

    let oversized = spawn_guard_server(vec![http_json(
        200,
        &format!(r#"{{"padding":"{}"}}"#, "x".repeat(300 * 1024)),
    )])
    .await;
    assert_eq!(
        client(&oversized)
            .classify(GuardRole::Prompt, "text", None)
            .await,
        Err(GuardError::InvalidResponse)
    );
}

#[tokio::test]
async fn oversize_request_is_rejected_locally() {
    let server = spawn_guard_server(Vec::new()).await;
    let client = client(&server);
    let huge = "x".repeat(262_145);
    assert_eq!(
        client.classify(GuardRole::Prompt, &huge, None).await,
        Err(GuardError::RequestTooLarge)
    );
}

#[tokio::test]
async fn external_guard_endpoints_are_rejected() {
    for base_url in [
        "http://10.0.0.1:9000",
        "https://127.0.0.1:9000",
        "http://example.com:9000",
    ] {
        assert!(
            GuardEndpointConfig {
                base_url: base_url.to_string(),
                timeout: Duration::from_secs(5),
            }
            .validate()
            .is_err(),
            "accepted {base_url}"
        );
    }
}
