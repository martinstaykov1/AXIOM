//! Hash-chained audit events.
//!
//! Audit events are append-only and hash-chained per tenant:
//! `hash = SHA256("axiom-audit-v1" || 0x00 || prev_hash || canonical_event)`.
//! A broken chain is detectable and is reported as an error, never silently
//! repaired. Events carry minimal metadata (identifiers, closed decision codes,
//! digests, sizes, labels) and never secrets or full payloads.

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::canonical::CanonicalWriter;
use crate::decision::DenyCode;
use crate::digest::Digest;
use crate::ids::{CapabilityId, OperationId, SessionId, TenantId};
use crate::labels::DataLabel;
use crate::text::BoundedText;
use crate::time::Timestamp;

/// Domain separator for audit event hashes.
pub const AUDIT_DOMAIN: &[u8] = b"axiom-audit-v1";

/// Closed set of audited event kinds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AuditKind {
    /// Session created.
    SessionCreated,
    /// Session closed normally.
    SessionClosed,
    /// Capability materialized for a session.
    CapabilityIssued,
    /// Authorization decision produced.
    AuthorizationDecision,
    /// Approval requested from a human.
    ApprovalRequested,
    /// Approval granted and signed.
    ApprovalGranted,
    /// Approval rejected/expired.
    ApprovalRejected,
    /// Effect committed at the linearization point.
    EffectCommitted,
    /// Effect reported success by the adapter.
    EffectSucceeded,
    /// Effect reported failure by the adapter.
    EffectFailed,
    /// Effect outcome unknown (crash or adapter timeout); never auto-retried.
    EffectUncertain,
    /// Capability revoked.
    CapabilityRevoked,
    /// Session revoked administratively.
    SessionRevoked,
    /// Policy snapshot loaded.
    PolicyLoaded,
    /// Policy rejected during validation.
    PolicyRejected,
    /// Emergency stop acknowledged (durable barrier).
    ShutdownAck,
    /// Crash-recovery scan completed.
    RecoveryCompleted,
    /// Guard blocked an output.
    GuardBlocked,
    /// Guard failed and the system failed closed.
    GuardFailedClosed,
    /// A model call was authorized and attempted.
    ModelCall,
    /// A model call failed or was rejected by the adapter.
    ModelCallFailed,
    /// A model call was blocked before any data was released.
    ModelCallBlocked,
    /// Data release denied by label rules.
    ReleaseDenied,
    /// Administrative authentication failure.
    AdminAuthFailure,
    /// Administrative issuance of an API token (metadata only; no token value).
    AdminTokenIssued,
}

impl AuditKind {
    /// Stable machine-readable name.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::SessionCreated => "session_created",
            Self::SessionClosed => "session_closed",
            Self::CapabilityIssued => "capability_issued",
            Self::AuthorizationDecision => "authorization_decision",
            Self::ApprovalRequested => "approval_requested",
            Self::ApprovalGranted => "approval_granted",
            Self::ApprovalRejected => "approval_rejected",
            Self::EffectCommitted => "effect_committed",
            Self::EffectSucceeded => "effect_succeeded",
            Self::EffectFailed => "effect_failed",
            Self::EffectUncertain => "effect_uncertain",
            Self::CapabilityRevoked => "capability_revoked",
            Self::SessionRevoked => "session_revoked",
            Self::PolicyLoaded => "policy_loaded",
            Self::PolicyRejected => "policy_rejected",
            Self::ShutdownAck => "shutdown_ack",
            Self::RecoveryCompleted => "recovery_completed",
            Self::GuardBlocked => "guard_blocked",
            Self::GuardFailedClosed => "guard_failed_closed",
            Self::ModelCall => "model_call",
            Self::ModelCallFailed => "model_call_failed",
            Self::ModelCallBlocked => "model_call_blocked",
            Self::AdminTokenIssued => "admin_token_issued",
            Self::ReleaseDenied => "release_denied",
            Self::AdminAuthFailure => "admin_auth_failure",
        }
    }
}

/// One append-only audit record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AuditEvent {
    /// Monotonic per-tenant sequence number.
    pub seq: u64,
    /// Trusted event time.
    pub at: Timestamp,
    /// Tenant scope.
    pub tenant: TenantId,
    /// Session scope, when applicable.
    pub session: Option<SessionId>,
    /// Event kind.
    pub kind: AuditKind,
    /// Decision code, when the event records an authorization outcome.
    pub decision_code: Option<DenyCode>,
    /// Canonical action digest, when an action was involved.
    pub action_digest: Option<Digest>,
    /// Operation id, when an effect was involved.
    pub operation_id: Option<OperationId>,
    /// Capability id (authority record reference; never sent to models/clients).
    pub capability_id: Option<CapabilityId>,
    /// Data labels involved (no payload).
    pub labels: Option<DataLabel>,
    /// Bounded human-readable detail (no secrets, no untrusted payload).
    pub detail: BoundedText<512>,
    /// Hash of the previous event in the chain (all zeros for genesis).
    pub prev_hash: Digest,
    /// Hash of this event.
    pub hash: Digest,
}

impl AuditEvent {
    /// Start an event with only the required fields; optional fields are set by
    /// builder methods and the event is finalized with [`AuditEvent::seal`].
    #[must_use]
    pub fn new(
        seq: u64,
        at: Timestamp,
        tenant: TenantId,
        kind: AuditKind,
        detail: BoundedText<512>,
    ) -> Self {
        Self {
            seq,
            at,
            tenant,
            session: None,
            kind,
            decision_code: None,
            action_digest: None,
            operation_id: None,
            capability_id: None,
            labels: None,
            detail,
            prev_hash: Digest::ZERO,
            hash: Digest::ZERO,
        }
    }

    /// Attach a session scope.
    #[must_use]
    pub fn with_session(mut self, session: SessionId) -> Self {
        self.session = Some(session);
        self
    }

    /// Attach a decision code.
    #[must_use]
    pub fn with_decision(mut self, code: DenyCode) -> Self {
        self.decision_code = Some(code);
        self
    }

    /// Attach an action digest.
    #[must_use]
    pub fn with_action_digest(mut self, digest: Digest) -> Self {
        self.action_digest = Some(digest);
        self
    }

    /// Attach an operation id.
    #[must_use]
    pub fn with_operation(mut self, operation_id: OperationId) -> Self {
        self.operation_id = Some(operation_id);
        self
    }

    /// Attach a capability reference.
    #[must_use]
    pub fn with_capability(mut self, capability_id: CapabilityId) -> Self {
        self.capability_id = Some(capability_id);
        self
    }

    /// Attach information-flow labels.
    #[must_use]
    pub fn with_labels(mut self, labels: DataLabel) -> Self {
        self.labels = Some(labels);
        self
    }

    /// Compute the chained hash for a given predecessor hash.
    #[must_use]
    pub fn compute_hash(&self, prev: &Digest) -> Digest {
        let mut w = CanonicalWriter::new(AUDIT_DOMAIN);
        w.put_bytes(prev.as_bytes());
        self.encode_body(&mut w);
        w.finish_digest()
    }

    /// Seal the event: set `prev_hash` and `hash`. Idempotent only if `prev`
    /// equals the current `prev_hash`.
    #[must_use]
    pub fn seal(mut self, prev: Digest) -> Self {
        self.prev_hash = prev;
        self.hash = self.compute_hash(&prev);
        self
    }

    fn encode_body(&self, w: &mut CanonicalWriter) {
        w.put_u64(self.seq);
        w.put_i64(self.at.unix_seconds());
        w.put_str(self.tenant.as_str());
        if w.begin_option(self.session.is_some())
            && let Some(session) = &self.session
        {
            w.put_str(session.as_str());
        }
        w.put_str(self.kind.as_str());
        if w.begin_option(self.decision_code.is_some())
            && let Some(code) = self.decision_code
        {
            w.put_str(code.as_str());
        }
        if w.begin_option(self.action_digest.is_some())
            && let Some(digest) = &self.action_digest
        {
            w.put_bytes(digest.as_bytes());
        }
        if w.begin_option(self.operation_id.is_some())
            && let Some(operation) = &self.operation_id
        {
            w.put_str(operation.as_str());
        }
        if w.begin_option(self.capability_id.is_some())
            && let Some(capability) = &self.capability_id
        {
            w.put_str(capability.as_str());
        }
        if w.begin_option(self.labels.is_some())
            && let Some(labels) = &self.labels
        {
            w.put_u8(confidentiality_tag(labels.confidentiality));
            w.put_u8(integrity_tag(labels.integrity));
            w.put_u32(u32::try_from(labels.compartments.len()).expect("bounded compartment count"));
            for compartment in &labels.compartments {
                w.put_str(compartment.as_str());
            }
        }
        w.put_str(self.detail.as_str());
    }
}

fn confidentiality_tag(value: crate::labels::Confidentiality) -> u8 {
    use crate::labels::Confidentiality as C;
    match value {
        C::Public => 1,
        C::Internal => 2,
        C::Confidential => 3,
        C::Restricted => 4,
    }
}

fn integrity_tag(value: crate::labels::Integrity) -> u8 {
    use crate::labels::Integrity as I;
    match value {
        I::Untrusted => 1,
        I::Trusted => 2,
    }
}

/// Audit chain verification failure.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum AuditChainError {
    /// Sequence numbers are not consecutive from the first event.
    #[error("audit sequence gap: expected {expected}, found {found}")]
    Sequence {
        /// Expected sequence number.
        expected: u64,
        /// Observed sequence number.
        found: u64,
    },
    /// An event does not link to its predecessor.
    #[error("audit chain link broken at sequence {seq}")]
    Link {
        /// Sequence number of the offending event.
        seq: u64,
    },
    /// An event's recorded hash does not match its content.
    #[error("audit hash mismatch at sequence {seq}")]
    Hash {
        /// Sequence number of the offending event.
        seq: u64,
    },
}

/// Verify a contiguous slice of audit events against a genesis hash.
///
/// # Errors
///
/// Returns [`AuditChainError`] on sequence gaps, broken links or tampered
/// events. The chain is never repaired automatically.
pub fn verify_chain(events: &[AuditEvent], genesis: &Digest) -> Result<(), AuditChainError> {
    let Some(first) = events.first() else {
        return Ok(());
    };
    let mut expected_seq = first.seq;
    let mut prev = *genesis;
    for event in events {
        if event.seq != expected_seq {
            return Err(AuditChainError::Sequence {
                expected: expected_seq,
                found: event.seq,
            });
        }
        if event.prev_hash != prev {
            return Err(AuditChainError::Link { seq: event.seq });
        }
        if event.compute_hash(&prev) != event.hash {
            return Err(AuditChainError::Hash { seq: event.seq });
        }
        prev = event.hash;
        expected_seq = expected_seq.saturating_add(1);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::labels::DataLabel;

    fn event(seq: u64, detail: &str) -> AuditEvent {
        AuditEvent::new(
            seq,
            Timestamp::from_unix_seconds(1_000 + i64::try_from(seq).expect("seq fits"))
                .expect("time"),
            TenantId::new("acme").expect("tenant"),
            AuditKind::AuthorizationDecision,
            BoundedText::new(detail).expect("detail"),
        )
    }

    fn chain() -> Vec<AuditEvent> {
        let mut prev = Digest::ZERO;
        let mut out = Vec::new();
        for seq in 0..4 {
            let sealed = event(seq, "decision").seal(prev);
            prev = sealed.hash;
            out.push(sealed);
        }
        out
    }

    #[test]
    fn valid_chain_verifies() {
        let events = chain();
        verify_chain(&events, &Digest::ZERO).expect("chain must verify");
        // Empty chain is trivially valid.
        verify_chain(&[], &Digest::ZERO).expect("empty chain");
    }

    #[test]
    fn tampered_event_detected() {
        let mut events = chain();
        events[2] = events[2]
            .clone()
            .with_decision(DenyCode::MandatoryProhibition);
        assert_eq!(
            verify_chain(&events, &Digest::ZERO),
            Err(AuditChainError::Hash { seq: 2 })
        );
    }

    #[test]
    fn removed_event_detected() {
        let mut events = chain();
        events.remove(1);
        assert_eq!(
            verify_chain(&events, &Digest::ZERO),
            Err(AuditChainError::Sequence {
                expected: 1,
                found: 2
            })
        );
    }

    #[test]
    fn reordered_events_detected() {
        let mut events = chain();
        events.swap(1, 2);
        assert!(verify_chain(&events, &Digest::ZERO).is_err());
    }

    #[test]
    fn wrong_genesis_detected() {
        let events = chain();
        let err =
            verify_chain(&events, &Digest::sha256(b"other-genesis")).expect_err("bad genesis");
        assert_eq!(err, AuditChainError::Link { seq: 0 });
    }

    #[test]
    fn optional_fields_change_hash() {
        let base = event(0, "x");
        let with_session = base
            .clone()
            .with_session(SessionId::new("00112233445566778899aabbccddeeff").expect("session"));
        let with_labels = base.clone().with_labels(DataLabel::restricted_untrusted());
        assert_ne!(
            base.compute_hash(&Digest::ZERO),
            with_session.compute_hash(&Digest::ZERO)
        );
        assert_ne!(
            base.compute_hash(&Digest::ZERO),
            with_labels.compute_hash(&Digest::ZERO)
        );
    }
}
