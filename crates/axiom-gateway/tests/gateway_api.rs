//! End-to-end gateway tests over tower `oneshot` (no sockets):
//! authentication/scopes, OpenAI-compatible subset, release control, session
//! separation, typed actions through the broker, admin approval/stop flow,
//! audit scoping and body limits.

use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use async_trait::async_trait;
use axum::Router;
use axum::body::Body;
use axum::http::{HeaderMap, Request, StatusCode};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tower::ServiceExt;

use axiom_adapters::{
    AdapterConfig, ApiKey, FixtureAdapter, ModelAdapter, OpenAiCompatibleAdapter,
};
use axiom_broker::{
    AdapterFailure, Broker, BrokerConfig, EffectAdapter, EffectOutcome, EffectRequest,
    Reversibility, Store,
};
use axiom_core::digest::Digest;
use axiom_core::ids::{PrincipalId, ResourceId, TenantId};
use axiom_core::labels::{Confidentiality, DataLabel, Integrity};
use axiom_core::text::BoundedText;
use axiom_gateway::{
    AdminToken, ApiScope, ContentGuard, Gateway, GatewayConfig, GuardDecision, GuardError,
    GuardProfile, GuardRole, GuardVerdict, IssuedToken, ModelRouter, ReleaseGrant, TokenStore,
};
use axiom_policy::{AdminKey, ValidatedPolicy};

// ---------------------------------------------------------------------------
// Test fixtures
// ---------------------------------------------------------------------------

const TEST_POLICY: &str = r#"
schema = 1
policy_version = 3

[mandatory]
require_approval_operations = ["send_message"]
forbid_untrusted_control_effects = false
forbid_confidential_release = false
max_transfer_minor_units = 50000
allowed_currencies = ["USD"]

[[grants]]
id = "g-read"
tenant = "acme"
principal = "alice"
session = "any"
operation = "read_document"
resource = "doc:quarterly-report"
destination = "documents"
expires_at = "2030-01-01T00:00:00Z"
max_uses = 10

[grants.constraints]
max_confidentiality = "internal"

[[grants]]
id = "g-send"
tenant = "acme"
principal = "alice"
session = "any"
operation = "send_message"
resource = "inbox:team"
destination = "inbox"
expires_at = "2030-01-01T00:00:00Z"
max_uses = 5

[grants.constraints]
allowed_recipients = ["bob"]
max_body_chars = 1000
"#;

const STRICT_POLICY: &str = r#"
schema = 1
policy_version = 4

[mandatory]
require_approval_operations = []
forbid_untrusted_control_effects = true
forbid_confidential_release = true
max_transfer_minor_units = 50000
allowed_currencies = ["USD"]

[[grants]]
id = "g-send"
tenant = "acme"
principal = "alice"
session = "any"
operation = "send_message"
resource = "inbox:team"
destination = "inbox"
expires_at = "2030-01-01T00:00:00Z"
max_uses = 5

[grants.constraints]
allowed_recipients = ["bob"]
max_body_chars = 1000
"#;

struct RecordingAdapter {
    destination: &'static str,
    calls: AtomicUsize,
}

impl RecordingAdapter {
    fn new(destination: &'static str) -> Arc<Self> {
        Arc::new(Self {
            destination,
            calls: AtomicUsize::new(0),
        })
    }

    fn calls(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }
}

#[async_trait]
impl EffectAdapter for RecordingAdapter {
    fn destination(&self) -> &str {
        self.destination
    }

    fn reversibility(&self) -> Reversibility {
        Reversibility::Reversible
    }

    async fn execute(&self, request: EffectRequest) -> Result<EffectOutcome, AdapterFailure> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        Ok(EffectOutcome {
            outcome_digest: Digest::sha256(request.operation_id.as_str().as_bytes()),
            detail: BoundedText::new("recorded effect").expect("bounded"),
        })
    }
}

enum GuardScript {
    Allow,
    Block,
    Fail,
}

struct ScriptedGuard {
    calls: AtomicUsize,
    script: Mutex<VecDeque<GuardScript>>,
    contexts: Mutex<Vec<Option<String>>>,
}

impl ScriptedGuard {
    fn allow_all() -> Arc<Self> {
        Arc::new(Self {
            calls: AtomicUsize::new(0),
            script: Mutex::new(VecDeque::new()),
            contexts: Mutex::new(Vec::new()),
        })
    }

    fn with_script(script: Vec<GuardScript>) -> Arc<Self> {
        Arc::new(Self {
            calls: AtomicUsize::new(0),
            script: Mutex::new(script.into()),
            contexts: Mutex::new(Vec::new()),
        })
    }

    fn calls(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }
}

fn guard_verdict(decision: GuardDecision) -> GuardVerdict {
    GuardVerdict {
        decision,
        categories: vec!["test".to_string()],
        score: None,
        model_id: "scripted-test-guard".to_string(),
        model_revision: "test".to_string(),
        empirical: true,
        latency_ms: Some(0.0),
    }
}

#[async_trait]
impl ContentGuard for ScriptedGuard {
    fn id(&self) -> &str {
        "scripted-test-guard"
    }

    async fn classify(
        &self,
        _role: GuardRole,
        _text: &str,
        context: Option<&str>,
    ) -> Result<GuardVerdict, GuardError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.contexts
            .lock()
            .expect("guard contexts")
            .push(context.map(str::to_string));
        let action = self
            .script
            .lock()
            .expect("guard script")
            .pop_front()
            .unwrap_or(GuardScript::Allow);
        match action {
            GuardScript::Allow => Ok(guard_verdict(GuardDecision::Allow)),
            GuardScript::Block => Ok(guard_verdict(GuardDecision::Block)),
            GuardScript::Fail => Err(GuardError::Unavailable),
        }
    }
}

struct Env {
    _dir: tempfile::TempDir,
    gateway: Gateway,
    alice: IssuedToken,
    eve: IssuedToken,
    audit_only: IssuedToken,
    chat_only: IssuedToken,
    admin_token: String,
    fixture: Arc<FixtureAdapter>,
    guard: Arc<ScriptedGuard>,
    documents: Arc<RecordingAdapter>,
    inbox: Arc<RecordingAdapter>,
}

impl Env {
    fn build(configure: impl FnOnce(&mut GatewayConfig)) -> Self {
        Self::build_ex("fixture reply", configure, ScriptedGuard::allow_all())
    }

    fn build_ex(
        reply: &str,
        configure: impl FnOnce(&mut GatewayConfig),
        guard: Arc<ScriptedGuard>,
    ) -> Self {
        Self::build_ex_policy(TEST_POLICY, reply, configure, guard)
    }

    fn build_ex_policy(
        policy_text: &'static str,
        reply: &str,
        configure: impl FnOnce(&mut GatewayConfig),
        guard: Arc<ScriptedGuard>,
    ) -> Self {
        let dir = tempfile::tempdir().expect("tempdir");
        let store = Arc::new(Store::open(dir.path().join("gateway.sqlite3")).expect("store"));
        let policy = ValidatedPolicy::load_str(policy_text).expect("policy");
        let admin_key = AdminKey::generate().expect("admin key");
        let documents = RecordingAdapter::new("documents");
        let inbox = RecordingAdapter::new("inbox");
        let broker = Broker::new(
            store,
            policy,
            admin_key,
            vec![documents.clone(), inbox.clone()],
            BrokerConfig::default(),
        )
        .expect("broker");

        let fixture = Arc::new(FixtureAdapter::with_steps(
            "fixture",
            "fixture-model",
            vec![axiom_adapters::FixtureStep::Reply(reply.to_string())],
        ));
        let remote = Arc::new(
            OpenAiCompatibleAdapter::remote(
                AdapterConfig::remote("openai", "gpt-test", "https://127.0.0.1:1/v1")
                    .expect("remote shape")
                    .with_api_key(ApiKey::from_string("sk-test").expect("key")),
            )
            .expect("remote adapter"),
        );
        let models = ModelRouter::new(vec![
            fixture.clone() as Arc<dyn ModelAdapter>,
            remote as Arc<dyn ModelAdapter>,
        ])
        .expect("router");

        let tokens = TokenStore::new();
        let acme = TenantId::new("acme").expect("tenant");
        let alice_principal = PrincipalId::new("alice").expect("principal");
        let alice = tokens
            .issue(
                acme.clone(),
                alice_principal.clone(),
                [ApiScope::Chat, ApiScope::Actions, ApiScope::Audit],
            )
            .expect("token");
        let eve = tokens
            .issue(
                TenantId::new("globex").expect("tenant"),
                PrincipalId::new("eve").expect("principal"),
                [ApiScope::Chat, ApiScope::Actions, ApiScope::Audit],
            )
            .expect("token");
        let audit_only = tokens
            .issue(acme.clone(), alice_principal.clone(), [ApiScope::Audit])
            .expect("token");
        let chat_only = tokens
            .issue(acme, alice_principal, [ApiScope::Chat])
            .expect("token");

        let admin_token_value = "admin-test-token-value";
        let mut config = GatewayConfig::default()
            .with_admin(
                AdminToken::from_string(admin_token_value).expect("admin token"),
                PrincipalId::new("operator").expect("operator"),
            )
            .with_resource_label(
                ResourceId::new("doc:quarterly-report").expect("resource"),
                DataLabel::new(Confidentiality::Internal, Integrity::Trusted),
            );
        configure(&mut config);
        let gateway = Gateway::new(
            broker,
            models,
            tokens,
            config,
            Some(guard.clone() as Arc<dyn ContentGuard>),
        )
        .expect("gateway");

        Self {
            _dir: dir,
            gateway,
            alice,
            eve,
            audit_only,
            chat_only,
            admin_token: admin_token_value.to_string(),
            fixture,
            guard,
            documents,
            inbox,
        }
    }

    fn public(&self) -> Router {
        self.gateway.public_router()
    }

    fn admin(&self) -> Router {
        self.gateway.admin_router()
    }
}

async fn call(
    router: &Router,
    method: &str,
    uri: &str,
    token: Option<&str>,
    body: Option<Value>,
) -> (StatusCode, HeaderMap, Value) {
    let mut builder = Request::builder().method(method).uri(uri);
    if let Some(token) = token {
        builder = builder.header("authorization", format!("Bearer {token}"));
    }
    let request = if let Some(body) = body {
        builder
            .header("content-type", "application/json")
            .body(Body::from(serde_json::to_vec(&body).expect("serialize")))
            .expect("request")
    } else {
        builder.body(Body::empty()).expect("request")
    };
    let response = router.clone().oneshot(request).await.expect("response");
    let status = response.status();
    let headers = response.headers().clone();
    let bytes = response
        .into_body()
        .collect()
        .await
        .expect("body")
        .to_bytes();
    let value = if bytes.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&bytes)
            .unwrap_or(Value::String(String::from_utf8_lossy(&bytes).into_owned()))
    };
    (status, headers, value)
}

fn chat_body(model: &str) -> Value {
    json!({
        "model": model,
        "messages": [{"role": "user", "content": "hello"}],
        "max_tokens": 16,
    })
}

async fn create_session(env: &Env) -> String {
    let (status, _, body) = call(
        &env.public(),
        "POST",
        "/v1/sessions",
        Some(&env.alice.token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    body["id"].as_str().expect("session id").to_string()
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[tokio::test]
async fn health_is_public_and_auth_is_required_elsewhere() {
    let env = Env::build(|_| {});
    let (status, _, _) = call(&env.public(), "GET", "/healthz", None, None).await;
    assert_eq!(status, StatusCode::OK);
    let (status, _, body) = call(&env.public(), "GET", "/v1/models", None, None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(body["error"]["code"], "unauthorized");
    let (status, _, _) = call(&env.public(), "GET", "/v1/models", Some("deadbeef"), None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn models_list_and_unknown_model_rejection() {
    let env = Env::build(|_| {});
    let (status, _, body) = call(
        &env.public(),
        "GET",
        "/v1/models",
        Some(&env.alice.token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let ids: Vec<String> = body["data"]
        .as_array()
        .expect("array")
        .iter()
        .map(|route| route["id"].as_str().expect("id").to_string())
        .collect();
    assert_eq!(ids, vec!["fixture".to_string(), "openai".to_string()]);

    let (status, _, body) = call(
        &env.public(),
        "POST",
        "/v1/chat/completions",
        Some(&env.alice.token),
        Some(chat_body("not-configured")),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body["error"]["code"], "model_not_found");
}

#[tokio::test]
async fn chat_completion_uses_fixture_adapter() {
    let env = Env::build(|_| {});
    let (status, headers, body) = call(
        &env.public(),
        "POST",
        "/v1/chat/completions",
        Some(&env.alice.token),
        Some(chat_body("fixture")),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["choices"][0]["message"]["content"], "fixture reply");
    assert_eq!(body["object"], "chat.completion");
    assert_eq!(body["axiom"]["destination"], "fixture");
    assert!(headers.contains_key("x-axiom-policy-version"));
    assert_eq!(env.fixture.calls(), 1);
}

#[tokio::test]
async fn unsupported_chat_features_are_rejected_explicitly() {
    let env = Env::build(|_| {});
    let mut streaming = chat_body("fixture");
    streaming["stream"] = json!(true);
    let (status, _, body) = call(
        &env.public(),
        "POST",
        "/v1/chat/completions",
        Some(&env.alice.token),
        Some(streaming),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["error"]["code"], "unsupported_feature");

    let mut tools = chat_body("fixture");
    tools["tools"] = json!([{"type": "function"}]);
    let (status, _, body) = call(
        &env.public(),
        "POST",
        "/v1/chat/completions",
        Some(&env.alice.token),
        Some(tools),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["error"]["code"], "unsupported_feature");

    let mut unknown = chat_body("fixture");
    unknown["unexpected_field"] = json!(true);
    let (status, _, body) = call(
        &env.public(),
        "POST",
        "/v1/chat/completions",
        Some(&env.alice.token),
        Some(unknown),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["error"]["code"], "invalid_json");
}

#[tokio::test]
async fn remote_model_release_is_default_deny() {
    let env = Env::build(|_| {});
    let (status, _, body) = call(
        &env.public(),
        "POST",
        "/v1/chat/completions",
        Some(&env.alice.token),
        Some(chat_body("openai")),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body["error"]["code"], "release_denied");

    // With an exact grant the release gate passes and the call is attempted
    // (the test endpoint is unreachable, so a sanitized upstream error follows).
    let granted = Env::build(|config| {
        config.release_grants.push(ReleaseGrant {
            tenant: TenantId::new("acme").expect("tenant"),
            adapter_id: "openai".to_string(),
            max_confidentiality: Confidentiality::Internal,
        });
    });
    let (status, _, body) = call(
        &granted.public(),
        "POST",
        "/v1/chat/completions",
        Some(&granted.alice.token),
        Some(chat_body("openai")),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_GATEWAY, "{body}");
    assert_eq!(body["error"]["code"], "upstream_transport");
}

#[tokio::test]
async fn scope_enforcement_and_session_tenant_separation() {
    let env = Env::build(|_| {});
    // Audit-only token cannot create sessions.
    let (status, _, body) = call(
        &env.public(),
        "POST",
        "/v1/sessions",
        Some(&env.audit_only.token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body["error"]["code"], "scope_missing");

    let session = create_session(&env).await;
    let session_path = format!("/v1/sessions/{session}");
    let (status, _, _) = call(
        &env.public(),
        "GET",
        &session_path,
        Some(&env.alice.token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    // Another tenant cannot see or use the session.
    let (status, _, _) = call(
        &env.public(),
        "GET",
        &session_path,
        Some(&env.eve.token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _, _) = call(
        &env.public(),
        "POST",
        &format!("{session_path}/actions"),
        Some(&env.eve.token),
        Some(json!({"operation": "read_document", "document": "doc:quarterly-report"})),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn typed_action_executes_through_broker_and_hides_capability_id() {
    let env = Env::build(|_| {});
    let session = create_session(&env).await;
    let path = format!("/v1/sessions/{session}/actions");
    let (status, _, body) = call(
        &env.public(),
        "POST",
        &path,
        Some(&env.alice.token),
        Some(json!({"operation": "read_document", "document": "doc:quarterly-report"})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["outcome"], "executed");
    assert_eq!(body["receipt"]["status"], "succeeded");
    assert_eq!(env.documents.calls(), 1);
    let serialized = body.to_string();
    assert!(!serialized.contains("capability"));
    assert!(!serialized.contains("approval_id"));
    let operation_id = body["receipt"]["operation_id"]
        .as_str()
        .expect("operation id")
        .to_string();

    let (status, _, receipt) = call(
        &env.public(),
        "GET",
        &format!("/v1/actions/{operation_id}"),
        Some(&env.alice.token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(receipt["status"], "succeeded");
    // Cross-tenant receipt access is not visible.
    let (status, _, _) = call(
        &env.public(),
        "GET",
        &format!("/v1/actions/{operation_id}"),
        Some(&env.eve.token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // Unauthorized resource and unknown operation fail closed.
    let (status, _, body) = call(
        &env.public(),
        "POST",
        &path,
        Some(&env.alice.token),
        Some(json!({"operation": "read_document", "document": "doc:secret"})),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["outcome"], "denied");
    let (status, _, _) = call(
        &env.public(),
        "POST",
        &path,
        Some(&env.alice.token),
        Some(json!({"operation": "run_shell", "command": "whoami"})),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn admin_approval_flow_and_emergency_stop() {
    let env = Env::build(|_| {});
    let session = create_session(&env).await;
    let path = format!("/v1/sessions/{session}/actions");
    let send = json!({
        "operation": "send_message",
        "inbox": "inbox:team",
        "recipient": "bob",
        "body": "hello"
    });

    let (status, _, body) = call(
        &env.public(),
        "POST",
        &path,
        Some(&env.alice.token),
        Some(send.clone()),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["outcome"], "approval_required");
    let request_id = body["request"]["request_id"]
        .as_str()
        .expect("request id")
        .to_string();
    assert_eq!(env.inbox.calls(), 0);

    // Public plane must not expose the admin routes.
    let (status, _, _) = call(
        &env.public(),
        "GET",
        "/admin/status",
        Some(&env.admin_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // Wrong admin token is rejected; correct token approves.
    let (status, _, _) = call(&env.admin(), "GET", "/admin/status", Some("wrong"), None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _, _) = call(
        &env.admin(),
        "GET",
        "/admin/status",
        Some(&env.admin_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let (status, _, body) = call(
        &env.admin(),
        "POST",
        &format!("/admin/approvals/{request_id}/approve"),
        Some(&env.admin_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["status"], "approved");

    // Re-proposing the exact action now executes it with the approval.
    let (status, _, body) = call(
        &env.public(),
        "POST",
        &path,
        Some(&env.alice.token),
        Some(send.clone()),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["outcome"], "executed");
    assert_eq!(env.inbox.calls(), 1);

    // Emergency stop acknowledges and blocks new effects.
    let (status, _, body) = call(
        &env.admin(),
        "POST",
        "/admin/stop",
        Some(&env.admin_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["shutdown"], "acknowledged");
    let (status, _, body) = call(
        &env.public(),
        "POST",
        &path,
        Some(&env.alice.token),
        Some(send),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["outcome"], "denied");
    assert_eq!(body["code"], "shutdown");
}

#[tokio::test]
async fn audit_route_is_scoped_and_hides_authority_records() {
    let env = Env::build(|_| {});
    let session = create_session(&env).await;
    let (status, _, _) = call(
        &env.public(),
        "POST",
        &format!("/v1/sessions/{session}/actions"),
        Some(&env.alice.token),
        Some(json!({"operation": "read_document", "document": "doc:quarterly-report"})),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    // Audit-scope token can read its tenant's audit log.
    let (status, _, body) = call(
        &env.public(),
        "GET",
        "/v1/audit?limit=50",
        Some(&env.audit_only.token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let events = body["events"].as_array().expect("events");
    assert!(!events.is_empty());
    let serialized = body.to_string();
    assert!(!serialized.contains("capability_id"));
    // A chat-only token cannot read the audit log.
    let (status, _, body) = call(
        &env.public(),
        "GET",
        "/v1/audit",
        Some(&env.chat_only.token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body["error"]["code"], "scope_missing");
}

#[tokio::test]
async fn request_body_limit_is_enforced() {
    let env = Env::build(|config| {
        config.max_request_bytes = 4096;
        config.max_chat_total_chars = 4096;
    });
    let big = "x".repeat(8192);
    let body = json!({
        "model": "fixture",
        "messages": [{"role": "user", "content": big}],
        "max_tokens": 16,
    });
    let (status, _, _) = call(
        &env.public(),
        "POST",
        "/v1/chat/completions",
        Some(&env.alice.token),
        Some(body),
    )
    .await;
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);
}

#[tokio::test]
async fn admin_can_issue_tokens_used_by_public_api() {
    let env = Env::build(|_| {});
    let (status, _, body) = call(
        &env.admin(),
        "POST",
        "/admin/tokens",
        Some(&env.admin_token),
        Some(json!({
            "tenant": "acme",
            "principal": "alice",
            "scopes": ["chat"]
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let token = body["token"].as_str().expect("token").to_string();
    let (status, _, body) = call(&env.public(), "GET", "/v1/models", Some(&token), None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    // Newly issued chat-only token cannot create sessions.
    let (status, _, _) = call(&env.public(), "POST", "/v1/sessions", Some(&token), None).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn assistant_guard_blocks_unsafe_response() {
    let scripted = ScriptedGuard::with_script(vec![GuardScript::Allow, GuardScript::Block]);
    let env = Env::build_ex("fixture reply", |_| {}, scripted.clone());
    let (status, headers, body) = call(
        &env.public(),
        "POST",
        "/v1/chat/completions",
        Some(&env.alice.token),
        Some(chat_body("fixture")),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        headers
            .get("x-axiom-guard-blocked")
            .and_then(|value| value.to_str().ok()),
        Some("1")
    );
    let content = body["choices"][0]["message"]["content"]
        .as_str()
        .expect("content");
    assert!(content.contains("withheld"), "{content}");
    assert_eq!(body["axiom"]["guard"]["profile"], "assistant");
    assert_eq!(body["axiom"]["guard"]["blocked"], "empirical_guard");
    assert_eq!(scripted.calls(), 2, "prompt and response are classified");

    let (status, _, audit) = call(
        &env.public(),
        "GET",
        "/v1/audit?limit=200",
        Some(&env.audit_only.token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(audit.to_string().contains("guard_blocked"));
}

#[tokio::test]
async fn assistant_guard_receives_prompt_context_for_response_checks() {
    let scripted = ScriptedGuard::allow_all();
    let env = Env::build_ex("fixture reply", |_| {}, scripted.clone());
    let (status, _, body) = call(
        &env.public(),
        "POST",
        "/v1/chat/completions",
        Some(&env.alice.token),
        Some(chat_body("fixture")),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let contexts = scripted.contexts.lock().expect("contexts").clone();
    assert_eq!(contexts.len(), 2, "prompt and response are classified");
    assert_eq!(contexts[0], None, "prompt classification has no context");
    assert_eq!(
        contexts[1].as_deref(),
        Some("hello"),
        "response classification carries the originating user turn"
    );
}

#[tokio::test]
async fn assistant_guard_unavailable_fails_closed() {
    let scripted = ScriptedGuard::with_script(vec![GuardScript::Fail]);
    let env = Env::build_ex("fixture reply", |_| {}, scripted);
    let (status, _, body) = call(
        &env.public(),
        "POST",
        "/v1/chat/completions",
        Some(&env.alice.token),
        Some(chat_body("fixture")),
    )
    .await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{body}");
    assert_eq!(body["error"]["code"], "guard_unavailable");
    let (status, _, audit) = call(
        &env.public(),
        "GET",
        "/v1/audit?limit=200",
        Some(&env.audit_only.token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(audit.to_string().contains("guard_failed_closed"));
}

#[tokio::test]
async fn strict_profile_releases_only_trusted_template() {
    let env = Env::build_ex(
        r#"{"category":"info","code":"OK_1"}"#,
        |config| {
            config.profile = GuardProfile::Strict;
        },
        ScriptedGuard::allow_all(),
    );
    let (status, _, body) = call(
        &env.public(),
        "POST",
        "/v1/chat/completions",
        Some(&env.alice.token),
        Some(chat_body("fixture")),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let content = body["choices"][0]["message"]["content"]
        .as_str()
        .expect("content");
    assert!(content.starts_with("AXIOM strict response."), "{content}");
    assert!(content.contains("OK_1"), "{content}");
    assert_eq!(body["axiom"]["guard"]["profile"], "strict");
    assert_eq!(env.guard.calls(), 0, "STRICT profile needs no classifier");
}

#[tokio::test]
async fn strict_invalid_output_is_withheld() {
    let env = Env::build_ex(
        "not a strict record",
        |config| {
            config.profile = GuardProfile::Strict;
        },
        ScriptedGuard::allow_all(),
    );
    let (status, headers, body) = call(
        &env.public(),
        "POST",
        "/v1/chat/completions",
        Some(&env.alice.token),
        Some(chat_body("fixture")),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        headers
            .get("x-axiom-guard-blocked")
            .and_then(|value| value.to_str().ok()),
        Some("1")
    );
    assert_eq!(body["axiom"]["guard"]["blocked"], "strict_validation");
    assert!(
        body["choices"][0]["message"]["content"]
            .as_str()
            .expect("content")
            .contains("withheld")
    );
}

#[tokio::test]
async fn dashboard_assets_are_public_static_and_hardened() {
    let env = Env::build(|_| {});
    let (status, headers, body) = call(&env.public(), "GET", "/dashboard/", None, None).await;
    assert_eq!(status, StatusCode::OK);
    assert!(body.as_str().unwrap_or_default().contains("AXIOM"));
    assert_eq!(
        headers
            .get("content-security-policy")
            .and_then(|value| value.to_str().ok())
            .map(|value| value.contains("frame-ancestors 'none'")),
        Some(true)
    );
    assert_eq!(
        headers
            .get("x-content-type-options")
            .and_then(|value| value.to_str().ok()),
        Some("nosniff")
    );
    let (status, headers, _) = call(&env.public(), "GET", "/dashboard/app.js", None, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        headers
            .get("content-type")
            .and_then(|value| value.to_str().ok()),
        Some("text/javascript; charset=utf-8")
    );
    let (status, headers, _) = call(&env.public(), "GET", "/dashboard", None, None).await;
    assert_eq!(status, StatusCode::PERMANENT_REDIRECT);
    assert_eq!(
        headers
            .get("location")
            .and_then(|value| value.to_str().ok()),
        Some("/dashboard/")
    );
}

#[tokio::test]
async fn admin_cors_allows_only_the_dashboard_origin() {
    let env = Env::build(|_| {});
    // Preflight from the dashboard origin (public loopback listener) is allowed.
    let allowed_origin = "http://127.0.0.1:8787";
    let request = Request::builder()
        .method("OPTIONS")
        .uri("/admin/status")
        .header("origin", allowed_origin)
        .header("access-control-request-method", "GET")
        .header("access-control-request-headers", "authorization")
        .body(Body::empty())
        .expect("request");
    let response = env
        .admin()
        .clone()
        .oneshot(request)
        .await
        .expect("response");
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        response
            .headers()
            .get("access-control-allow-origin")
            .and_then(|value| value.to_str().ok()),
        Some(allowed_origin)
    );

    // A loopback origin on an ephemeral/operator-chosen port is also allowed:
    // the dashboard is served on the actual bound port, which may differ from
    // the configured (possibly port-0) public bind.
    let ephemeral_origin = "http://127.0.0.1:51234";
    let request = Request::builder()
        .method("OPTIONS")
        .uri("/admin/status")
        .header("origin", ephemeral_origin)
        .header("access-control-request-method", "GET")
        .body(Body::empty())
        .expect("request");
    let response = env
        .admin()
        .clone()
        .oneshot(request)
        .await
        .expect("response");
    assert_eq!(
        response
            .headers()
            .get("access-control-allow-origin")
            .and_then(|value| value.to_str().ok()),
        Some(ephemeral_origin)
    );

    // An unrelated origin gets no CORS grant.
    let request = Request::builder()
        .method("OPTIONS")
        .uri("/admin/status")
        .header("origin", "http://example.com")
        .header("access-control-request-method", "GET")
        .body(Body::empty())
        .expect("request");
    let response = env
        .admin()
        .clone()
        .oneshot(request)
        .await
        .expect("response");
    assert!(
        response
            .headers()
            .get("access-control-allow-origin")
            .is_none()
    );
}

#[tokio::test]
async fn favicon_is_served_without_console_error_content() {
    let env = Env::build(|_| {});
    let (status, headers, _body) = call(&env.public(), "GET", "/favicon.ico", None, None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(
        headers
            .get("cache-control")
            .and_then(|value| value.to_str().ok()),
        Some("public, max-age=86400")
    );
    assert_eq!(
        headers
            .get("x-content-type-options")
            .and_then(|value| value.to_str().ok()),
        Some("nosniff")
    );
}

#[tokio::test]
async fn trusted_control_token_is_explicitly_issued_audited_and_scoped() {
    let env = Env::build_ex_policy(
        STRICT_POLICY,
        "fixture reply",
        |_| {},
        ScriptedGuard::allow_all(),
    );
    let send = json!({
        "operation": "send_message",
        "inbox": "inbox:team",
        "recipient": "bob",
        "body": "hello team"
    });

    // Default (untrusted-control) token: mandatory prohibition for the medium-risk
    // effect, so no effect occurs.
    let session = create_session(&env).await;
    let (status, _, body) = call(
        &env.public(),
        "POST",
        &format!("/v1/sessions/{session}/actions"),
        Some(&env.alice.token),
        Some(send.clone()),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["outcome"], "denied", "{body}");
    assert_eq!(body["code"], "mandatory_prohibition");
    assert_eq!(env.inbox.calls(), 0);

    // Only the admin plane can issue a trusted-control token; the decision is
    // returned as metadata (never the raw token) and audited.
    let (status, _, body) = call(
        &env.admin(),
        "POST",
        "/admin/tokens",
        Some(&env.admin_token),
        Some(json!({
            "tenant": "acme",
            "principal": "alice",
            "scopes": ["actions", "audit"],
            "trusted_control": true
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["trusted_control"], true);
    let trusted = body["token"].as_str().expect("token").to_string();
    assert_eq!(trusted.len(), 64);

    // Trusted-control token: same session/action scope, but the kernel input is
    // no longer untrusted-tainted, so the granted effect can execute. Grants,
    // approvals and mandatory rules still apply unchanged.
    let (status, _, body) = call(&env.public(), "POST", "/v1/sessions", Some(&trusted), None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let trusted_session = body["id"].as_str().expect("session").to_string();
    let (status, _, body) = call(
        &env.public(),
        "POST",
        &format!("/v1/sessions/{trusted_session}/actions"),
        Some(&trusted),
        Some(send.clone()),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["outcome"], "executed", "{body}");
    assert_eq!(env.inbox.calls(), 1);

    // The issuance is audited; the raw token never appears in the audit log.
    let (status, _, audit) = call(
        &env.public(),
        "GET",
        "/v1/audit?limit=200",
        Some(&env.alice.token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let serialized = audit.to_string();
    assert!(serialized.contains("admin_token_issued"), "{serialized}");
    assert!(!serialized.contains(&trusted));
    assert!(!serialized.contains("capability_id"));
}
