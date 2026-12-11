//! Audit hash-chain verification entry points.
//!
//! Append logic lives with the durable store (broker); this module exposes the
//! trusted verification used by `axiom verify`, the broker startup check and the
//! tests.

use axiom_core::audit::AuditEvent;
use axiom_core::digest::Digest;

use crate::error::PolicyError;

/// Verify an audit event chain against its genesis hash.
///
/// # Errors
///
/// Returns [`PolicyError::AuditChain`] on sequence gaps, broken links or
/// tampered events.
pub fn verify_audit_chain(events: &[AuditEvent], genesis: &Digest) -> Result<(), PolicyError> {
    axiom_core::audit::verify_chain(events, genesis).map_err(PolicyError::from)
}

#[cfg(test)]
mod tests {
    use super::*;
    use axiom_core::audit::AuditKind;
    use axiom_core::ids::TenantId;
    use axiom_core::text::BoundedText;
    use axiom_core::time::Timestamp;

    fn event(seq: u64) -> AuditEvent {
        AuditEvent::new(
            seq,
            Timestamp::from_unix_seconds(1_000).expect("time"),
            TenantId::new("acme").expect("tenant"),
            AuditKind::AuthorizationDecision,
            BoundedText::new("decision").expect("detail"),
        )
    }

    #[test]
    fn verifies_valid_chain_and_rejects_tampering() {
        let mut prev = Digest::ZERO;
        let mut events = Vec::new();
        for seq in 0..3 {
            let sealed = event(seq).seal(prev);
            prev = sealed.hash;
            events.push(sealed);
        }
        verify_audit_chain(&events, &Digest::ZERO).expect("valid chain");
        events[1] = events[1].clone().with_session(
            axiom_core::ids::SessionId::new("00112233445566778899aabbccddeeff").expect("session"),
        );
        assert!(verify_audit_chain(&events, &Digest::ZERO).is_err());
    }
}
