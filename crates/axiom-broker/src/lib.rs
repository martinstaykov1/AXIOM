//! # axiom-broker
//!
//! The execution broker: the sole authority for protected effects. Owns
//! capability/approval/session state, durable storage (SQLite WAL), the
//! serialization/linearization points, typed-effect dispatch, receipts and the
//! hash-chained audit log.
//!
//! Architecture: `../../../docs/ARCHITECTURE.md` §5, §9; specification: `SPECIFICATION.md`
//! §6, §7, §8, §9, §11. Security claims are bounded by `../../../docs/THREAT_MODEL.md` and
//! by the evidence in `EVIDENCE.md`.

#![forbid(unsafe_code)]

pub mod adapter;
pub mod broker;
pub mod error;
pub mod store;
pub mod tools;

pub use adapter::{AdapterFailure, EffectAdapter, EffectOutcome, EffectRequest, Reversibility};
pub use broker::{
    ApprovalRequestInfo, Broker, BrokerConfig, BrokerStatus, ProposalResult, TrustedInput,
};
pub use error::BrokerError;
pub use store::{
    PendingApproval, PendingStatus, RecoveryReport, RuntimeFlags, Store, StoreCounts,
    StoredCapability, trusted_now,
};
pub use tools::{
    DocumentAdapter, InboxAdapter, Record, RecordsAdapter, ToolConfigError, TransferAdapter,
    WorkspaceAdapter,
};
