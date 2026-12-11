//! Typed effect adapters.
//!
//! The broker performs effects **only** through a registered
//! [`EffectAdapter`] keyed by the action's trusted destination. There is no
//! generic shell/HTTP/file escape hatch. Adapters declare whether their effect
//! is reversible; irreversible effects are never silently retried after an
//! uncertain outcome.

use async_trait::async_trait;
use axiom_core::action::Action;
use axiom_core::digest::Digest;
use axiom_core::ids::OperationId;
use axiom_core::receipt::IdempotencyKey;
use axiom_core::text::BoundedText;

/// Request handed to a typed effect adapter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EffectRequest {
    /// Durable operation id (also usable as an idempotency token).
    pub operation_id: OperationId,
    /// Exact typed action being performed.
    pub action: Action,
    /// Idempotency key recorded in the receipt.
    pub idempotency_key: IdempotencyKey,
}

/// Adapter-reported successful outcome.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EffectOutcome {
    /// Digest of the effect result (for the receipt; not a full payload copy).
    pub outcome_digest: Digest,
    /// Bounded, sanitized human-readable note (no secrets, no untrusted payloads).
    pub detail: BoundedText<256>,
}

/// Adapter-reported definite failure. The effect is known not to have happened.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdapterFailure {
    /// Sanitized failure description (trusted text only).
    pub message: BoundedText<256>,
}

impl AdapterFailure {
    /// Construct a bounded failure message.
    #[must_use]
    pub fn new(message: &str) -> Self {
        let message: String = message.chars().take(240).collect();
        Self {
            message: BoundedText::new(message).unwrap_or_else(|_| BoundedText::empty()),
        }
    }
}

/// Whether an effect can be undone or safely repeated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reversibility {
    /// Reversible or safely idempotent; an uncertain outcome may be resolved.
    Reversible,
    /// Irreversible; uncertain outcomes must be surfaced, never auto-retried.
    Irreversible,
}

impl Reversibility {
    /// Stable machine-readable name.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Reversible => "reversible",
            Self::Irreversible => "irreversible",
        }
    }
}

/// A typed effect executor registered with the broker.
#[async_trait]
pub trait EffectAdapter: Send + Sync {
    /// Trusted adapter destination (must equal the action's destination).
    fn destination(&self) -> &str;

    /// Reversibility class of the effect.
    fn reversibility(&self) -> Reversibility;

    /// Perform the effect. The broker has already committed authority and
    /// recorded a placeholder receipt before this is called.
    async fn execute(&self, request: EffectRequest) -> Result<EffectOutcome, AdapterFailure>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failure_message_is_bounded() {
        let message = "x".repeat(10_000);
        let failure = AdapterFailure::new(&message);
        assert!(failure.message.char_len() <= 240);
    }

    #[test]
    fn reversibility_names() {
        assert_eq!(Reversibility::Reversible.as_str(), "reversible");
        assert_eq!(Reversibility::Irreversible.as_str(), "irreversible");
    }
}
