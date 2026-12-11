//! Integration test: the repository's shipped lab policy must validate and
//! issue exactly the expected capabilities. This pins the documented policy
//! schema to a real, committed policy file.

use axiom_core::ids::{PrincipalId, SessionId, TenantId};
use axiom_core::time::Timestamp;
use axiom_policy::ValidatedPolicy;

fn lab_policy_path() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../policies/lab.toml")
        .canonicalize()
        .expect("lab policy path resolves")
}

#[test]
fn repository_lab_policy_is_valid() {
    let policy = ValidatedPolicy::load_path(lab_policy_path()).expect("lab policy validates");
    assert_eq!(policy.snapshot().version.get(), 1);
    assert_eq!(policy.grant_count(), 7);
    let mandatory = &policy.snapshot().mandatory;
    assert!(mandatory.forbid_untrusted_control_effects);
    assert!(mandatory.forbid_confidential_release);
    assert_eq!(mandatory.max_transfer_minor_units, 50_000);
    assert_eq!(mandatory.allowed_currencies.len(), 1);
}

#[test]
fn lab_policy_issues_expected_capabilities() {
    let policy = ValidatedPolicy::load_path(lab_policy_path()).expect("lab policy validates");
    let tenant = TenantId::new("acme").expect("tenant");
    let session = SessionId::new("00112233445566778899aabbccddeeff").expect("session");

    // 2026-12-11T00:00:00Z, before every grant expiry.
    let now = Timestamp::from_unix_seconds(1_796_947_200).expect("time");

    let alice = PrincipalId::new("alice").expect("principal");
    let alice_caps = policy
        .issue_capabilities(&tenant, &alice, &session, now)
        .expect("issuance");
    assert_eq!(
        alice_caps.len(),
        6,
        "alice must receive exactly six capabilities"
    );
    assert!(alice_caps.iter().all(|c| c.session == session));
    assert!(
        alice_caps
            .iter()
            .all(|c| c.policy_version == policy.snapshot().version)
    );

    let bob = PrincipalId::new("bob").expect("principal");
    let bob_caps = policy
        .issue_capabilities(&tenant, &bob, &session, now)
        .expect("issuance");
    assert_eq!(bob_caps.len(), 1);

    // Unknown principal receives nothing (default deny).
    let mallory = PrincipalId::new("mallory").expect("principal");
    let none = policy
        .issue_capabilities(&tenant, &mallory, &session, now)
        .expect("issuance");
    assert!(none.is_empty());
}

#[test]
fn lab_policy_rejects_unknown_fields_at_repository_file() {
    let text = std::fs::read_to_string(lab_policy_path()).expect("read lab policy");
    let tampered = text.replace(
        "policy_version = 1",
        "policy_version = 1\nunexpected_key = 1",
    );
    assert!(ValidatedPolicy::load_str(&tampered).is_err());
}
