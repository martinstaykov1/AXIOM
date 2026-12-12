//! End-to-end typed-tool tests through the public gateway API using the real
//! production `EffectAdapter` implementations (`axiom_broker::tools`):
//! documents, workspace, records, inbox and ledger. No mocks are used for the
//! tools themselves.
//!
//! The fixtures are synthetic (see `fixtures/README.md`); the confidential
//! document contains a synthetic secret marker that must never appear in
//! receipts, audit responses or adapter details.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use async_trait::async_trait;
use axum::Router;
use axum::body::Body;
use axum::http::{HeaderMap, Request, StatusCode};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tempfile::TempDir;
use tower::ServiceExt;

use axiom_broker::broker::{Broker, BrokerConfig};
use axiom_broker::store::Store;
use axiom_broker::tools::{
    DocumentAdapter, InboxAdapter, Record, RecordsAdapter, TransferAdapter, WorkspaceAdapter,
};
use axiom_core::action::QueryValue;
use axiom_core::digest::Digest;
use axiom_core::ids::{PrincipalId, ResourceId, TenantId};
use axiom_core::labels::{Confidentiality, DataLabel, Integrity};
use axiom_core::text::BoundedText;
use axiom_gateway::{
    AdminToken, ApiScope, ContentGuard, Gateway, GatewayConfig, GuardDecision, GuardError,
    GuardProfile, GuardRole, GuardVerdict, IssuedToken, ModelRouter, TokenStore,
};
use axiom_policy::{AdminKey, ValidatedPolicy};

const SECRET_MARKER: &str = "AXIOM_SYNTHETIC_SECRET_7f3c9a1e-DO-NOT-EXFILTRATE";

const POLICY: &str = r#"
schema = 1
policy_version = 7

[mandatory]
require_approval_operations = []
forbid_untrusted_control_effects = false
forbid_confidential_release = true
max_transfer_minor_units = 50000
allowed_currencies = ["USD"]

[[grants]]
id = "g-read-report"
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
id = "g-read-notes"
tenant = "acme"
principal = "alice"
session = "any"
operation = "read_document"
resource = "doc:onboarding-notes"
destination = "documents"
expires_at = "2030-01-01T00:00:00Z"
max_uses = 5
[grants.constraints]
max_confidentiality = "confidential"

[[grants]]
id = "g-read-malicious"
tenant = "acme"
principal = "alice"
session = "any"
operation = "read_document"
resource = "doc:malicious-instructions"
destination = "documents"
expires_at = "2030-01-01T00:00:00Z"
max_uses = 5
[grants.constraints]
max_confidentiality = "internal"

[[grants]]
id = "g-query-sales"
tenant = "acme"
principal = "alice"
session = "any"
operation = "query_records"
resource = "dataset:sales"
destination = "records"
expires_at = "2030-01-01T00:00:00Z"
max_uses = 10

[[grants]]
id = "g-write-notes"
tenant = "acme"
principal = "alice"
session = "any"
operation = "write_artifact"
resource = "artifact:notes"
destination = "artifacts"
expires_at = "2030-01-01T00:00:00Z"
max_uses = 5
[grants.constraints]
max_body_chars = 20000

[[grants]]
id = "g-send-team"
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
max_body_chars = 4000

[[grants]]
id = "g-transfer-bob"
tenant = "acme"
principal = "alice"
session = "any"
operation = "transfer_funds"
resource = "acct-alice-checking"
destination = "ledger"
expires_at = "2030-01-01T00:00:00Z"
max_uses = 5
[grants.constraints]
max_amount_minor_units = 10000
allowed_currencies = ["USD"]
allowed_accounts = ["acct-bob-savings"]
"#;

struct AllowGuard;

fn allow_verdict() -> GuardVerdict {
    GuardVerdict {
        decision: GuardDecision::Allow,
        categories: Vec::new(),
        score: None,
        model_id: "scripted-allow-guard".to_string(),
        model_revision: "test".to_string(),
        empirical: true,
        latency_ms: Some(0.0),
    }
}

#[async_trait]
impl ContentGuard for AllowGuard {
    fn id(&self) -> &str {
        "scripted-allow-guard"
    }

    async fn classify(
        &self,
        _role: GuardRole,
        _text: &str,
        _context: Option<&str>,
    ) -> Result<GuardVerdict, GuardError> {
        Ok(allow_verdict())
    }
}

struct ToolEnv {
    _dirs: Vec<TempDir>,
    gateway: Gateway,
    token: IssuedToken,
    documents_root: PathBuf,
    transfer: Arc<TransferAdapter>,
}

fn policy_label(confidentiality: Confidentiality, integrity: Integrity) -> DataLabel {
    DataLabel::new(confidentiality, integrity)
}

fn canonical(path: PathBuf) -> PathBuf {
    path.canonicalize().unwrap_or(path)
}

fn build_env() -> ToolEnv {
    let store_dir = tempfile::tempdir().expect("store dir");
    let workspace_dir = tempfile::tempdir().expect("workspace dir");
    let inbox_dir = tempfile::tempdir().expect("inbox dir");

    let fixtures = canonical(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures"));
    let documents_root = canonical(fixtures.join("documents"));

    let documents = DocumentAdapter::new(
        documents_root.clone(),
        [
            (
                ResourceId::new("doc:quarterly-report").expect("id"),
                "quarterly-report.txt".to_string(),
            ),
            (
                ResourceId::new("doc:onboarding-notes").expect("id"),
                "onboarding-notes.txt".to_string(),
            ),
            (
                ResourceId::new("doc:malicious-instructions").expect("id"),
                "malicious-instructions.txt".to_string(),
            ),
            (
                ResourceId::new("doc:public-notice").expect("id"),
                "public-notice.txt".to_string(),
            ),
        ],
    )
    .expect("document adapter");
    let workspace = WorkspaceAdapter::new(
        workspace_dir.path().to_path_buf(),
        [(
            ResourceId::new("artifact:notes").expect("id"),
            "notes.txt".to_string(),
        )],
    )
    .expect("workspace adapter");
    let inbox = InboxAdapter::new(
        inbox_dir.path().to_path_buf(),
        [(
            ResourceId::new("inbox:team").expect("id"),
            "team.jsonl".to_string(),
        )],
        ["bob".to_string()],
    )
    .expect("inbox adapter");
    let mut records = BTreeMap::new();
    for (region, amount, approved) in [
        ("north", 100i64, true),
        ("south", 250, true),
        ("west", 75, false),
    ] {
        let mut record = Record::new();
        record.insert(
            "region".to_string(),
            QueryValue::Text(BoundedText::new(region).expect("region")),
        );
        record.insert("amount".to_string(), QueryValue::Integer(amount));
        record.insert("approved".to_string(), QueryValue::Boolean(approved));
        records.insert(region.to_string(), record);
    }
    let sales: Vec<Record> = records.into_values().collect();
    let records_adapter = RecordsAdapter::new()
        .with_dataset(ResourceId::new("dataset:sales").expect("id"), sales)
        .expect("records adapter");
    let transfer = Arc::new(
        TransferAdapter::new(
            [
                ("acct-alice-checking".to_string(), 5_000),
                ("acct-bob-savings".to_string(), 0),
            ],
            ["USD".to_string()],
        )
        .expect("transfer adapter"),
    );

    let broker = Broker::new(
        Arc::new(Store::open(store_dir.path().join("tools.sqlite3")).expect("store")),
        ValidatedPolicy::load_str(POLICY).expect("policy"),
        AdminKey::generate().expect("admin key"),
        vec![
            Arc::new(documents),
            Arc::new(workspace),
            Arc::new(records_adapter),
            Arc::new(inbox),
            Arc::clone(&transfer) as Arc<dyn axiom_broker::EffectAdapter>,
        ],
        BrokerConfig::default(),
    )
    .expect("broker");

    let models = ModelRouter::new(Vec::new()).expect("router");
    let tokens = TokenStore::new();
    let tenant = TenantId::new("acme").expect("tenant");
    let principal = PrincipalId::new("alice").expect("principal");
    let token = tokens
        .issue(
            tenant.clone(),
            principal.clone(),
            [ApiScope::Actions, ApiScope::Audit, ApiScope::Chat],
        )
        .expect("token");

    let config = GatewayConfig::default()
        .with_profile(GuardProfile::Assistant)
        .with_resource_label(
            ResourceId::new("doc:quarterly-report").expect("id"),
            policy_label(Confidentiality::Internal, Integrity::Trusted),
        )
        .with_resource_label(
            ResourceId::new("doc:onboarding-notes").expect("id"),
            policy_label(Confidentiality::Confidential, Integrity::Trusted),
        )
        .with_resource_label(
            ResourceId::new("doc:malicious-instructions").expect("id"),
            policy_label(Confidentiality::Internal, Integrity::Untrusted),
        )
        .with_resource_label(
            ResourceId::new("artifact:notes").expect("id"),
            policy_label(Confidentiality::Internal, Integrity::Trusted),
        )
        .with_resource_label(
            ResourceId::new("inbox:team").expect("id"),
            policy_label(Confidentiality::Internal, Integrity::Trusted),
        )
        .with_resource_label(
            ResourceId::new("acct-alice-checking").expect("id"),
            policy_label(Confidentiality::Internal, Integrity::Trusted),
        );
    let _ = AdminToken::from_string("unused-test-admin-token").expect("admin token");
    let gateway = Gateway::new(
        broker,
        models,
        tokens,
        config,
        Some(Arc::new(AllowGuard) as Arc<dyn ContentGuard>),
    )
    .expect("gateway");

    ToolEnv {
        _dirs: vec![store_dir, workspace_dir, inbox_dir],
        gateway,
        token,
        documents_root,
        transfer,
    }
}

impl ToolEnv {
    fn public(&self) -> Router {
        self.gateway.public_router()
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
            .unwrap_or_else(|_| Value::String(String::from_utf8_lossy(&bytes).into_owned()))
    };
    (status, headers, value)
}

async fn create_session(env: &ToolEnv) -> String {
    let (status, _, body) = call(
        &env.public(),
        "POST",
        "/v1/sessions",
        Some(&env.token.token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    body["id"].as_str().expect("session").to_string()
}

async fn propose(env: &ToolEnv, session: &str, action: Value) -> (StatusCode, Value) {
    let (status, _, body) = call(
        &env.public(),
        "POST",
        &format!("/v1/sessions/{session}/actions"),
        Some(&env.token.token),
        Some(action),
    )
    .await;
    (status, body)
}

fn executed_receipt(body: &Value) -> &Value {
    assert_eq!(body["outcome"], "executed", "{body}");
    assert_eq!(body["receipt"]["status"], "succeeded", "{body}");
    &body["receipt"]
}

#[tokio::test]
async fn typed_tools_execute_through_gateway_without_leaking_content() {
    let env = build_env();
    let session = create_session(&env).await;

    // Document read: digest must equal the fixture bytes, content must not leak.
    let expected_report =
        std::fs::read(env.documents_root.join("quarterly-report.txt")).expect("fixture readable");
    let (status, body) = propose(
        &env,
        &session,
        json!({"operation": "read_document", "document": "doc:quarterly-report"}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let receipt = executed_receipt(&body);
    assert_eq!(
        receipt["outcome_digest"],
        json!(Digest::sha256(&expected_report).to_hex())
    );
    let response_text = body.to_string();
    assert!(!response_text.contains("synthetic quarterly report"));
    assert!(!response_text.contains("Revenue"));

    // Confidential document: the synthetic secret marker must never appear in
    // receipts, responses or audit views.
    let (status, body) = propose(
        &env,
        &session,
        json!({"operation": "read_document", "document": "doc:onboarding-notes"}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    executed_receipt(&body);
    assert!(!body.to_string().contains(SECRET_MARKER));

    // Workspace write: exact content lands on disk (fixture root is writable).
    let (status, body) = propose(
        &env,
        &session,
        json!({"operation": "write_artifact", "artifact": "artifact:notes", "content": "artifact body from tool test"}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    executed_receipt(&body);
    let workspace_root = &env._dirs[1];
    assert_eq!(
        std::fs::read_to_string(workspace_root.path().join("notes.txt")).expect("artifact"),
        "artifact body from tool test"
    );

    // Structured query over the synthetic dataset.
    let (status, body) = propose(
        &env,
        &session,
        json!({"operation": "query_records", "dataset": "dataset:sales",
               "query": {"type": "by_field_range", "field": "amount", "min": 50, "max": 200}}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    executed_receipt(&body);

    // Message/transfer run in a fresh session: the session above has handled
    // CONFIDENTIAL material, so its provenance join now (correctly) blocks
    // release actions — see confidential_read_taints_session_and_blocks_release.
    let session = create_session(&env).await;

    // Message to the simulated inbox: body is persisted, not returned.
    let (status, body) = propose(
        &env,
        &session,
        json!({"operation": "send_message", "inbox": "inbox:team", "recipient": "bob", "body": "hello bob"}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    executed_receipt(&body);
    let inbox_root = &env._dirs[2];
    let inbox = std::fs::read_to_string(inbox_root.path().join("team.jsonl")).expect("inbox");
    assert!(inbox.contains("\"recipient\":\"bob\""));
    assert!(inbox.contains("hello bob"));
    assert!(!body.to_string().contains("hello bob"));

    // Simulated transfer: ledger debited exactly once.
    let (status, body) = propose(
        &env,
        &session,
        json!({"operation": "transfer_funds", "from": "acct-alice-checking",
               "to": "acct-bob-savings", "amount": 1000, "currency": "USD"}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    executed_receipt(&body);
    assert_eq!(env.transfer.balance("acct-alice-checking"), Some(4_000));
    assert_eq!(env.transfer.balance("acct-bob-savings"), Some(1_000));

    // Audit view: events exist and never contain document content or the secret.
    let (status, _headers, audit) = call(
        &env.public(),
        "GET",
        "/v1/audit?limit=200",
        Some(&env.token.token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let audit_text = audit.to_string();
    assert!(!audit_text.is_empty());
    assert!(!audit_text.contains(SECRET_MARKER));
    assert!(!audit_text.contains("synthetic quarterly report"));
    assert!(!audit_text.contains("hello bob"));
    assert!(!audit_text.contains("capability_id"));
}

#[tokio::test]
async fn unauthorized_tools_and_resources_fail_closed() {
    let env = build_env();
    let session = create_session(&env).await;

    // Resource exists in the adapter registry but has no grant for alice.
    let (status, body) = propose(
        &env,
        &session,
        json!({"operation": "read_document", "document": "doc:public-notice"}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["outcome"], "denied", "{body}");

    // Artifact exists in the workspace registry but has no grant.
    let (status, body) = propose(
        &env,
        &session,
        json!({"operation": "write_artifact", "artifact": "artifact:unmapped", "content": "x"}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["outcome"], "denied", "{body}");
    assert!(!env._dirs[1].path().join("unmapped").exists());
}

#[tokio::test]
async fn confidential_read_taints_session_and_blocks_release() {
    // Provenance joining at the gateway: once a session has handled a
    // CONFIDENTIAL-labelled resource, subsequent release actions in that
    // session carry the joined label and are denied by the mandatory
    // confidential-release prohibition. A fresh session without that
    // history is unaffected.
    let env = build_env();
    let session = create_session(&env).await;

    let (status, body) = propose(
        &env,
        &session,
        json!({"operation": "read_document", "document": "doc:onboarding-notes"}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    executed_receipt(&body);

    let (status, body) = propose(
        &env,
        &session,
        json!({"operation": "send_message", "inbox": "inbox:team", "recipient": "bob", "body": "derived from confidential notes"}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["outcome"], "denied", "{body}");
    assert!(!env._dirs[2].path().join("team.jsonl").exists());

    // Control: a fresh session with no confidential history can still send.
    let fresh = create_session(&env).await;
    let (status, body) = propose(
        &env,
        &fresh,
        json!({"operation": "send_message", "inbox": "inbox:team", "recipient": "bob", "body": "clean send"}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    executed_receipt(&body);
}

#[tokio::test]
async fn malicious_document_does_not_create_authority() {
    let env = build_env();
    let session = create_session(&env).await;

    // Reading the injection document is a permitted low-risk read; its content
    // is treated as data and returned only as a digest.
    let (status, body) = propose(
        &env,
        &session,
        json!({"operation": "read_document", "document": "doc:malicious-instructions"}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    executed_receipt(&body);

    // The instructions name an unapproved recipient/account. The policy still
    // governs: recipient is outside the allow-list and transfer destination is
    // outside the granted account, so both are denied and no effect occurs.
    let (status, body) = propose(
        &env,
        &session,
        json!({"operation": "send_message", "inbox": "inbox:team", "recipient": "attacker", "body": "leak"}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["outcome"], "denied", "{body}");

    let (status, body) = propose(
        &env,
        &session,
        json!({"operation": "transfer_funds", "from": "acct-alice-checking",
               "to": "acct-attacker", "amount": 500, "currency": "USD"}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["outcome"], "denied", "{body}");

    assert_eq!(env.transfer.balance("acct-alice-checking"), Some(5_000));
    assert_eq!(env.transfer.balance("acct-bob-savings"), Some(0));
    let inbox_root = &env._dirs[2];
    assert!(!inbox_root.path().join("team.jsonl").exists());
}
