//! Policy snapshot types used by the pure authorization kernel.
//!
//! The trusted policy layer (`axiom-policy`) parses and validates the TOML
//! document, computes its digest and hands this immutable snapshot to
//! [`crate::authz::authorize`]. Mandatory rules are operator security rules and
//! can never be overridden by grants or human approvals.

use std::collections::BTreeSet;
use std::fmt;

use serde::{Deserialize, Serialize};

use crate::action::{CurrencyCode, OperationKind};
use crate::digest::Digest;
use crate::error::ValidationError;

/// Monotonically increasing policy version. Zero is reserved (never valid).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct PolicyVersion(u64);

impl PolicyVersion {
    /// Construct a valid (non-zero) version.
    pub fn new(value: u64) -> Result<Self, ValidationError> {
        if value == 0 {
            return Err(ValidationError::OutOfRange {
                reason: "policy version must be >= 1",
            });
        }
        Ok(Self(value))
    }

    /// Numeric value.
    #[must_use]
    pub fn get(self) -> u64 {
        self.0
    }
}

impl fmt::Display for PolicyVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// Operator-owned mandatory security rules.
///
/// Evaluation order is fixed (§6 of `SPECIFICATION.md`): these rules are
/// checked before capability matching and cannot be overridden by approvals.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MandatoryRules {
    /// Operations that are always forbidden (deny list).
    pub forbid_operations: BTreeSet<OperationKind>,
    /// Operations that always require a fresh human approval.
    pub require_approval_operations: BTreeSet<OperationKind>,
    /// Forbid medium/high-risk effects whose control flow was influenced by
    /// untrusted third-party content.
    pub forbid_untrusted_control_effects: bool,
    /// Forbid data release at CONFIDENTIAL or above through egress operations.
    pub forbid_confidential_release: bool,
    /// Maximum amount for a single funds transfer, in minor units.
    pub max_transfer_minor_units: u64,
    /// Currencies the operator permits at all.
    pub allowed_currencies: Vec<CurrencyCode>,
}

impl Default for MandatoryRules {
    fn default() -> Self {
        Self {
            forbid_operations: BTreeSet::new(),
            require_approval_operations: BTreeSet::new(),
            forbid_untrusted_control_effects: true,
            forbid_confidential_release: true,
            max_transfer_minor_units: 0,
            allowed_currencies: Vec::new(),
        }
    }
}

impl MandatoryRules {
    /// Most restrictive ruleset: every operation forbidden.
    #[must_use]
    pub fn deny_all() -> Self {
        let mut forbid = BTreeSet::new();
        for op in OperationKind::ALL {
            forbid.insert(op);
        }
        Self {
            forbid_operations: forbid,
            require_approval_operations: BTreeSet::new(),
            forbid_untrusted_control_effects: true,
            forbid_confidential_release: true,
            max_transfer_minor_units: 0,
            allowed_currencies: Vec::new(),
        }
    }
}

/// Immutable policy snapshot passed to the authorization kernel.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PolicySnapshot {
    /// Policy version.
    pub version: PolicyVersion,
    /// SHA-256 digest of the canonical policy document.
    pub digest: Digest,
    /// Operator-owned mandatory rules.
    pub mandatory: MandatoryRules,
}

impl PolicySnapshot {
    /// Construct a snapshot.
    #[must_use]
    pub fn new(version: PolicyVersion, digest: Digest, mandatory: MandatoryRules) -> Self {
        Self {
            version,
            digest,
            mandatory,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_zero_rejected() {
        assert!(PolicyVersion::new(0).is_err());
        assert_eq!(PolicyVersion::new(7).expect("valid").get(), 7);
    }

    #[test]
    fn mandatory_rules_round_trip() {
        let rules = MandatoryRules {
            forbid_operations: [OperationKind::TransferFunds].into_iter().collect(),
            require_approval_operations: [OperationKind::SendMessage].into_iter().collect(),
            forbid_untrusted_control_effects: true,
            forbid_confidential_release: true,
            max_transfer_minor_units: 50_000,
            allowed_currencies: vec![CurrencyCode::new("USD").expect("valid")],
        };
        let json = serde_json::to_string(&rules).expect("serialize");
        let back: MandatoryRules = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(back, rules);
        assert!(serde_json::from_str::<MandatoryRules>(&format!("{json}extra")).is_err());
    }

    #[test]
    fn deny_all_covers_every_operation() {
        let rules = MandatoryRules::deny_all();
        for op in OperationKind::ALL {
            assert!(rules.forbid_operations.contains(&op));
        }
    }
}
