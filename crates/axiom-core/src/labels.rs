//! Information-flow labels with trusted provenance.
//!
//! Labels are assigned by trusted code from source metadata. The model's own
//! claimed labels are never trusted or parsed. Joins are conservative:
//! confidentiality is maximized, integrity is tainted by any untrusted input,
//! and compartment sets are unioned. A value may flow to a destination only
//! if its confidentiality and compartments are permitted there.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::ids::Compartment;

/// Confidentiality level, ordered from least to most sensitive.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Confidentiality {
    /// Public information; no confidentiality obligation.
    Public,
    /// Internal information; not for external release.
    Internal,
    /// Confidential information; need-to-know.
    Confidential,
    /// Restricted information; highest sensitivity (e.g. secrets, PII).
    Restricted,
}

/// Integrity/trust level of a value's provenance.
///
/// `Untrusted` is the tainted element: anything influenced by model output,
/// tool output, retrieved documents or network data is untrusted. Joining is
/// `Untrusted` if any input is untrusted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Integrity {
    /// Tainted: derived from untrusted content.
    Untrusted,
    /// Produced only by trusted code from trusted sources.
    Trusted,
}

/// A full information-flow label.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DataLabel {
    /// Confidentiality level.
    pub confidentiality: Confidentiality,
    /// Integrity/trust level.
    pub integrity: Integrity,
    /// Need-to-know compartments.
    pub compartments: BTreeSet<Compartment>,
}

impl DataLabel {
    /// Label with no compartments.
    #[must_use]
    pub fn new(confidentiality: Confidentiality, integrity: Integrity) -> Self {
        Self {
            confidentiality,
            integrity,
            compartments: BTreeSet::new(),
        }
    }

    /// The fully public, untrusted-origin baseline label (no obligations).
    #[must_use]
    pub fn public() -> Self {
        Self::new(Confidentiality::Public, Integrity::Trusted)
    }

    /// A label for internal, untrusted-origin data.
    #[must_use]
    pub fn internal_untrusted() -> Self {
        Self::new(Confidentiality::Internal, Integrity::Untrusted)
    }

    /// A label for restricted, untrusted-origin data.
    #[must_use]
    pub fn restricted_untrusted() -> Self {
        Self::new(Confidentiality::Restricted, Integrity::Untrusted)
    }

    /// Add a compartment (builder style).
    #[must_use]
    pub fn with_compartment(mut self, compartment: Compartment) -> Self {
        self.compartments.insert(compartment);
        self
    }

    /// Conservative join (least upper bound) of two labels.
    #[must_use]
    pub fn join(&self, other: &Self) -> Self {
        Self {
            confidentiality: self.confidentiality.max(other.confidentiality),
            integrity: if self.integrity == Integrity::Untrusted
                || other.integrity == Integrity::Untrusted
            {
                Integrity::Untrusted
            } else {
                Integrity::Trusted
            },
            compartments: self
                .compartments
                .union(&other.compartments)
                .cloned()
                .collect(),
        }
    }

    /// Join a sequence of labels; the empty sequence yields [`DataLabel::public`].
    #[must_use]
    pub fn join_all<'a>(labels: impl IntoIterator<Item = &'a Self>) -> Self {
        labels
            .into_iter()
            .fold(Self::public(), |acc, label| acc.join(label))
    }

    /// True if `self` may flow into a destination requiring `destination`.
    ///
    /// Only confidentiality and compartments are checked here; integrity is
    /// about provenance and is handled by the control-dependency rules.
    #[must_use]
    pub fn can_flow_to(&self, destination: &Self) -> bool {
        self.confidentiality <= destination.confidentiality
            && self.compartments.is_subset(&destination.compartments)
    }

    /// True if the value is tainted (untrusted provenance).
    #[must_use]
    pub fn is_untrusted(&self) -> bool {
        self.integrity == Integrity::Untrusted
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn confidentiality_and_compartments_order_correctly() {
        let public = DataLabel::new(Confidentiality::Public, Integrity::Trusted);
        let internal = DataLabel::new(Confidentiality::Internal, Integrity::Trusted);
        let restricted = DataLabel::new(Confidentiality::Restricted, Integrity::Trusted);
        assert!(public.can_flow_to(&internal));
        assert!(internal.can_flow_to(&restricted));
        assert!(!restricted.can_flow_to(&internal));
        assert!(internal.can_flow_to(&internal));
    }

    #[test]
    fn join_is_conservative() {
        let a = DataLabel::new(Confidentiality::Internal, Integrity::Trusted);
        let b = DataLabel::new(Confidentiality::Confidential, Integrity::Untrusted)
            .with_compartment(Compartment::new("hr").expect("valid"));
        let joined = a.join(&b);
        assert_eq!(joined.confidentiality, Confidentiality::Confidential);
        assert_eq!(joined.integrity, Integrity::Untrusted);
        assert!(
            joined
                .compartments
                .contains(&Compartment::new("hr").expect("valid"))
        );
        // Commutative and idempotent.
        assert_eq!(joined, b.join(&a));
        assert_eq!(joined.join(&joined), joined);
    }

    #[test]
    fn compartments_restrict_flow() {
        let hr = Compartment::new("hr").expect("valid");
        let labelled = DataLabel::new(Confidentiality::Internal, Integrity::Trusted)
            .with_compartment(hr.clone());
        let public = DataLabel::new(Confidentiality::Public, Integrity::Trusted);
        assert!(!labelled.can_flow_to(&public));
        let hr_clearance =
            DataLabel::new(Confidentiality::Restricted, Integrity::Trusted).with_compartment(hr);
        assert!(labelled.can_flow_to(&hr_clearance));
    }

    #[test]
    fn empty_join_is_public() {
        let empty: [DataLabel; 0] = [];
        assert_eq!(DataLabel::join_all(empty.iter()), DataLabel::public());
    }

    #[test]
    fn serde_rejects_unknown_fields() {
        let ok = r#"{"confidentiality":"internal","integrity":"untrusted","compartments":["hr"]}"#;
        let label: DataLabel = serde_json::from_str(ok).expect("valid label");
        assert!(label.is_untrusted());
        let extra = r#"{"confidentiality":"internal","integrity":"untrusted","compartments":[],"trusted":true}"#;
        assert!(serde_json::from_str::<DataLabel>(extra).is_err());
        let bad_level = r#"{"confidentiality":"secret","integrity":"untrusted","compartments":[]}"#;
        assert!(serde_json::from_str::<DataLabel>(bad_level).is_err());
    }
}
