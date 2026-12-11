//! Fuzz target: strict JSON boundary for typed action proposals.
//!
//! Invariants exercised:
//!  * deserializing arbitrary bytes as an `ActionProposal` / `Action` never
//!    panics, and
//!  * any proposal that deserializes successfully must also validate
//!    (closed schema, bounded arguments, valid identifiers).
#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let Ok(text) = std::str::from_utf8(data) else {
        return;
    };
    if let Ok(proposal) = serde_json::from_str::<axiom_core::action::ActionProposal>(text) {
        assert!(
            proposal.validate().is_ok(),
            "accepted proposal failed cross-field validation"
        );
        let _ = proposal.action.canonical_bytes();
        let _ = proposal.action.digest();
    }
    if let Ok(action) = serde_json::from_str::<axiom_core::action::Action>(text) {
        assert!(
            action.validate().is_ok(),
            "accepted action failed cross-field validation"
        );
    }
});
