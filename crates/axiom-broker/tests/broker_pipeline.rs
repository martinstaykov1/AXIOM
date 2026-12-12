//! Broker integration tests: execution pipeline, approvals, revocation,
//! emergency stop, crash recovery, concurrency and audit integrity.
//!
//! These tests use real SQLite storage (temp files or in-memory), real
//! capability records and a deterministic test adapter. No mocks replace the
//! authorization kernel or the store.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use axiom_broker::{
    AdapterFailure, Broker, BrokerConfig, BrokerError, EffectAdapter, EffectOutcome, EffectRequest,
    ProposalResult, Reversibility, Store, TrustedInput,
};
use axiom_core::action::{Action, ReadDocumentAction, SendMessageAction};
use axiom_core::audit::AuditKind;
use axiom_core::digest::Digest;
use axiom_core::ids::{PrincipalId, ResourceId, SessionId, TenantId};
use axiom_core::labels::DataLabel;
use axiom_core::receipt::ReceiptStatus;
use axiom_core::text::BoundedText;
use axiom_core::time::Timestamp;
use axiom_policy::{AdminKey, ValidatedPolicy};

// ---------------------------------------------------------------------------
// Fixtures
// ---------------------------------------------------------------------------

const T0: i64 = 1_796_947_200; // 2026-12-11T00:00:00Z

fn at(offset: i64) -> Timestamp {
    Timestamp::from_unix_seconds(T0 + offset).expect("timestamp")
}

fn policy(version: u64, grant_max_uses: u32) -> ValidatedPolicy {
    let text = format!(
        r#"
schema = 1
policy_version = {version}

[mandatory]
require_approval_operations = ["send_message"]
forbid_untrusted_control_effects = false
forbid_confidential_release = false
max_transfer_minor_units = 1000
allowed_currencies = ["USD"]

[[grants]]
id = "g-read"
tenant = "acme"
principal = "alice"
session = "any"
operation = "read_document"
resource = "doc:report"
destination = "documents"
expires_at = "2030-01-01T00:00:00Z"
max_uses = {grant_max_uses}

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

[[grants]]
id = "g-query"
tenant = "acme"
principal = "bob"
session = "any"
operation = "read_document"
resource = "doc:report"
destination = "documents"
expires_at = "2030-01-01T00:00:00Z"
max_uses = 5
"#
    );
    ValidatedPolicy::load_str(&text).expect("test policy must validate")
}

#[derive(Clone, Copy, Debug)]
enum Behavior {
    Succeed,
    Fail,
    Sleep(u64),
}

struct TestAdapter {
    destination: &'static str,
    reversibility: Reversibility,
    behavior: Mutex<Behavior>,
    calls: AtomicUsize,
}

impl TestAdapter {
    fn new(
        destination: &'static str,
        behavior: Behavior,
        reversibility: Reversibility,
    ) -> Arc<Self> {
        Arc::new(Self {
            destination,
            reversibility,
            behavior: Mutex::new(behavior),
            calls: AtomicUsize::new(0),
        })
    }

    fn set_behavior(&self, behavior: Behavior) {
        *self.behavior.lock().expect("behavior lock") = behavior;
    }

    fn calls(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }
}

#[async_trait]
impl EffectAdapter for TestAdapter {
    fn destination(&self) -> &str {
        self.destination
    }

    fn reversibility(&self) -> Reversibility {
        self.reversibility
    }

    async fn execute(&self, request: EffectRequest) -> Result<EffectOutcome, AdapterFailure> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        let behavior = *self.behavior.lock().expect("behavior lock");
        match behavior {
            Behavior::Succeed => Ok(EffectOutcome {
                outcome_digest: Digest::sha256(request.operation_id.as_str().as_bytes()),
                detail: BoundedText::new("test effect succeeded").expect("bounded"),
            }),
            Behavior::Fail => Err(AdapterFailure::new("test adapter failure")),
            Behavior::Sleep(ms) => {
                tokio::time::sleep(Duration::from_millis(ms)).await;
                Ok(EffectOutcome {
                    outcome_digest: Digest::sha256(b"late effect"),
                    detail: BoundedText::new("test effect completed late").expect("bounded"),
                })
            }
        }
    }
}

struct Env {
    _dir: tempfile::TempDir,
    store: Arc<Store>,
    broker: Broker,
    read_adapter: Arc<TestAdapter>,
    send_adapter: Arc<TestAdapter>,
}

impl Env {
    fn new(config: BrokerConfig) -> Self {
        Self::with_policy(policy(3, 2), config)
    }

    fn with_policy(policy: ValidatedPolicy, config: BrokerConfig) -> Self {
        let dir = tempfile::tempdir().expect("tempdir");
        let db = dir.path().join("axiom.sqlite3");
        let store = Arc::new(Store::open(&db).expect("open store"));
        let read_adapter =
            TestAdapter::new("documents", Behavior::Succeed, Reversibility::Reversible);
        let send_adapter =
            TestAdapter::new("inbox", Behavior::Succeed, Reversibility::Irreversible);
        let admin_key = AdminKey::generate().expect("admin key");
        let broker = Broker::new(
            store.clone(),
            policy,
            admin_key,
            vec![read_adapter.clone(), send_adapter.clone()],
            config,
        )
        .expect("broker");
        Self {
            _dir: dir,
            store,
            broker,
            read_adapter,
            send_adapter,
        }
    }

    fn tenant(&self) -> TenantId {
        TenantId::new("acme").expect("tenant")
    }

    fn principal(&self) -> PrincipalId {
        PrincipalId::new("alice").expect("principal")
    }

    fn create_session(&self) -> SessionId {
        self.broker
            .create_session(&self.tenant(), &self.principal(), at(0))
            .expect("create session")
            .id
    }

    fn input() -> TrustedInput {
        TrustedInput {
            context_labels: DataLabel::internal_untrusted(),
            resource_label: Some(DataLabel::internal_untrusted()),
            control_tainted: false,
        }
    }

    fn read_action(&self, document: &str) -> Action {
        Action::ReadDocument(ReadDocumentAction {
            document: ResourceId::new(document).expect("resource"),
        })
    }

    fn send_action(&self, recipient: &str) -> Action {
        Action::SendMessage(SendMessageAction {
            inbox: ResourceId::new("inbox:team").expect("inbox"),
            recipient: axiom_core::ids::RecipientId::new(recipient).expect("recipient"),
            body: BoundedText::new("hello from the test").expect("body"),
        })
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[tokio::test]
async fn allowed_action_executes_and_records_receipt() {
    let env = Env::new(BrokerConfig::default());
    let session = env.create_session();
    let result = env
        .broker
        .propose(
            &session,
            env.read_action("doc:report"),
            Env::input(),
            at(10),
        )
        .await
        .expect("propose");
    let ProposalResult::Executed(receipt) = result else {
        panic!("expected execution, got {result:?}");
    };
    assert_eq!(receipt.status, ReceiptStatus::Succeeded);
    assert_eq!(env.read_adapter.calls(), 1);
    assert!(receipt.outcome_digest.is_some());
    assert!(receipt.completed_at.is_some());

    // Capability use was consumed exactly once.
    let caps = env
        .store
        .capabilities_for_session(&session)
        .expect("capabilities");
    assert_eq!(caps[0].uses, 1);
    // Receipt is durable and readable through the broker.
    let stored = env
        .broker
        .receipt(&receipt.operation_id)
        .expect("receipt lookup")
        .expect("receipt exists");
    assert_eq!(stored.status, ReceiptStatus::Succeeded);
    // Audit chain verifies.
    env.broker
        .verify_audit_chain(&env.tenant())
        .expect("audit chain");
    let kinds: Vec<AuditKind> = env
        .broker
        .audit_events(&env.tenant(), 0, 1_000)
        .expect("audit")
        .into_iter()
        .map(|event| event.kind)
        .collect();
    assert!(kinds.contains(&AuditKind::SessionCreated));
    assert!(kinds.contains(&AuditKind::CapabilityIssued));
    assert!(kinds.contains(&AuditKind::AuthorizationDecision));
    assert!(kinds.contains(&AuditKind::EffectCommitted));
    assert!(kinds.contains(&AuditKind::EffectSucceeded));
}

#[tokio::test]
async fn unknown_resource_is_denied_without_adapter_call() {
    let env = Env::new(BrokerConfig::default());
    let session = env.create_session();
    let result = env
        .broker
        .propose(
            &session,
            env.read_action("doc:secret"),
            Env::input(),
            at(10),
        )
        .await
        .expect("propose");
    assert!(matches!(
        result,
        ProposalResult::Denied {
            code: axiom_core::decision::DenyCode::CapabilityMissing
        }
    ));
    assert_eq!(env.read_adapter.calls(), 0);
    let caps = env
        .store
        .capabilities_for_session(&session)
        .expect("capabilities");
    assert_eq!(caps[0].uses, 0);
}

#[tokio::test]
async fn capability_usage_limit_is_enforced() {
    let env = Env::new(BrokerConfig::default());
    let session = env.create_session();
    for _ in 0..2 {
        let result = env
            .broker
            .propose(
                &session,
                env.read_action("doc:report"),
                Env::input(),
                at(10),
            )
            .await
            .expect("propose");
        assert!(matches!(result, ProposalResult::Executed(_)));
    }
    let result = env
        .broker
        .propose(
            &session,
            env.read_action("doc:report"),
            Env::input(),
            at(10),
        )
        .await
        .expect("propose");
    assert!(matches!(
        result,
        ProposalResult::Denied {
            code: axiom_core::decision::DenyCode::CapabilityExhausted
        }
    ));
    assert_eq!(env.read_adapter.calls(), 2);
}

#[tokio::test]
async fn approval_flow_requires_and_then_executes() {
    let env = Env::new(BrokerConfig::default());
    let session = env.create_session();
    let action = env.send_action("bob");

    let first = env
        .broker
        .propose(&session, action.clone(), Env::input(), at(10))
        .await
        .expect("propose");
    let ProposalResult::ApprovalRequired { request } = first else {
        panic!("expected approval requirement, got {first:?}");
    };
    assert_eq!(env.send_adapter.calls(), 0);
    assert_eq!(env.broker.status().expect("status").pending_approvals, 1);

    // Approval must be signed by the admin plane.
    let approval = env
        .broker
        .approve_request(
            &request.request_id,
            &PrincipalId::new("operator").expect("operator"),
            at(20),
        )
        .expect("approve");
    assert_eq!(
        approval.binding.action_digest,
        request.challenge.action_digest
    );

    let second = env
        .broker
        .propose(&session, action.clone(), Env::input(), at(30))
        .await
        .expect("propose");
    let ProposalResult::Executed(receipt) = second else {
        panic!("expected execution after approval, got {second:?}");
    };
    assert_eq!(receipt.status, ReceiptStatus::Succeeded);
    assert!(receipt.approval_id.is_some());
    assert_eq!(env.send_adapter.calls(), 1);

    // Approval is single-use: another attempt requires a new approval.
    let third = env
        .broker
        .propose(&session, action, Env::input(), at(40))
        .await
        .expect("propose");
    assert!(matches!(third, ProposalResult::ApprovalRequired { .. }));
    assert_eq!(env.send_adapter.calls(), 1);
    env.broker
        .verify_audit_chain(&env.tenant())
        .expect("audit chain");
}

#[tokio::test]
async fn tampered_approval_mac_is_not_accepted() {
    // Defence in depth: an approval record whose MAC does not verify under
    // the broker's admin key (e.g. forged or tampered in the store) must be
    // ignored by the production path — the kernel must never see it as a
    // valid approval.
    let env = Env::new(BrokerConfig::default());
    let session = env.create_session();
    let action = env.send_action("bob");

    let first = env
        .broker
        .propose(&session, action.clone(), Env::input(), at(10))
        .await
        .expect("propose");
    let ProposalResult::ApprovalRequired { request } = first else {
        panic!("expected approval requirement, got {first:?}");
    };
    env.broker
        .approve_request(
            &request.request_id,
            &PrincipalId::new("operator").expect("operator"),
            at(20),
        )
        .expect("approve");

    // Tamper with the stored approval MAC directly in SQLite.
    let db_path = env._dir.path().join("axiom.sqlite3");
    let conn = rusqlite::Connection::open(&db_path).expect("open db");
    let (row_id, data_json): (String, String) = conn
        .query_row("SELECT id, data_json FROM approvals", [], |row| {
            Ok((row.get(0)?, row.get(1)?))
        })
        .expect("approval row");
    let mut value: serde_json::Value = serde_json::from_str(&data_json).expect("approval json");
    value["mac"] = serde_json::json!("0".repeat(64));
    conn.execute(
        "UPDATE approvals SET data_json = ?1 WHERE id = ?2",
        rusqlite::params![value.to_string(), row_id],
    )
    .expect("tamper mac");
    drop(conn);

    let second = env
        .broker
        .propose(&session, action, Env::input(), at(30))
        .await
        .expect("propose");
    assert!(
        matches!(second, ProposalResult::ApprovalRequired { .. }),
        "tampered approval must not execute (got {second:?})"
    );
    assert_eq!(env.send_adapter.calls(), 0);
}

#[tokio::test]
async fn approval_must_match_the_exact_action() {
    let env = Env::new(BrokerConfig::default());
    let session = env.create_session();

    // Request approval for sending to bob.
    let first = env
        .broker
        .propose(&session, env.send_action("bob"), Env::input(), at(10))
        .await
        .expect("propose");
    let ProposalResult::ApprovalRequired { request } = first else {
        panic!("expected approval requirement");
    };
    env.broker
        .approve_request(
            &request.request_id,
            &PrincipalId::new("operator").expect("operator"),
            at(20),
        )
        .expect("approve");

    // Proposing the same recipient but different content must not consume it:
    // the approval is bound to the exact canonical action digest.
    let mut different = match env.send_action("bob") {
        Action::SendMessage(message) => message,
        _ => unreachable!("send_action returns SendMessage"),
    };
    different.body = BoundedText::new("different body").expect("body");
    let redirected = env
        .broker
        .propose(
            &session,
            Action::SendMessage(different),
            Env::input(),
            at(30),
        )
        .await
        .expect("propose");
    assert!(matches!(
        redirected,
        ProposalResult::ApprovalRequired { .. }
    ));
    assert_eq!(env.send_adapter.calls(), 0);
}

#[tokio::test]
async fn expired_approval_request_cannot_be_signed() {
    let env = Env::new(BrokerConfig::default());
    let session = env.create_session();
    let first = env
        .broker
        .propose(&session, env.send_action("bob"), Env::input(), at(10))
        .await
        .expect("propose");
    let ProposalResult::ApprovalRequired { request } = first else {
        panic!("expected approval requirement");
    };
    // 300 s TTL: one second past expiry.
    let late = Timestamp::from_unix_seconds(request.expires_at.unix_seconds() + 1).expect("time");
    assert!(matches!(
        env.broker.approve_request(
            &request.request_id,
            &PrincipalId::new("operator").expect("operator"),
            late
        ),
        Err(BrokerError::ApprovalRequestExpired)
    ));
}

#[tokio::test]
async fn session_revocation_prevents_execution() {
    let env = Env::new(BrokerConfig::default());
    let session = env.create_session();
    env.broker.revoke_session(&session, at(20)).expect("revoke");
    let result = env
        .broker
        .propose(
            &session,
            env.read_action("doc:report"),
            Env::input(),
            at(30),
        )
        .await
        .expect("propose");
    assert!(matches!(
        result,
        ProposalResult::Denied {
            code: axiom_core::decision::DenyCode::SessionInvalid
        }
    ));
    assert_eq!(env.read_adapter.calls(), 0);
}

#[tokio::test]
async fn emergency_stop_prevents_new_effects() {
    let env = Env::new(BrokerConfig::default());
    let session = env.create_session();
    env.broker.emergency_stop(at(20)).expect("stop");
    let result = env
        .broker
        .propose(
            &session,
            env.read_action("doc:report"),
            Env::input(),
            at(30),
        )
        .await
        .expect("propose");
    assert!(matches!(
        result,
        ProposalResult::Denied {
            code: axiom_core::decision::DenyCode::Shutdown
        }
    ));
    assert_eq!(env.read_adapter.calls(), 0);
    let status = env.broker.status().expect("status");
    assert!(status.shutdown_ack);
    assert!(status.revocation_epoch >= 1);
}

#[tokio::test]
async fn missing_adapter_fails_closed_without_committing() {
    let dir = tempfile::tempdir().expect("tempdir");
    let store = Arc::new(Store::open(dir.path().join("a.sqlite3")).expect("store"));
    let admin_key = AdminKey::generate().expect("admin key");
    let broker = Broker::new(
        store.clone(),
        policy(3, 2),
        admin_key,
        Vec::new(), // no adapters registered
        BrokerConfig::default(),
    )
    .expect("broker");
    let session = broker
        .create_session(
            &TenantId::new("acme").expect("t"),
            &PrincipalId::new("alice").expect("p"),
            at(0),
        )
        .expect("session");
    let result = broker
        .propose(
            &session.id,
            Action::ReadDocument(ReadDocumentAction {
                document: ResourceId::new("doc:report").expect("resource"),
            }),
            Env::input(),
            at(10),
        )
        .await;
    assert!(matches!(result, Err(BrokerError::NoAdapter(_))));
    // No authority was consumed and no receipt exists.
    let caps = store
        .capabilities_for_session(&session.id)
        .expect("capabilities");
    assert_eq!(caps[0].uses, 0);
    assert_eq!(broker.status().expect("status").uncertain_receipts, 0);
}

#[tokio::test]
async fn adapter_failure_finalizes_and_is_not_retried_automatically() {
    let env = Env::new(BrokerConfig::default());
    let session = env.create_session();
    env.read_adapter.set_behavior(Behavior::Fail);
    let result = env
        .broker
        .propose(
            &session,
            env.read_action("doc:report"),
            Env::input(),
            at(10),
        )
        .await
        .expect("propose");
    let ProposalResult::Executed(receipt) = result else {
        panic!("expected executed outcome record");
    };
    assert_eq!(receipt.status, ReceiptStatus::Failed);
    assert_eq!(env.read_adapter.calls(), 1);
    // Recovery never retries; nothing is uncertain here (definite failure).
    let report = env.broker.recover(at(20)).expect("recover");
    assert!(report.uncertain_operations.is_empty());
    assert_eq!(env.read_adapter.calls(), 1);
}

#[tokio::test]
async fn adapter_timeout_leaves_uncertain_outcome_and_recovery_preserves_it() {
    let config = BrokerConfig {
        adapter_timeout: Duration::from_millis(50),
        ..BrokerConfig::default()
    };
    let env = Env::new(config);
    let session = env.create_session();
    env.read_adapter.set_behavior(Behavior::Sleep(2_000));
    let result = env
        .broker
        .propose(
            &session,
            env.read_action("doc:report"),
            Env::input(),
            at(10),
        )
        .await
        .expect("propose");
    let ProposalResult::Executed(receipt) = result else {
        panic!("expected uncertain receipt");
    };
    assert_eq!(receipt.status, ReceiptStatus::Uncertain);

    let report = env.broker.recover(at(20)).expect("recover");
    assert_eq!(
        report.uncertain_operations,
        vec![receipt.operation_id.clone()]
    );
    let stored = env
        .broker
        .receipt(&receipt.operation_id)
        .expect("lookup")
        .expect("exists");
    assert_eq!(stored.status, ReceiptStatus::Uncertain);
    assert!(env.broker.status().expect("status").uncertain_receipts >= 1);
    env.broker
        .verify_audit_chain(&env.tenant())
        .expect("audit chain");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn concurrent_proposals_consume_a_single_use_capability_once() {
    let env = Env::with_policy(policy(3, 1), BrokerConfig::default());
    let session = env.create_session();
    let mut tasks = Vec::new();
    for _ in 0..8 {
        let broker = env.broker.clone();
        let session = session.clone();
        tasks.push(tokio::spawn(async move {
            broker
                .propose(
                    &session,
                    Action::ReadDocument(ReadDocumentAction {
                        document: ResourceId::new("doc:report").expect("resource"),
                    }),
                    TrustedInput {
                        context_labels: DataLabel::internal_untrusted(),
                        resource_label: Some(DataLabel::internal_untrusted()),
                        control_tainted: false,
                    },
                    at(10),
                )
                .await
        }));
    }
    let mut executed = 0;
    let mut denied = 0;
    for task in tasks {
        match task.await.expect("join").expect("propose") {
            ProposalResult::Executed(_) => executed += 1,
            ProposalResult::Denied { .. } => denied += 1,
            ProposalResult::ApprovalRequired { .. } => panic!("unexpected approval"),
        }
    }
    assert_eq!(
        executed, 1,
        "exactly one proposal may consume the capability"
    );
    assert_eq!(denied, 7);
    assert_eq!(env.read_adapter.calls(), 1);
    let caps = env
        .store
        .capabilities_for_session(&session)
        .expect("capabilities");
    assert_eq!(caps[0].uses, 1);
}

#[tokio::test]
async fn cross_tenant_sessions_get_no_foreign_authority() {
    let env = Env::new(BrokerConfig::default());
    let globex = TenantId::new("globex").expect("tenant");
    let mallory = PrincipalId::new("alice").expect("principal");
    // Same principal id in another tenant must receive no acme grants.
    let foreign_session = env
        .broker
        .create_session(&globex, &mallory, at(0))
        .expect("session");
    let result = env
        .broker
        .propose(
            &foreign_session.id,
            env.read_action("doc:report"),
            Env::input(),
            at(10),
        )
        .await
        .expect("propose");
    assert!(matches!(result, ProposalResult::Denied { .. }));
    // Per-tenant audit chains are independent and verify.
    env.broker
        .verify_audit_chain(&globex)
        .expect("foreign tenant chain");
    env.broker
        .verify_audit_chain(&env.tenant())
        .expect("acme chain");
}

#[tokio::test]
async fn policy_reload_closes_existing_sessions() {
    let env = Env::new(BrokerConfig::default());
    let session = env.create_session();
    env.broker
        .reload_policy(policy(4, 2), at(20))
        .expect("reload");
    let result = env
        .broker
        .propose(
            &session,
            env.read_action("doc:report"),
            Env::input(),
            at(30),
        )
        .await
        .expect("propose");
    assert!(matches!(
        result,
        ProposalResult::Denied {
            code: axiom_core::decision::DenyCode::SessionInvalid
        }
    ));
    assert_eq!(env.broker.status().expect("status").policy_version.get(), 4);
    env.broker
        .verify_audit_chain(&env.tenant())
        .expect("audit chain");
}

#[tokio::test]
async fn status_reports_consistent_counts() {
    let env = Env::new(BrokerConfig::default());
    let session = env.create_session();
    let result = env
        .broker
        .propose(
            &session,
            env.read_action("doc:report"),
            Env::input(),
            at(10),
        )
        .await
        .expect("propose");
    assert!(matches!(result, ProposalResult::Executed(_)));
    let status = env.broker.status().expect("status");
    assert_eq!(status.sessions, 1);
    assert_eq!(status.active_sessions, 1);
    assert_eq!(status.pending_approvals, 0);
    assert_eq!(status.uncertain_receipts, 0);
    assert!(status.adapters.contains(&"documents".to_string()));
    assert!(status.adapters.contains(&"inbox".to_string()));
}
