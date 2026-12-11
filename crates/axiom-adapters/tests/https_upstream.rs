//! HTTPS-upstream tests for the remote OpenAI-compatible adapter.
//!
//! A synthetic TLS HTTP/1.1 server with a freshly generated private CA (`rcgen`)
//! stands in for the remote provider. These tests prove the remote adapter path
//! performs a real TLS handshake against `https://localhost` and validates the
//! server certificate chain:
//!
//! * completion succeeds only when the operator-configured private root is
//!   trusted (`AdapterConfig::extra_root_cert_pem`), and the bearer token and
//!   request body are delivered over that established TLS session;
//! * the very same server is rejected as `AdapterError::Transport` when the
//!   private root is not configured, and no HTTP request is ever sent;
//! * redirects received over TLS are not followed.
//!
//! No external network access, no real provider and no real credentials are
//! used. The self-signed CA is generated in-process for every test.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axiom_adapters::{
    AdapterConfig, AdapterError, ApiKey, ChatMessage, ChatRole, FinishReason, ModelAdapter,
    ModelDestination, ModelRequest, OpenAiCompatibleAdapter,
};
use rcgen::{
    BasicConstraints, CertificateParams, DistinguishedName, DnType, ExtendedKeyUsagePurpose, IsCa,
    Issuer, KeyPair, KeyUsagePurpose,
};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio_rustls::TlsAcceptor;

/// Minimal OpenAI-compatible chat completion returned by the synthetic server.
const CHAT_COMPLETION_JSON: &[u8] = br#"{"choices":[{"message":{"content":"tls reply"},"finish_reason":"stop"}],"model":"gpt-test","usage":{"prompt_tokens":1,"completion_tokens":1}}"#;

const TEST_API_KEY: &str = "sk-test";

/// Generate a private CA (self-signed) and a `localhost` server certificate
/// signed by it. Returns the CA certificate as PEM (what an operator would put
/// in `AdapterConfig::extra_root_cert_pem`) plus a rustls server configuration.
fn generate_tls_identity() -> (String, tokio_rustls::rustls::ServerConfig) {
    // Private CA root: a self-signed certificate with CA basic constraints.
    let mut ca_params =
        CertificateParams::new(Vec::<String>::new()).expect("empty CA SAN list is valid");
    ca_params.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
    ca_params.distinguished_name = DistinguishedName::new();
    ca_params
        .distinguished_name
        .push(DnType::CommonName, "axiom test private CA");
    ca_params.key_usages = vec![
        KeyUsagePurpose::KeyCertSign,
        KeyUsagePurpose::DigitalSignature,
        KeyUsagePurpose::CrlSign,
    ];
    let ca_key = KeyPair::generate().expect("generate private CA key");
    let ca_cert = ca_params
        .self_signed(&ca_key)
        .expect("self-sign private CA certificate");
    let issuer = Issuer::new(ca_params, ca_key);

    // Leaf certificate for the DNS name `localhost`, signed by the private CA.
    let mut leaf_params = CertificateParams::new(vec!["localhost".to_string()])
        .expect("`localhost` is a valid DNS SAN");
    leaf_params.distinguished_name = DistinguishedName::new();
    leaf_params
        .distinguished_name
        .push(DnType::CommonName, "localhost");
    leaf_params.use_authority_key_identifier_extension = true;
    leaf_params
        .key_usages
        .push(KeyUsagePurpose::DigitalSignature);
    leaf_params
        .extended_key_usages
        .push(ExtendedKeyUsagePurpose::ServerAuth);
    let leaf_key = KeyPair::generate().expect("generate leaf key");
    let leaf_cert = leaf_params
        .signed_by(&leaf_key, &issuer)
        .expect("sign leaf certificate with private CA");

    let provider = tokio_rustls::rustls::crypto::aws_lc_rs::default_provider();
    let server_config =
        tokio_rustls::rustls::ServerConfig::builder_with_provider(Arc::new(provider))
            .with_protocol_versions(tokio_rustls::rustls::DEFAULT_VERSIONS)
            .expect("provider supports the default TLS protocol versions")
            .with_no_client_auth()
            .with_single_cert(vec![leaf_cert.der().clone()], leaf_key.into())
            .expect("valid TLS server configuration");
    (ca_cert.pem(), server_config)
}

/// A synthetic HTTPS upstream: a TLS HTTP/1.1 server on an ephemeral loopback
/// port, serving scripted responses in connection order.
struct TlsTestServer {
    port: u16,
    ca_pem: String,
    failed_handshakes: Arc<AtomicUsize>,
    completed_handshakes: Arc<AtomicUsize>,
    requests: Arc<AtomicUsize>,
    last_request: Arc<Mutex<Option<String>>>,
    handle: tokio::task::JoinHandle<()>,
}

impl Drop for TlsTestServer {
    fn drop(&mut self) {
        self.handle.abort();
    }
}

async fn spawn_tls_server(scripted_responses: Vec<Vec<u8>>) -> TlsTestServer {
    let (ca_pem, server_config) = generate_tls_identity();
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind synthetic TLS listener on loopback");
    let port = listener
        .local_addr()
        .expect("synthetic TLS listener address")
        .port();
    let acceptor = TlsAcceptor::from(Arc::new(server_config));
    let failed_handshakes = Arc::new(AtomicUsize::new(0));
    let completed_handshakes = Arc::new(AtomicUsize::new(0));
    let requests = Arc::new(AtomicUsize::new(0));
    let last_request: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
    let scripted: Arc<Mutex<VecDeque<Vec<u8>>>> =
        Arc::new(Mutex::new(VecDeque::from(scripted_responses)));

    let handle = {
        let failed_handshakes = Arc::clone(&failed_handshakes);
        let completed_handshakes = Arc::clone(&completed_handshakes);
        let requests = Arc::clone(&requests);
        let last_request = Arc::clone(&last_request);
        let scripted = Arc::clone(&scripted);
        tokio::spawn(async move {
            loop {
                let Ok((tcp_stream, _peer)) = listener.accept().await else {
                    break;
                };
                let acceptor = acceptor.clone();
                let failed_handshakes = Arc::clone(&failed_handshakes);
                let completed_handshakes = Arc::clone(&completed_handshakes);
                let requests = Arc::clone(&requests);
                let last_request = Arc::clone(&last_request);
                let scripted = Arc::clone(&scripted);
                tokio::spawn(async move {
                    let Ok(mut stream) = acceptor.accept(tcp_stream).await else {
                        failed_handshakes.fetch_add(1, Ordering::SeqCst);
                        return;
                    };
                    completed_handshakes.fetch_add(1, Ordering::SeqCst);
                    requests.fetch_add(1, Ordering::SeqCst);
                    let captured = read_http_request(&mut stream).await;
                    *last_request.lock().expect("request capture lock") = Some(captured);
                    let response = scripted
                        .lock()
                        .expect("scripted responses lock")
                        .pop_front()
                        .unwrap_or_else(|| {
                            http_response(500, "text/plain", b"no scripted response")
                        });
                    let _ = stream.write_all(&response).await;
                    let _ = stream.shutdown().await;
                });
            }
        })
    };

    TlsTestServer {
        port,
        ca_pem,
        failed_handshakes,
        completed_handshakes,
        requests,
        last_request,
        handle,
    }
}

/// Read one complete HTTP/1.1 request (headers plus `Content-Length` body) from
/// an established TLS stream.
async fn read_http_request<S>(stream: &mut S) -> String
where
    S: AsyncRead + Unpin,
{
    let mut buffer = Vec::new();
    let mut chunk = [0u8; 4096];
    let mut header_end = None;
    let mut content_length = 0usize;
    loop {
        match stream.read(&mut chunk).await {
            Ok(0) | Err(_) => break,
            Ok(read) => buffer.extend_from_slice(&chunk[..read]),
        }
        if header_end.is_none()
            && let Some(position) = find_subslice(&buffer, b"\r\n\r\n")
        {
            header_end = Some(position + 4);
            let headers = String::from_utf8_lossy(&buffer[..position]);
            for line in headers.lines() {
                if let Some(value) = line.to_ascii_lowercase().strip_prefix("content-length:") {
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
    String::from_utf8_lossy(&buffer).into_owned()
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
        response.extend_from_slice(b"Location: https://localhost:1/evil\r\n");
    }
    response.extend_from_slice(b"\r\n");
    response.extend_from_slice(body);
    response
}

fn request() -> ModelRequest {
    ModelRequest {
        messages: vec![ChatMessage::new(ChatRole::User, "ping").expect("valid message")],
        max_tokens: 8,
        temperature: None,
    }
}

/// Configure the remote adapter against the synthetic server. `trust_private_ca`
/// controls whether the generated private root is operator-configured.
fn remote_config(server: &TlsTestServer, trust_private_ca: bool) -> AdapterConfig {
    let mut config = AdapterConfig::remote(
        "openai",
        "gpt-test",
        format!("https://localhost:{}/v1", server.port),
    )
    .expect("remote https configuration");
    if trust_private_ca {
        config.extra_root_cert_pem = Some(server.ca_pem.as_bytes().to_vec());
    }
    config.with_api_key(ApiKey::from_string(TEST_API_KEY).expect("valid test API key"))
}

async fn wait_for_counter(counter: &AtomicUsize, target: usize) {
    tokio::time::timeout(Duration::from_secs(10), async {
        while counter.load(Ordering::SeqCst) < target {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("timed out waiting for the synthetic TLS upstream");
}

#[tokio::test]
async fn remote_adapter_completes_over_verified_tls() {
    let server = spawn_tls_server(vec![http_response(
        200,
        "application/json",
        CHAT_COMPLETION_JSON,
    )])
    .await;
    let adapter = OpenAiCompatibleAdapter::remote(remote_config(&server, true))
        .expect("remote adapter with operator-trusted private root");
    assert_eq!(adapter.id(), "openai");
    assert_eq!(adapter.destination(), ModelDestination::Remote);
    assert!(adapter.destination().is_release());

    let response = adapter
        .complete(request())
        .await
        .expect("completion over verified TLS");
    assert_eq!(response.text.as_str(), "tls reply");
    assert_eq!(response.finish_reason, FinishReason::Stop);
    assert_eq!(response.upstream_model, "gpt-test");
    let usage = response.usage.expect("usage from synthetic upstream");
    assert_eq!(usage.prompt_tokens, 1);
    assert_eq!(usage.completion_tokens, 1);

    // The plaintext request must have crossed a completed TLS handshake: the
    // synthetic upstream only increments these counters after `TlsAcceptor`
    // finished the handshake with the adapter's reqwest/rustls client.
    assert_eq!(
        server.completed_handshakes.load(Ordering::SeqCst),
        1,
        "adapter must establish a TLS session"
    );
    assert_eq!(server.requests.load(Ordering::SeqCst), 1);
    let captured = server
        .last_request
        .lock()
        .expect("request capture lock")
        .clone()
        .expect("captured upstream request");
    assert!(
        captured.starts_with("POST /v1/chat/completions HTTP/1.1"),
        "unexpected request line: {captured}"
    );
    let lowercase = captured.to_ascii_lowercase();
    assert!(
        lowercase.contains("authorization: bearer sk-test"),
        "bearer token must be sent inside the TLS session: {captured}"
    );
    assert!(
        captured.contains(r#""model":"gpt-test""#),
        "operator-configured upstream model must be forwarded: {captured}"
    );
}

#[tokio::test]
async fn tls_verification_failure_is_rejected() {
    let server = spawn_tls_server(vec![http_response(
        200,
        "application/json",
        CHAT_COMPLETION_JSON,
    )])
    .await;
    let adapter = OpenAiCompatibleAdapter::remote(remote_config(&server, false))
        .expect("adapter construction must not pre-validate the peer certificate");

    let error = adapter
        .complete(request())
        .await
        .expect_err("an untrusted private CA must be rejected");
    match error {
        AdapterError::Transport(message) => {
            assert!(
                !message.is_empty(),
                "transport error must carry a diagnostic"
            );
            assert!(
                !message.contains(TEST_API_KEY),
                "transport error must not leak credentials: {message}"
            );
        }
        other => panic!("expected AdapterError::Transport, got {other:?}"),
    }

    // The failure must happen during the TLS handshake: the synthetic upstream
    // observed a connection whose TLS handshake was aborted by the adapter, so
    // no TLS session and no HTTP request were completed. The same server and
    // client complete successfully in `remote_adapter_completes_over_verified_tls`;
    // the only difference here is the absent operator-configured private root,
    // so this is specifically a certificate-validation failure.
    wait_for_counter(&server.failed_handshakes, 1).await;
    assert_eq!(
        server.completed_handshakes.load(Ordering::SeqCst),
        0,
        "TLS verification must fail before the handshake completes"
    );
    assert_eq!(
        server.requests.load(Ordering::SeqCst),
        0,
        "no request may be sent to a server with an unverifiable certificate"
    );
}

#[tokio::test]
async fn redirect_over_tls_is_not_followed() {
    let server = spawn_tls_server(vec![http_response(302, "text/plain", b"moved")]).await;
    let adapter = OpenAiCompatibleAdapter::remote(remote_config(&server, true))
        .expect("remote adapter with operator-trusted private root");

    assert_eq!(
        adapter.complete(request()).await,
        Err(AdapterError::UpstreamStatus(302))
    );
    assert_eq!(
        server.completed_handshakes.load(Ordering::SeqCst),
        1,
        "the redirect must be received over a real TLS session"
    );
    assert_eq!(
        server.requests.load(Ordering::SeqCst),
        1,
        "the adapter must not follow the redirect"
    );
}
