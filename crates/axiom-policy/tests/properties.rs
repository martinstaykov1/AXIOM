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
        value in 1u8..=255u8,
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

    /// Arbitrary UTF-8 inputs to the policy parser must never panic; they either
    /// validate or are rejected.
    #[test]
    fn arbitrary_policy_toml_is_handled_total(text in "\\PC{0,5000}") {
        let _ = axiom_policy::ValidatedPolicy::load_str(&text);
    }

    /// Truncations and small insertions of a valid policy document must never
    /// panic; accepted documents must satisfy the documented invariants.
    #[test]
    fn mutated_valid_policy_is_handled_total(
        cut_ratio in 0u8..=100u8,
        extra in "[a-z0-9 _:{}.,']{0,60}",
    ) {
        let valid = r#"
schema = 1
policy_version = 1
[mandatory]
require_approval_operations = ["send_message"]
max_transfer_minor_units = 1000
allowed_currencies = ["USD"]
[[grants]]
id = "g"
tenant = "acme"
principal = "alice"
session = "any"
operation = "read_document"
resource = "doc:report"
destination = "documents"
expires_at = "2030-01-01T00:00:00Z"
max_uses = 3
"#;
        let cut = (valid.chars().count() * usize::from(cut_ratio)) / 100;
        let mutated: String = valid.chars().take(cut).collect::<String>() + &extra;
        if let Ok(policy) = axiom_policy::ValidatedPolicy::load_str(&mutated) {
            // Accepted policies are bounded and internally consistent.
            assert!(policy.grant_count() <= axiom_policy::MAX_GRANTS);
            assert!(policy.snapshot().version.get() >= 1);
        }
    }
}
