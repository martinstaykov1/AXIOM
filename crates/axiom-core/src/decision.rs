//! Authorization decisions.
//!
//! [`Decision`] is the complete output of the pure authorization kernel. The
//! public serialization deliberately omits the opaque capability identifier:
//! clients see the outcome and (when needed) the approval challenge, but never
//! authority records. The broker keeps the capability id internally for atomic
//! consumption.

use serde::{Serialize, Serializer};

use crate::digest::Digest;
use crate::ids::{CapabilityId, SessionId};
use crate::policy::PolicyVersion;

/// Closed set of denial reasons (safe to expose; carries no untrusted payload).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DenyCode {
    /// No explicit authority matched (default deny).
    DefaultDeny,
    /// Session unknown, closed, stopped, or belonging to another principal.
    SessionInvalid,
    /// Emergency stop has been acknowledged.
    Shutdown,
    /// An operator-owned mandatory prohibition applies (approval cannot override).
    MandatoryProhibition,
    /// No capability exists for this action scope.
    CapabilityMissing,
    /// Matching capabilities exist but all are expired.
    CapabilityExpired,
    /// Matching capabilities exist but are exhausted.
    CapabilityExhausted,
    /// Matching capabilities were revoked.
    CapabilityRevoked,
    /// Bounded argument or confidentiality constraint violated.
    ConstraintViolation,
    /// Context/policy version or digest is stale or inconsistent.
    PolicyVersionMismatch,
    /// A human approval is required before this effect may commit.
    ApprovalRequired,
    /// An approval was supplied but is expired, replayed or mis-bound.
    ApprovalInvalid,
    /// Information-flow label rules forbid the release.
    LabelViolation,
    /// The proposal itself is invalid (defence in depth; normally rejected earlier).
    InvalidProposal,
}

impl DenyCode {
    /// Stable machine-readable name.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::DefaultDeny => "default_deny",
            Self::SessionInvalid => "session_invalid",
            Self::Shutdown => "shutdown",
            Self::MandatoryProhibition => "mandatory_prohibition",
            Self::CapabilityMissing => "capability_missing",
            Self::CapabilityExpired => "capability_expired",
            Self::CapabilityExhausted => "capability_exhausted",
            Self::CapabilityRevoked => "capability_revoked",
            Self::ConstraintViolation => "constraint_violation",
            Self::PolicyVersionMismatch => "policy_version_mismatch",
            Self::ApprovalRequired => "approval_required",
            Self::ApprovalInvalid => "approval_invalid",
            Self::LabelViolation => "label_violation",
            Self::InvalidProposal => "invalid_proposal",
        }
    }
}

/// Why an approval is required.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ApprovalReason {
    /// Operator policy requires approval for this operation class.
    MandatoryOperation,
    /// Untrusted third-party content influenced the action's control flow.
    UntrustedControl,
    /// The matched grant requires approval when the context is untrusted.
    GrantConstraint,
}

/// Deterministic approval challenge returned by the kernel.
///
/// The broker decorates this with a fresh approval id and nonce when it records
/// the pending request; the challenge itself contains no randomness so the
/// kernel stays pure.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ApprovalChallenge {
    /// Session the approval must bind to.
    pub session: SessionId,
    /// Digest of the exact canonical action.
    pub action_digest: Digest,
    /// Policy version in force.
    pub policy_version: PolicyVersion,
    /// Policy document digest.
    pub policy_digest: Digest,
    /// Why approval is required.
    pub reason: ApprovalReason,
}

/// The result of authorization.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Decision {
    /// Authorized; the broker may atomically consume the capability and commit.
    Allow {
        /// Matched capability (internal; never serialized to clients).
        capability_id: CapabilityId,
        /// Policy version under which the decision was made.
        policy_version: PolicyVersion,
    },
    /// Denied; no effect may occur.
    Deny {
        /// Closed denial reason.
        code: DenyCode,
    },
    /// A human approval is required; nothing may commit until it is supplied.
    RequireApproval {
        /// Deterministic challenge data.
        challenge: ApprovalChallenge,
    },
}

impl Decision {
    /// True for [`Decision::Allow`].
    #[must_use]
    pub fn is_allow(&self) -> bool {
        matches!(self, Self::Allow { .. })
    }

    /// True for [`Decision::Deny`].
    #[must_use]
    pub fn is_deny(&self) -> bool {
        matches!(self, Self::Deny { .. })
    }

    /// True for [`Decision::RequireApproval`].
    #[must_use]
    pub fn is_approval_required(&self) -> bool {
        matches!(self, Self::RequireApproval { .. })
    }

    /// Denial code, if denied.
    #[must_use]
    pub fn deny_code(&self) -> Option<DenyCode> {
        match self {
            Self::Deny { code } => Some(*code),
            _ => None,
        }
    }
}

impl Serialize for Decision {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeStruct;
        match self {
            Self::Allow { policy_version, .. } => {
                let mut s = serializer.serialize_struct("Decision", 2)?;
                s.serialize_field("decision", "allow")?;
                s.serialize_field("policy_version", policy_version)?;
                s.end()
            }
            Self::Deny { code } => {
                let mut s = serializer.serialize_struct("Decision", 2)?;
                s.serialize_field("decision", "deny")?;
                s.serialize_field("code", code)?;
                s.end()
            }
            Self::RequireApproval { challenge } => {
                let mut s = serializer.serialize_struct("Decision", 2)?;
                s.serialize_field("decision", "require_approval")?;
                s.serialize_field("challenge", challenge)?;
                s.end()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn public_serialization_never_contains_capability_id() {
        let decision = Decision::Allow {
            capability_id: CapabilityId::new("ab".repeat(32)).expect("cap"),
            policy_version: PolicyVersion::new(1).expect("version"),
        };
        let json = serde_json::to_string(&decision).expect("serialize");
        assert!(json.contains("allow"));
        assert!(!json.contains("abababab"));
        assert!(!json.contains("capability"));
    }

    #[test]
    fn deny_and_approval_serialize_codes() {
        let deny = serde_json::to_string(&Decision::Deny {
            code: DenyCode::MandatoryProhibition,
        })
        .expect("serialize");
        assert!(deny.contains("mandatory_prohibition"));

        let challenge = ApprovalChallenge {
            session: SessionId::new("00112233445566778899aabbccddeeff").expect("session"),
            action_digest: Digest::sha256(b"a"),
            policy_version: PolicyVersion::new(2).expect("version"),
            policy_digest: Digest::sha256(b"p"),
            reason: ApprovalReason::MandatoryOperation,
        };
        let json =
            serde_json::to_string(&Decision::RequireApproval { challenge }).expect("serialize");
        assert!(json.contains("require_approval"));
        assert!(json.contains("mandatory_operation"));
    }
}
