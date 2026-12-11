//! Human approval records.
//!
//! An approval is **bound** to exactly one canonical action, session, policy
//! version and policy digest, and carries a single-use nonce and expiry. The
//! MAC is HMAC-SHA256 under the broker's admin key and is verified by the
//! broker before the record is passed to [`crate::authz::authorize`] (the pure
//! authorization kernel validates binding/expiry/usage but does not hold keys).
//!
//! Replayed, redirected, expired or modified approvals therefore fail closed.

use serde::{Deserialize, Serialize};

use crate::canonical::CanonicalWriter;
use crate::digest::{Digest, MacTag, Nonce};
use crate::ids::{ApprovalId, PrincipalId, SessionId};
use crate::policy::PolicyVersion;
use crate::time::Timestamp;

/// Domain separator for approval binding digests.
pub const APPROVAL_BINDING_DOMAIN: &[u8] = b"axiom-approval-binding-v1";

/// Domain separator the broker uses when computing the approval MAC.
pub const APPROVAL_MAC_DOMAIN: &[u8] = b"axiom-approval-mac-v1";

/// The exact tuple a human approval authorizes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ApprovalBinding {
    /// Session the approval belongs to.
    pub session: SessionId,
    /// Digest of the exact canonical action.
    pub action_digest: Digest,
    /// Policy version in force.
    pub policy_version: PolicyVersion,
    /// Policy document digest.
    pub policy_digest: Digest,
    /// Single-use nonce generated when the approval request was recorded.
    pub nonce: Nonce,
    /// Absolute approval expiry.
    pub expires_at: Timestamp,
}

impl ApprovalBinding {
    /// Deterministic digest of the binding (used as the MAC message).
    #[must_use]
    pub fn digest(&self) -> Digest {
        let mut w = CanonicalWriter::new(APPROVAL_BINDING_DOMAIN);
        w.put_str(self.session.as_str());
        w.put_bytes(self.action_digest.as_bytes());
        w.put_u64(self.policy_version.get());
        w.put_bytes(self.policy_digest.as_bytes());
        w.put_bytes(self.nonce.as_bytes());
        w.put_i64(self.expires_at.unix_seconds());
        w.finish_digest()
    }
}

/// A human approval, MACed by the trusted administrative plane.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Approval {
    /// Random approval identifier.
    pub id: ApprovalId,
    /// Exact binding authorized.
    pub binding: ApprovalBinding,
    /// Human approver identity (authenticated via the admin plane).
    pub approved_by: PrincipalId,
    /// Trusted signing time.
    pub approved_at: Timestamp,
    /// HMAC-SHA256(admin_key, domain || binding): unforgeable without the key.
    pub mac: MacTag,
}

impl Approval {
    /// True if this approval is structurally bound to the given proposal and
    /// policy snapshot. MAC verification is performed by the broker first.
    #[must_use]
    pub fn binds(
        &self,
        session: &SessionId,
        action_digest: &Digest,
        policy_version: PolicyVersion,
        policy_digest: &Digest,
    ) -> bool {
        self.binding.session == *session
            && self.binding.action_digest == *action_digest
            && self.binding.policy_version == policy_version
            && self.binding.policy_digest == *policy_digest
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn binding() -> ApprovalBinding {
        ApprovalBinding {
            session: SessionId::new("00112233445566778899aabbccddeeff").expect("session"),
            action_digest: Digest::sha256(b"action"),
            policy_version: PolicyVersion::new(3).expect("version"),
            policy_digest: Digest::sha256(b"policy"),
            nonce: Nonce::from_bytes([9u8; 32]),
            expires_at: Timestamp::from_unix_seconds(5_000).expect("time"),
        }
    }

    #[test]
    fn binding_digest_is_deterministic() {
        let a = binding();
        let b = binding();
        assert_eq!(a.digest(), b.digest());
    }

    #[test]
    fn binding_digest_changes_on_any_field() {
        let base = binding();
        let base_digest = base.digest();

        let mut other = base.clone();
        other.action_digest = Digest::sha256(b"other-action");
        assert_ne!(other.digest(), base_digest);

        let mut other = base.clone();
        other.session = SessionId::new("ffffffffffffffffffffffffffffffff").expect("session");
        assert_ne!(other.digest(), base_digest);

        let mut other = base.clone();
        other.policy_version = PolicyVersion::new(4).expect("version");
        assert_ne!(other.digest(), base_digest);

        let mut other = base.clone();
        other.policy_digest = Digest::sha256(b"other-policy");
        assert_ne!(other.digest(), base_digest);

        let mut other = base.clone();
        other.nonce = Nonce::from_bytes([10u8; 32]);
        assert_ne!(other.digest(), base_digest);

        let mut other = base.clone();
        other.expires_at = Timestamp::from_unix_seconds(6_000).expect("time");
        assert_ne!(other.digest(), base_digest);
    }

    #[test]
    fn binds_rejects_redirected_approval() {
        let action = Digest::sha256(b"action");
        let policy_digest = Digest::sha256(b"policy");
        let approval = Approval {
            id: ApprovalId::new("cd".repeat(32)).expect("approval"),
            binding: binding(),
            approved_by: PrincipalId::new("operator").expect("principal"),
            approved_at: Timestamp::from_unix_seconds(4_000).expect("time"),
            mac: MacTag::from_mac_bytes([3u8; 32]),
        };
        assert!(approval.binds(
            &SessionId::new("00112233445566778899aabbccddeeff").expect("session"),
            &action,
            PolicyVersion::new(3).expect("version"),
            &policy_digest,
        ));
        assert!(!approval.binds(
            &SessionId::new("00112233445566778899aabbccddeeff").expect("session"),
            &Digest::sha256(b"different-action"),
            PolicyVersion::new(3).expect("version"),
            &policy_digest,
        ));
        assert!(!approval.binds(
            &SessionId::new("00112233445566778899aabbccddeeff").expect("session"),
            &action,
            PolicyVersion::new(4).expect("version"),
            &policy_digest,
        ));
    }
}
