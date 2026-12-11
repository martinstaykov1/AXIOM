//! Property-based tests for the authorization kernel, canonical encoding and
//! strict parsing. These complement the example-based unit tests.

use axiom_core::action::{Action, ActionProposal, ReadDocumentAction, WriteArtifactAction};
use axiom_core::authz::{AuthState, TrustedContext, authorize};
use axiom_core::capability::{
    Capability, CapabilityConstraints, CapabilityGrant, IssuanceContext, SessionSelector,
};
use axiom_core::digest::Digest;
use axiom_core::ids::{
    CapabilityId, DestinationId, GrantId, PrincipalId, ResourceId, SessionId, TenantId,
};
use axiom_core::labels::DataLabel;
use axiom_core::policy::{MandatoryRules, PolicySnapshot, PolicyVersion};
use axiom_core::session::{Principal, Session};
use axiom_core::text::BoundedText;
use axiom_core::time::Timestamp;
use proptest::prelude::*;

const SESSION: &str = "00112233445566778899aabbccddeeff";

fn tenant() -> TenantId {
    TenantId::new("acme").expect("tenant")
}
fn principal_id() -> PrincipalId {
    PrincipalId::new("alice").expect("principal")
}
fn session_id() -> SessionId {
    SessionId::new(SESSION).expect("session")
}
fn version() -> PolicyVersion {
    PolicyVersion::new(1).expect("version")
}
fn policy_digest() -> Digest {
    Digest::sha256(b"property-policy")
}

fn read_action(resource: &str) -> Action {
    Action::ReadDocument(ReadDocumentAction {
        document: ResourceId::new(resource).expect("resource"),
    })
}

fn capability(action: &Action, max_uses: u32, expires_at: i64) -> Capability {
    let grant = CapabilityGrant {
        id: GrantId::new("g-prop").expect("grant"),
        tenant: tenant(),
        principal: principal_id(),
        session: SessionSelector::Any,
        operation: action.kind(),
        resource: ResourceId::new(action.scope_resource()).expect("resource"),
        destination: DestinationId::new(action.destination()).expect("destination"),
        constraints: CapabilityConstraints::default(),
        expires_at: Timestamp::from_unix_seconds(expires_at).expect("time"),
        max_uses,
    };
    IssuanceContext {
        tenant: tenant(),
        principal: principal_id(),
        session: session_id(),
        policy_version: version(),
        policy_digest: policy_digest(),
        issued_at: Timestamp::from_unix_seconds(900).expect("time"),
        capability_id: CapabilityId::new("ab".repeat(32)).expect("capability id"),
    }
    .materialize(&grant)
    .expect("grant applies")
}

fn context(now: i64, tainted: bool) -> TrustedContext {
    TrustedContext {
        tenant: tenant(),
        principal: principal_id(),
        session: Session::new(
            session_id(),
            Principal::new(principal_id(), tenant()),
            Timestamp::from_unix_seconds(1).expect("time"),
            version(),
        ),
        policy_version: version(),
        policy_digest: policy_digest(),
        labels: DataLabel::internal_untrusted(),
        resource_label: None,
        control_tainted: tainted,
        now: Timestamp::from_unix_seconds(now).expect("time"),
    }
}

fn base_policy() -> PolicySnapshot {
    PolicySnapshot::new(
        version(),
        policy_digest(),
        MandatoryRules {
            forbid_operations: std::collections::BTreeSet::new(),
            require_approval_operations: std::collections::BTreeSet::new(),
            forbid_untrusted_control_effects: false,
            forbid_confidential_release: false,
            max_transfer_minor_units: 1_000_000,
            allowed_currencies: vec![
                axiom_core::action::CurrencyCode::new("USD").expect("currency"),
            ],
        },
    )
}

proptest! {
    /// The kernel is a deterministic function of its explicit inputs, and
    /// revocation/expiry/exhaustion/shutdown can never be widened away.
    #[test]
    fn authorize_deterministic_and_monotone(
        used in 0u32..10u32,
        max_uses in 0u32..10u32,
        shutdown in any::<bool>(),
        revoked in any::<bool>(),
        now in 900i64..1_100i64,
        expires in 950i64..1_100i64,
        tainted in any::<bool>(),
    ) {
        let action = read_action("doc:report");
        let mut state = AuthState::default();
        let cap = capability(&action, max_uses, expires);
        if revoked {
            state.revoked.insert(cap.id.clone());
        }
        state.used.insert(cap.id.clone(), used);
        state.capabilities.push(cap);
        state.shutdown_ack = shutdown;
        let ctx = context(now, tainted);
        let policy = base_policy();
        let proposal = ActionProposal { session: session_id(), action };

        let first = authorize(&ctx, &policy, &proposal, &state);
        let second = authorize(&ctx, &policy, &proposal, &state);
        prop_assert_eq!(&first, &second);

        if shutdown {
            prop_assert!(!first.is_allow(), "shutdown must prevent effects");
        }
        if revoked {
            prop_assert!(!first.is_allow(), "revoked capability must not authorize");
        }
        if used >= max_uses {
            prop_assert!(!first.is_allow(), "exhausted capability must not authorize");
        }
        if now >= expires {
            prop_assert!(!first.is_allow(), "expired capability must not authorize");
        }
    }

    /// Canonical action encoding is deterministic and injective on content.
    #[test]
    fn canonical_encoding_deterministic_and_injective(
        a in "[\\PC]{0,60}",
        b in "[\\PC]{0,60}",
    ) {
        let Ok(content_a) = BoundedText::<100_000>::new(a.clone()) else { return Ok(()); };
        let Ok(content_b) = BoundedText::<100_000>::new(b.clone()) else { return Ok(()); };
        let artifact = ResourceId::new("artifact:out").expect("resource");
        let action_a = Action::WriteArtifact(WriteArtifactAction {
            artifact: artifact.clone(),
            content: content_a.clone(),
        });
        let action_b = Action::WriteArtifact(WriteArtifactAction {
            artifact,
            content: content_b.clone(),
        });
        prop_assert_eq!(action_a.canonical_bytes(), action_a.canonical_bytes());
        prop_assert_eq!(action_a.digest(), action_a.digest());
        if content_a.as_str() != content_b.as_str() {
            prop_assert_ne!(action_a.digest(), action_b.digest());
        }
    }

    /// Unknown extra fields are always rejected, whatever their name/value.
    #[test]
    fn unknown_fields_rejected(
        extra in "[a-z][a-z0-9_]{0,20}",
        value in "[a-zA-Z0-9 ._-]{0,20}",
    ) {
        prop_assume!(extra != "operation" && extra != "document");
        let json = format!(
            r#"{{"operation":"read_document","document":"doc:x","{extra}":"{value}"}}"#
        );
        prop_assert!(serde_json::from_str::<Action>(&json).is_err());
    }

    /// Oversized resource identifiers are rejected, not truncated.
    #[test]
    fn oversize_resource_ids_rejected(document in "[a-z0-9]{129,260}") {
        prop_assert!(ResourceId::new(document).is_err());
    }

    /// Arbitrary strings pasted into the JSON boundary never panic the parser.
    #[test]
    fn arbitrary_json_input_never_panics(payload in "[\\PC\\s]{0,200}") {
        let escaped = serde_json::to_string(&payload).expect("json string");
        let json = format!(
            r#"{{"session":"{SESSION}","action":{{"operation":"read_document","document":{escaped}}}}}"#
        );
        let _ = serde_json::from_str::<ActionProposal>(&json);
    }

    /// Truncations of a valid proposal JSON document must never panic and must
    /// either parse to a valid proposal or be rejected.
    #[test]
    fn truncated_proposal_json_is_handled_total(
        cut_ratio in 0u8..=100u8,
        extra in "[\\n\\t {}:,\"a-z0-9]{0,40}",
    ) {
        let valid = format!(
            r#"{{"session":"{SESSION}","action":{{"operation":"send_message","inbox":"inbox:team","recipient":"bob","body":"hello"}}}}"#
        );
        let cut = (valid.chars().count() * usize::from(cut_ratio)) / 100;
        let truncated: String = valid.chars().take(cut).collect();
        let input = format!("{truncated}{extra}");
        let parsed = serde_json::from_str::<ActionProposal>(&input);
        if let Ok(proposal) = parsed {
            prop_assert!(proposal.validate().is_ok());
            let _ = proposal.action.digest();
        }
    }
}
