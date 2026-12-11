//! Errors for the trusted policy layer.

use axiom_core::ValidationError;
use axiom_core::audit::AuditChainError;
use thiserror::Error;

/// Policy-layer failure.
#[derive(Debug, Error)]
pub enum PolicyError {
    /// Reading the policy file failed.
    #[error("failed to read policy: {0}")]
    Io(#[from] std::io::Error),
    /// TOML parsing failed.
    #[error("policy TOML is invalid: {0}")]
    Parse(String),
    /// Canonical serialization for the policy digest failed.
    #[error("policy digest serialization failed: {0}")]
    Serialize(String),
    /// Unsupported policy schema version.
    #[error("unsupported policy schema {found}; expected {expected}")]
    UnsupportedSchema {
        /// Schema found in the file.
        found: u32,
        /// Schema this build supports.
        expected: u32,
    },
    /// A policy field is semantically invalid.
    #[error("invalid policy field '{field}': {reason}")]
    InvalidField {
        /// Field path/name.
        field: &'static str,
        /// Static explanation.
        reason: &'static str,
    },
    /// Two grants share an id.
    #[error("duplicate grant id: {0}")]
    DuplicateGrant(String),
    /// Too many grants in a policy.
    #[error("policy declares {found} grants; maximum is {max}")]
    TooManyGrants {
        /// Number found.
        found: usize,
        /// Maximum permitted.
        max: usize,
    },
    /// Too many capabilities for a single session.
    #[error("session would receive {found} capabilities; maximum is {max}")]
    TooManyCapabilities {
        /// Number found.
        found: usize,
        /// Maximum permitted.
        max: usize,
    },
    /// A typed value failed canonical validation.
    #[error("validation failed: {0}")]
    Validation(#[from] ValidationError),
    /// Operating-system randomness was unavailable.
    #[error("operating-system randomness unavailable")]
    Entropy,
    /// An approval MAC did not verify.
    #[error("approval MAC verification failed")]
    ApprovalMacInvalid,
    /// The administrative key is malformed.
    #[error("invalid administrative key: expected 64 lowercase hex characters")]
    InvalidAdminKey,
    /// Audit chain verification failed.
    #[error("audit chain verification failed: {0}")]
    AuditChain(#[from] AuditChainError),
}
