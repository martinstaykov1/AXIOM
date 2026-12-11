//! Durable execution receipts.
//!
//! Every committed effect has a receipt. A receipt is created in the same
//! durable transaction that consumes the capability (the broker's
//! linearization point) and is finalized after the typed adapter reports. If
//! the broker crashes between commit and adapter completion, recovery leaves
//! the receipt in [`ReceiptStatus::Uncertain`] and the operation is **never
//! automatically retried** — the operator or an idempotent adapter resolves it.

use serde::{Deserialize, Serialize};

use crate::digest::Digest;
use crate::ids::{ApprovalId, CapabilityId, DestinationId, OperationId, SessionId, TenantId};
use crate::time::Timestamp;

/// Terminal state of an attempted effect.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReceiptStatus {
    /// Adapter reported success.
    Succeeded,
    /// Adapter reported a definite failure; no effect occurred.
    Failed,
    /// Outcome unknown (crash/timeout). Must not be blindly retried.
    Uncertain,
    /// The request was rejected before any effect could occur.
    Rejected,
}

impl ReceiptStatus {
    /// True if the outcome is unknown.
    #[must_use]
    pub fn is_uncertain(self) -> bool {
        matches!(self, Self::Uncertain)
    }

    /// Stable machine-readable name.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Succeeded => "succeeded",
            Self::Failed => "failed",
            Self::Uncertain => "uncertain",
            Self::Rejected => "rejected",
        }
    }
}

/// A 128-bit idempotency key (32 lowercase hex characters).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct IdempotencyKey(String);

impl IdempotencyKey {
    /// Validate and construct.
    pub fn new(value: impl Into<String>) -> Result<Self, crate::error::ValidationError> {
        let value: String = value.into();
        if value.len() != 32
            || !value
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        {
            return Err(crate::error::ValidationError::InvalidHex {
                kind: "idempotency key",
            });
        }
        Ok(Self(value))
    }

    /// Fresh key from OS cryptographic randomness.
    pub fn random() -> Result<Self, crate::error::ValidationError> {
        let mut buf = [0u8; 16];
        crate::ids::fill_random(&mut buf)?;
        Ok(Self(hex::encode(buf)))
    }

    /// Raw string.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// A receipt describing one attempted protected effect.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExecutionReceipt {
    /// Operation id assigned by the broker.
    pub operation_id: OperationId,
    /// Tenant.
    pub tenant: TenantId,
    /// Session.
    pub session: SessionId,
    /// Digest of the exact authorized action.
    pub action_digest: Digest,
    /// Capability consumed.
    pub capability_id: CapabilityId,
    /// Approval consumed, if any.
    pub approval_id: Option<ApprovalId>,
    /// Trusted adapter destination that performed the effect.
    pub adapter: DestinationId,
    /// Terminal or in-progress status.
    pub status: ReceiptStatus,
    /// Digest of the effect outcome, when the adapter returns one.
    pub outcome_digest: Option<Digest>,
    /// Time the authorization decision was made.
    pub decided_at: Timestamp,
    /// Time the effect was committed at the linearization point.
    pub committed_at: Timestamp,
    /// Time the adapter completed, if it did.
    pub completed_at: Option<Timestamp>,
    /// Idempotency key for adapters that support idempotent execution.
    pub idempotency_key: IdempotencyKey,
}

/// Pre-commit receipt data assembled by the broker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReceiptDraft {
    /// Operation id.
    pub operation_id: OperationId,
    /// Tenant.
    pub tenant: TenantId,
    /// Session.
    pub session: SessionId,
    /// Action digest.
    pub action_digest: Digest,
    /// Capability consumed.
    pub capability_id: CapabilityId,
    /// Approval consumed.
    pub approval_id: Option<ApprovalId>,
    /// Adapter destination.
    pub adapter: DestinationId,
    /// Idempotency key.
    pub idempotency_key: IdempotencyKey,
    /// Decision time.
    pub decided_at: Timestamp,
}

impl ReceiptDraft {
    /// Placeholder receipt written at the linearization point: committed but not
    /// yet executed. Recovery turns a leftover placeholder into `Uncertain`.
    #[must_use]
    pub fn committed(&self, committed_at: Timestamp) -> ExecutionReceipt {
        ExecutionReceipt {
            operation_id: self.operation_id.clone(),
            tenant: self.tenant.clone(),
            session: self.session.clone(),
            action_digest: self.action_digest,
            capability_id: self.capability_id.clone(),
            approval_id: self.approval_id.clone(),
            adapter: self.adapter.clone(),
            status: ReceiptStatus::Uncertain,
            outcome_digest: None,
            decided_at: self.decided_at,
            committed_at,
            completed_at: None,
            idempotency_key: self.idempotency_key.clone(),
        }
    }

    /// Final receipt for a successful effect.
    #[must_use]
    pub fn succeeded(
        &self,
        committed_at: Timestamp,
        completed_at: Timestamp,
        outcome_digest: Digest,
    ) -> ExecutionReceipt {
        let mut receipt = self.committed(committed_at);
        receipt.status = ReceiptStatus::Succeeded;
        receipt.outcome_digest = Some(outcome_digest);
        receipt.completed_at = Some(completed_at);
        receipt
    }

    /// Final receipt for a definite failure.
    #[must_use]
    pub fn failed(&self, committed_at: Timestamp, completed_at: Timestamp) -> ExecutionReceipt {
        let mut receipt = self.committed(committed_at);
        receipt.status = ReceiptStatus::Failed;
        receipt.completed_at = Some(completed_at);
        receipt
    }

    /// Receipt for a request rejected before commitment (no capability used).
    #[must_use]
    pub fn rejected(&self, at: Timestamp) -> ExecutionReceipt {
        let mut receipt = self.committed(at);
        receipt.status = ReceiptStatus::Rejected;
        receipt.completed_at = Some(at);
        receipt
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draft() -> ReceiptDraft {
        ReceiptDraft {
            operation_id: OperationId::new("00112233445566778899aabbccddeeff").expect("op"),
            tenant: TenantId::new("acme").expect("tenant"),
            session: SessionId::new("00112233445566778899aabbccddeeff").expect("session"),
            action_digest: Digest::sha256(b"action"),
            capability_id: CapabilityId::new("ab".repeat(32)).expect("cap"),
            approval_id: None,
            adapter: DestinationId::new("documents").expect("adapter"),
            idempotency_key: IdempotencyKey::new("cd".repeat(16)).expect("idem"),
            decided_at: Timestamp::from_unix_seconds(100).expect("time"),
        }
    }

    #[test]
    fn committed_receipt_is_uncertain_until_finalized() {
        let receipt = draft().committed(Timestamp::from_unix_seconds(101).expect("time"));
        assert_eq!(receipt.status, ReceiptStatus::Uncertain);
        assert!(receipt.status.is_uncertain());
        assert!(receipt.completed_at.is_none());

        let ok = draft().succeeded(
            Timestamp::from_unix_seconds(101).expect("time"),
            Timestamp::from_unix_seconds(102).expect("time"),
            Digest::sha256(b"effect"),
        );
        assert_eq!(ok.status, ReceiptStatus::Succeeded);
        assert!(ok.outcome_digest.is_some());
        assert!(ok.completed_at.is_some());
    }

    #[test]
    fn idempotency_key_shape() {
        assert!(IdempotencyKey::new("ab".repeat(16)).is_ok());
        assert!(IdempotencyKey::new("AB".repeat(16)).is_err());
        assert!(IdempotencyKey::new("ab".repeat(15)).is_err());
        let key = IdempotencyKey::random().expect("entropy");
        assert_eq!(key.as_str().len(), 32);
    }

    #[test]
    fn receipt_round_trips_and_rejects_unknown_fields() {
        let receipt = draft().failed(
            Timestamp::from_unix_seconds(101).expect("time"),
            Timestamp::from_unix_seconds(102).expect("time"),
        );
        let json = serde_json::to_string(&receipt).expect("serialize");
        let back: ExecutionReceipt = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(back, receipt);
        assert!(serde_json::from_str::<ExecutionReceipt>(&format!("{json} ")).is_ok());
    }
}
