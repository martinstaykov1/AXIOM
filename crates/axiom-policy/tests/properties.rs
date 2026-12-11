//! Property-based tests for approval MAC binding and policy digestion.

use axiom_core::approval::ApprovalBinding;
use axiom_core::digest::{Digest, Nonce};
use axiom_core::ids::{ApprovalId, PrincipalId, SessionId};
use axiom_core::policy::PolicyVersion;
use axiom_core::time::Timestamp;
use axiom_policy::AdminKey;
use proptest::prelude::*;

fn binding() -> ApprovalBinding {
    ApprovalBinding {
        session: SessionId::new("00112233445566778899aabbccddeeff").expect("session"),
        action_digest: Digest::sha256(b"action"),
        policy_version: PolicyVersion::new(3).expect("version"),
        policy_digest: Digest::sha256(b"policy"),
        nonce: Nonce::from_bytes([7u8; 32]),
        expires_at: Timestamp::from_unix_seconds(2_000).expect("time"),
    }
}

fn sign(key: &AdminKey) -> axiom_core::approval::Approval {
    key.sign(
        ApprovalId::new("ab".repeat(32)).expect("approval id"),
        binding(),
        PrincipalId::new("operator").expect("principal"),
        Timestamp::from_unix_seconds(1_000).expect("time"),
    )
    .expect("sign")
}

proptest! {
    /// Any single-bit modification of the MAC tag must fail verification.
    #[test]
    fn any_mac_bitflip_rejected(bit in 0u8..32) {
        let key = AdminKey::generate().expect("entropy");
        let mut approval = sign(&key);
        let mut bytes = *approval.mac.as_bytes();
        bytes[usize::from(bit) / 8] ^= 1 << (bit % 8);
        approval.mac = axiom_core::digest::MacTag::from_mac_bytes(bytes);
        prop_assert!(key.verify(&approval).is_err());
    }

    /// Any change to a binding field must fail verification.
    #[test]
    fn any_binding_change_rejected(
        selector in 0u8..4u8,
        byte in 0u8..32u8,
        value in 0u8..=255u8,
    ) {
        let key = AdminKey::generate().expect("entropy");
        let mut approval = sign(&key);
        match selector {
            0 => {
                let mut bytes = *approval.binding.action_digest.as_bytes();
                bytes[usize::from(byte)] ^= value;
                approval.binding.action_digest = Digest::from_bytes(bytes);
            }
            1 => {
                let mut bytes = *approval.binding.policy_digest.as_bytes();
                bytes[usize::from(byte)] ^= value;
                approval.binding.policy_digest = Digest::from_bytes(bytes);
            }
            2 => {
                let mut bytes = *approval.binding.nonce.as_bytes();
                bytes[usize::from(byte)] ^= value;
                approval.binding.nonce = Nonce::from_bytes(bytes);
            }
            _ => {
                approval.binding.expires_at =
                    Timestamp::from_unix_seconds(2_001 + i64::from(value)).expect("time");
            }
        }
        prop_assert!(key.verify(&approval).is_err());
    }

    /// Sign/verify is a valid pair for arbitrary fresh keys.
    #[test]
    fn sign_verify_any_key(_seed in any::<u64>()) {
        let key = AdminKey::generate().expect("entropy");
        let approval = sign(&key);
        prop_assert!(key.verify(&approval).is_ok());
    }
}
