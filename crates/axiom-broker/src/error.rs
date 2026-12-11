//! Broker errors.
//!
//! Errors are deliberately coarse and carry no untrusted payload beyond short,
//! trusted diagnostic strings. Storage errors are boxed through this type;
//! none of them expose SQL parameters or secret material.

use thiserror::Error;

/// Execution-broker failure.
#[derive(Debug, Error)]
pub enum BrokerError {
    /// SQLite/storage failure.
    #[error("storage error: {0}")]
    Storage(#[from] rusqlite::Error),
    /// JSON (de)serialization of stored records failed.
    #[error("storage record serialization error: {0}")]
    Serialization(#[from] serde_json::Error),
    /// Policy layer failure.
    #[error("policy error: {0}")]
    Policy(#[from] axiom_policy::PolicyError),
    /// Typed-value validation failure.
    #[error("validation error: {0}")]
    Validation(#[from] axiom_core::ValidationError),
    /// Audit-chain verification failure.
    #[error("audit chain error: {0}")]
    AuditChain(#[from] axiom_core::audit::AuditChainError),
    /// The in-process storage lock was poisoned by a panic.
    #[error("storage lock poisoned")]
    Poisoned,
    /// Session does not exist.
    #[error("session not found: {0}")]
    SessionNotFound(String),
    /// Capability does not exist.
    #[error("capability not found")]
    CapabilityNotFound,
    /// Receipt does not exist.
    #[error("receipt not found")]
    ReceiptNotFound,
    /// The receipt was already finalized; refuse to overwrite history.
    #[error("receipt already finalized")]
    AlreadyFinalized,
    /// The capability or approval is no longer consumable (concurrent use,
    /// revocation or expiry). Nothing was committed.
    #[error("commit conflict: authority no longer consumable")]
    CommitConflict,
    /// No effect adapter is registered for the action's destination.
    #[error("no effect adapter registered for destination '{0}'")]
    NoAdapter(String),
    /// Adapter failed before/while executing (no outcome known to broker).
    #[error("effect adapter failure: {0}")]
    AdapterFailed(String),
    /// Approval request does not exist.
    #[error("approval request not found")]
    ApprovalRequestNotFound,
    /// Approval request is no longer pending/valid.
    #[error("approval request is not pending")]
    ApprovalRequestNotPending,
    /// Approval request expired before it was signed.
    #[error("approval request expired")]
    ApprovalRequestExpired,
    /// An approval does not match the pending request it claims to satisfy.
    #[error("approval binding mismatch")]
    ApprovalMismatch,
    /// Too many pending approval requests (resource bound / abuse control).
    #[error("too many pending approval requests: {0} (max {1})")]
    TooManyPendingApprovals(u64, usize),
    /// Stored record is corrupt or cannot be interpreted.
    #[error("corrupt stored data: {0}")]
    CorruptData(String),
    /// Field length conversion overflowed (should be impossible for bounded data).
    #[error("numeric conversion overflow")]
    Conversion,
}

impl From<std::sync::PoisonError<std::sync::MutexGuard<'_, rusqlite::Connection>>> for BrokerError {
    fn from(_: std::sync::PoisonError<std::sync::MutexGuard<'_, rusqlite::Connection>>) -> Self {
        Self::Poisoned
    }
}
