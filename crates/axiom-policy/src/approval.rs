//! Human-approval signing and verification with HMAC-SHA256.
//!
//! The administrative key never leaves the trusted host: it is read by the
//! broker/CLI from a `0600` (or Windows ACL-protected) file and is held in
//! zeroizing memory. Approvals are single-use, expiring MACs over the exact
//! [`ApprovalBinding`] (session + canonical action digest + policy version +
//! policy digest + nonce + expiry). Any modification, replay, redirection or
//! forgery fails verification.

use std::fmt;

use axiom_core::approval::{APPROVAL_MAC_DOMAIN, Approval, ApprovalBinding};
use axiom_core::digest::MacTag;
use axiom_core::ids::{ApprovalId, PrincipalId};
use axiom_core::time::Timestamp;
use hmac::{Hmac, KeyInit, Mac};
use sha2::Sha256;
use zeroize::{Zeroize, Zeroizing};

use crate::error::PolicyError;

type HmacSha256 = Hmac<Sha256>;

/// 256-bit administrative key for approval MACs.
pub struct AdminKey([u8; 32]);

impl AdminKey {
    /// Generate a fresh key from OS randomness.
    ///
    /// # Errors
    ///
    /// Returns [`PolicyError::Entropy`] if the OS CSPRNG is unavailable.
    pub fn generate() -> Result<Self, PolicyError> {
        let mut key = [0u8; 32];
        crate::random::fill(&mut key)?;
        Ok(Self(key))
    }

    /// Parse a key from 64 lowercase hex characters.
    ///
    /// # Errors
    ///
    /// Returns [`PolicyError::InvalidAdminKey`] for any other representation.
    pub fn from_hex(value: &str) -> Result<Self, PolicyError> {
        if value.len() != 64
            || !value
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        {
            return Err(PolicyError::InvalidAdminKey);
        }
        let decoded = hex::decode(value).map_err(|_| PolicyError::InvalidAdminKey)?;
        let mut key = [0u8; 32];
        key.copy_from_slice(&decoded);
        Ok(Self(key))
    }

    /// Hex representation wrapped in zeroizing memory (for writing to a
    /// protected key file; never log or include in evidence).
    #[must_use]
    pub fn to_hex(&self) -> Zeroizing<String> {
        Zeroizing::new(hex::encode(self.0))
    }

    fn mac(&self, binding: &ApprovalBinding) -> Result<MacTag, PolicyError> {
        let mut mac = <HmacSha256 as KeyInit>::new_from_slice(&self.0)
            .map_err(|_| PolicyError::InvalidAdminKey)?;
        mac.update(APPROVAL_MAC_DOMAIN);
        mac.update(&[0u8]);
        mac.update(binding.digest().as_bytes());
        let bytes = mac.finalize().into_bytes();
        let mut tag = [0u8; 32];
        tag.copy_from_slice(&bytes);
        Ok(MacTag::from_mac_bytes(tag))
    }

    /// Sign an approval for an exact binding.
    ///
    /// # Errors
    ///
    /// Returns [`PolicyError::InvalidAdminKey`] only if the key size is invalid
    /// (never possible for a parsed key).
    pub fn sign(
        &self,
        approval_id: ApprovalId,
        binding: ApprovalBinding,
        approved_by: PrincipalId,
        approved_at: Timestamp,
    ) -> Result<Approval, PolicyError> {
        let mac = self.mac(&binding)?;
        Ok(Approval {
            id: approval_id,
            binding,
            approved_by,
            approved_at,
            mac,
        })
    }

    /// Verify an approval MAC in constant time.
    ///
    /// # Errors
    ///
    /// Returns [`PolicyError::ApprovalMacInvalid`] on any mismatch.
    pub fn verify(&self, approval: &Approval) -> Result<(), PolicyError> {
        let mut mac = <HmacSha256 as KeyInit>::new_from_slice(&self.0)
            .map_err(|_| PolicyError::InvalidAdminKey)?;
        mac.update(APPROVAL_MAC_DOMAIN);
        mac.update(&[0u8]);
        mac.update(approval.binding.digest().as_bytes());
        mac.verify_slice(approval.mac.as_bytes())
            .map_err(|_| PolicyError::ApprovalMacInvalid)
    }
}

impl fmt::Debug for AdminKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("AdminKey(<redacted>)")
    }
}

impl Drop for AdminKey {
    fn drop(&mut self) {
        self.0.zeroize();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axiom_core::digest::{Digest, Nonce};
    use axiom_core::ids::SessionId;
    use axiom_core::policy::PolicyVersion;

    fn approval_id() -> ApprovalId {
        ApprovalId::new("ab".repeat(32)).expect("approval id")
    }

    fn approver() -> PrincipalId {
        PrincipalId::new("operator").expect("principal")
    }

    fn binding() -> ApprovalBinding {
        ApprovalBinding {
            session: SessionId::new("00112233445566778899aabbccddeeff").expect("session"),
            action_digest: Digest::sha256(b"action"),
            policy_version: PolicyVersion::new(3).expect("version"),
            policy_digest: Digest::sha256(b"policy"),
            nonce: Nonce::from_bytes([5u8; 32]),
            expires_at: Timestamp::from_unix_seconds(2_000).expect("time"),
        }
    }

    fn signed() -> (AdminKey, Approval) {
        let key = AdminKey::generate().expect("entropy");
        let approval = key
            .sign(
                approval_id(),
                binding(),
                approver(),
                Timestamp::from_unix_seconds(1_000).expect("time"),
            )
            .expect("sign");
        (key, approval)
    }

    #[test]
    fn sign_verify_round_trip() {
        let (key, approval) = signed();
        key.verify(&approval).expect("valid approval must verify");
    }

    #[test]
    fn tampered_binding_rejected() {
        let (key, mut approval) = signed();
        approval.binding.action_digest = Digest::sha256(b"other action");
        assert!(matches!(
            key.verify(&approval),
            Err(PolicyError::ApprovalMacInvalid)
        ));
    }

    #[test]
    fn tampered_mac_rejected() {
        let (key, mut approval) = signed();
        let mut bytes = *approval.mac.as_bytes();
        bytes[31] ^= 0x01;
        approval.mac = MacTag::from_mac_bytes(bytes);
        assert!(matches!(
            key.verify(&approval),
            Err(PolicyError::ApprovalMacInvalid)
        ));
    }

    #[test]
    fn wrong_key_rejected() {
        let (_, approval) = signed();
        let other = AdminKey::generate().expect("entropy");
        assert!(matches!(
            other.verify(&approval),
            Err(PolicyError::ApprovalMacInvalid)
        ));
    }

    #[test]
    fn key_hex_round_trip_and_validation() {
        let key = AdminKey::generate().expect("entropy");
        let approval = key
            .sign(
                approval_id(),
                binding(),
                approver(),
                Timestamp::from_unix_seconds(1_000).expect("time"),
            )
            .expect("sign");
        let hex = key.to_hex();
        assert_eq!(hex.len(), 64);
        let restored = AdminKey::from_hex(&hex).expect("valid key hex");
        restored
            .verify(&approval)
            .expect("restored key must verify its own signature");
        assert!(AdminKey::from_hex("zz").is_err());
        assert!(AdminKey::from_hex(&hex.to_uppercase()).is_err());
    }

    #[test]
    fn debug_never_prints_key_material() {
        let key = AdminKey::generate().expect("entropy");
        let debug = format!("{key:?}");
        assert!(debug.contains("redacted"));
        assert!(!debug.contains(&*key.to_hex()));
    }
}
