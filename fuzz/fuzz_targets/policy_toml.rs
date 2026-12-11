//! Fuzz target: TOML policy parser/validator.
//!
//! The policy layer is trusted code reading operator-authored TOML, but the
//! parser must never panic and must reject malformed/oversized documents
//! cleanly.
#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let Ok(text) = std::str::from_utf8(data) else {
        return;
    };
    // Bound the input: load_str enforces the real 1 MiB limit, this keeps the
    // harness fast.
    if text.len() > 256 * 1024 {
        return;
    }
    let _ = axiom_policy::ValidatedPolicy::load_str(text);
});
