//! Validation errors for the typed data model.
//!
//! All externally supplied values are validated at construction and at
//! deserialization time. Errors are deliberately coarse and carry no untrusted
//! payload so they can be surfaced safely.

use thiserror::Error;

/// A value failed canonical validation.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ValidationError {
    /// An identifier (or enum-like string) is invalid.
    #[error("invalid {kind}: {reason}")]
    InvalidId {
        /// Kind of identifier, e.g. `"tenant id"`.
        kind: &'static str,
        /// Static explanation (no untrusted payload).
        reason: &'static str,
    },
    /// A bounded text value exceeds its maximum encoded length.
    #[error("{kind} exceeds maximum length of {max}")]
    TooLong {
        /// Kind of value.
        kind: &'static str,
        /// Maximum permitted length in characters.
        max: usize,
    },
    /// A required text value is empty.
    #[error("{kind} must not be empty")]
    Empty {
        /// Kind of value.
        kind: &'static str,
    },
    /// A text value contains a forbidden control or format character.
    #[error("{kind} contains a forbidden control character")]
    ControlCharacter {
        /// Kind of value.
        kind: &'static str,
    },
    /// A timestamp string is not valid RFC 3339 whole-second UTC.
    #[error("invalid timestamp: {reason}")]
    InvalidTimestamp {
        /// Static explanation.
        reason: &'static str,
    },
    /// An amount is outside the permitted range.
    #[error("invalid amount: {reason}")]
    InvalidAmount {
        /// Static explanation.
        reason: &'static str,
    },
    /// A currency code is not three uppercase ASCII letters.
    #[error("invalid currency code")]
    InvalidCurrency,
    /// A digest/mac/nonce is not 32 bytes of lowercase hex.
    #[error("invalid {kind}: expected 64 lowercase hex characters")]
    InvalidHex {
        /// Kind of value (digest, mac, nonce).
        kind: &'static str,
    },
    /// A structured query is invalid.
    #[error("invalid query: {reason}")]
    InvalidQuery {
        /// Static explanation.
        reason: &'static str,
    },
    /// A generic range violation.
    #[error("value out of range: {reason}")]
    OutOfRange {
        /// Static explanation.
        reason: &'static str,
    },
    /// The operating-system randomness source failed.
    #[error("operating-system randomness unavailable")]
    EntropyUnavailable,
    /// A structure violated an internal invariant during construction.
    #[error("invariant violation: {reason}")]
    Invariant {
        /// Static explanation.
        reason: &'static str,
    },
}
