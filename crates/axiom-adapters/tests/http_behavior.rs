//! HTTP behaviour tests for the local llama.cpp-compatible adapter.
//!
//! A minimal loopback HTTP/1.1 server stands in for llama-server. These tests
//! verify request forwarding, redirect refusal, bounded responses and status
//! mapping without any external network access or credentials.

use std::collections::VecDeque;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use axiom_adapters::{
    AdapterConfig, AdapterError, ChatMessage, ChatRole, ModelAdapter, ModelRequest,
    OpenAiCompatibleAdapter,
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

struct TestServer {
    base_url: String,
    requests: Arc<AtomicUsize>,
    last_body: Arc<Mutex<Vec<u8>>>,
    handle: tokio::task::JoinHandle<()>,
}

impl Drop for TestServer {
    fn drop(&mut self) {
        self.handle.abort();
    }
}

async fn spawn_server(responses: Vec<Vec<u8>>) -> TestServer {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr: SocketAddr = listener.local_addr().expect("addr");
    let requests = Arc::new(AtomicUsize::new(0));
    let last_body = Arc::new(Mutex::new(Vec::new()));
    let requests_clone = Arc::clone(&requests);
    let body_clone = Arc::clone(&last_body);
    let handle = tokio::spawn(async move {
        let mut queue: VecDeque<Vec<u8>> = responses.into();
        loop {
            let Ok((mut stream, _)) = listener.accept().await else {
                break;
            };
            requests_clone.fetch_add(1, Ordering::SeqCst);
            // Read headers then body (enough for tests).
            let mut buffer = Vec::new();
            let mut chunk = [0u8; 4096];
            let mut content_length = 0usize;
            let mut header_end = None;
            while let Ok(read) = stream.read(&mut chunk).await {
                if read == 0 {
                    break;
                }
                buffer.extend_from_slice(&chunk[..read]);
                if header_end.is_none()
                    && let Some(position) = find_subslice(&buffer, b"\r\n\r\n")
                {
                    header_end = Some(position + 4);
                    let headers = String::from_utf8_lossy(&buffer[..position]);
                    for line in headers.lines() {
                        if let Some(value) =
                            line.to_ascii_lowercase().strip_prefix("content-length:")
                        {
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
                *body_clone.lock().expect("body lock") = buffer[end..].to_vec();
            }
            let response = queue
                .pop_front()
                .unwrap_or_else(|| http_response(500, "text/plain", b"no scripted response"));
            let _ = stream.write_all(&response).await;
            let _ = stream.shutdown().await;
        }
    });
    TestServer {
        base_url: format!("http://127.0.0.1:{}/v1", addr.port()),
        requests,
        last_body,
        handle,
    }
}

fn find_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

fn http_response(status: u16, content_type: &str, body: &[u8]) -> Vec<u8> {
    let reason = match status {
        200 => "OK",
        302 => "Found",
        500 => "Internal Server Error",
        _ => "Status",
    };
    let mut response = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n",
        body.len()
    )
    .into_bytes();
    if status == 302 {
        response.extend_from_slice(b"Location: http://127.0.0.1:1/evil\r\n");
    }
    response.extend_from_slice(b"\r\n");
    response.extend_from_slice(body);
    response
}

fn request() -> ModelRequest {
    ModelRequest {
        messages: vec![ChatMessage::new(ChatRole::User, "ping").expect("valid")],
        max_tokens: 8,
        temperature: None,
    }
}

fn local_adapter(server: &TestServer) -> OpenAiCompatibleAdapter {
    let config = AdapterConfig::local_loopback("llama-local", "qwen-test", server.base_url.clone())
        .expect("local config");
    OpenAiCompatibleAdapter::llama_cpp_local(config).expect("local adapter")
}

#[tokio::test]
async fn local_completion_is_forwarded_and_parsed() {
    let server = spawn_server(vec![http_response(
        200,
        "application/json",
        br#"{"model":"qwen-test","choices":[{"message":{"content":"pong"},"finish_reason":"stop"}],"usage":{"prompt_tokens":1,"completion_tokens":1}}"#,
    )])
    .await;
    let adapter = local_adapter(&server);
    let response = adapter.complete(request()).await.expect("complete");
    assert_eq!(response.text.as_str(), "pong");
    assert_eq!(adapter.id(), "llama-local");
    assert_eq!(server.requests.load(Ordering::SeqCst), 1);
    let body = server.last_body.lock().expect("body").clone();
    let value: serde_json::Value = serde_json::from_slice(&body).expect("json body");
    assert_eq!(value["model"], "qwen-test");
    assert_eq!(value["messages"][0]["content"], "ping");
    assert_eq!(value["stream"], false);
}

#[tokio::test]
async fn redirect_is_not_followed() {
    let server = spawn_server(vec![http_response(302, "text/plain", b"moved")]).await;
    let adapter = local_adapter(&server);
    let error = adapter
        .complete(request())
        .await
        .expect_err("must not follow");
    assert_eq!(error, AdapterError::UpstreamStatus(302));
    assert_eq!(
        server.requests.load(Ordering::SeqCst),
        1,
        "adapter must not follow the redirect"
    );
}

#[tokio::test]
async fn oversized_response_is_rejected_before_reading() {
    let mut response = b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 10485760\r\nConnection: close\r\n\r\n".to_vec();
    response.extend_from_slice(b"{}");
    let server = spawn_server(vec![response]).await;
    let config = AdapterConfig {
        max_response_bytes: 1024,
        ..AdapterConfig::local_loopback("llama-local", "qwen", server.base_url.clone())
            .expect("config")
    };
    let adapter = OpenAiCompatibleAdapter::llama_cpp_local(config).expect("adapter");
    assert_eq!(
        adapter.complete(request()).await.expect_err("too large"),
        AdapterError::ResponseTooLarge
    );
}

#[tokio::test]
async fn upstream_error_status_is_mapped_without_payload() {
    let server = spawn_server(vec![http_response(
        500,
        "text/plain",
        b"secret internal provider detail",
    )])
    .await;
    let adapter = local_adapter(&server);
    assert_eq!(
        adapter.complete(request()).await.expect_err("status"),
        AdapterError::UpstreamStatus(500)
    );
}

#[tokio::test]
async fn invalid_upstream_schema_is_rejected() {
    let server = spawn_server(vec![http_response(
        200,
        "application/json",
        br#"{"unexpected":"shape"}"#,
    )])
    .await;
    let adapter = local_adapter(&server);
    assert!(matches!(
        adapter.complete(request()).await,
        Err(AdapterError::InvalidResponse(_))
    ));
}
