//! Closed, typed action vocabulary and canonical action digests.
//!
//! There is no "execute arbitrary operation" variant, no shell string, no URL,
//! no filesystem path and no environment variable anywhere in this enum. Each
//! argument is a validated newtype with an explicit maximum length or range,
//! so an unknown operation, unknown field, oversized value or ambiguous
//! encoding is rejected at the boundary (see [`ActionProposal`]).
//!
//! The canonical encoding of an action (see [`crate::canonical`]) is what
//! approvals bind to and what audit receipts reference. Changing the semantics
//! of any variant requires bumping the encoding domain string
//! ([`ACTION_DOMAIN`]).

use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::canonical::CanonicalWriter;
use crate::error::ValidationError;
use crate::ids::{AccountId, FieldName, RecipientId, ResourceId, SessionId};
use crate::text::BoundedText;

/// Domain separator for action digests. Increment the version suffix on any
/// semantic change to the action vocabulary or encoding.
pub const ACTION_DOMAIN: &[u8] = b"axiom-action-v1";

/// Highest permitted transfer amount in minor units (`10^12`).
pub const MAX_TRANSFER_MINOR_UNITS: u64 = 1_000_000_000_000;

/// Operation kinds forming the closed vocabulary.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OperationKind {
    /// Read an authorized document.
    ReadDocument,
    /// Write an authorized workspace artifact.
    WriteArtifact,
    /// Query a structured synthetic dataset.
    QueryRecords,
    /// Send a message to a simulated inbox.
    SendMessage,
    /// Perform a simulated funds transfer.
    TransferFunds,
}

impl OperationKind {
    /// Every operation kind (used by policy defaults and tests).
    pub const ALL: [Self; 5] = [
        Self::ReadDocument,
        Self::WriteArtifact,
        Self::QueryRecords,
        Self::SendMessage,
        Self::TransferFunds,
    ];

    /// Canonical snake_case name (matches the JSON tag and TOML value).
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::ReadDocument => "read_document",
            Self::WriteArtifact => "write_artifact",
            Self::QueryRecords => "query_records",
            Self::SendMessage => "send_message",
            Self::TransferFunds => "transfer_funds",
        }
    }

    /// The single trusted adapter destination that implements this operation.
    ///
    /// Policy grants must name exactly this destination for the operation; any
    /// other destination is a policy configuration error.
    #[must_use]
    pub fn default_destination(self) -> &'static str {
        match self {
            Self::ReadDocument => "documents",
            Self::WriteArtifact => "artifacts",
            Self::QueryRecords => "records",
            Self::SendMessage => "inbox",
            Self::TransferFunds => "ledger",
        }
    }
}

/// Risk classification used by mandatory untrusted-control rules.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RiskClass {
    /// Read-only / information retrieval.
    Low,
    /// Reversible local mutation or non-financial communication.
    Medium,
    /// Irreversible or externally visible financial/high-impact effect.
    High,
}

/// A positive amount in minor currency units, at most [`MAX_TRANSFER_MINOR_UNITS`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct AmountMinorUnits(u64);

impl AmountMinorUnits {
    /// Validate and construct.
    pub fn new(value: u64) -> Result<Self, ValidationError> {
        if value == 0 {
            return Err(ValidationError::InvalidAmount {
                reason: "must be positive",
            });
        }
        if value > MAX_TRANSFER_MINOR_UNITS {
            return Err(ValidationError::InvalidAmount {
                reason: "exceeds maximum transfer amount",
            });
        }
        Ok(Self(value))
    }

    /// Raw minor units.
    #[must_use]
    pub fn get(self) -> u64 {
        self.0
    }
}

/// ISO-4217-style currency code: exactly three uppercase ASCII letters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CurrencyCode([u8; 3]);

impl CurrencyCode {
    /// Validate and construct.
    pub fn new(value: &str) -> Result<Self, ValidationError> {
        let bytes = value.as_bytes();
        if bytes.len() != 3 || !bytes.iter().all(u8::is_ascii_uppercase) {
            return Err(ValidationError::InvalidCurrency);
        }
        Ok(Self([bytes[0], bytes[1], bytes[2]]))
    }

    /// Canonical string.
    #[must_use]
    pub fn as_str(&self) -> &str {
        std::str::from_utf8(&self.0).expect("currency codes are validated ASCII")
    }
}

impl Serialize for CurrencyCode {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for CurrencyCode {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = String::deserialize(deserializer)?;
        Self::new(&raw).map_err(D::Error::custom)
    }
}

/// A typed value used in a structured record query.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum QueryValue {
    /// Bounded text value.
    Text(BoundedText<128>),
    /// Signed integer value.
    Integer(i64),
    /// Boolean value.
    Boolean(bool),
}

/// A closed structured-record query (no string interpolation, no SQL).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum StructuredQuery {
    /// Exact match by primary key.
    ByKey {
        /// Field name (from the dataset's trusted allow-list).
        key: FieldName,
        /// Value to match.
        value: QueryValue,
    },
    /// Exact match on a field.
    ByFieldExact {
        /// Field name.
        field: FieldName,
        /// Value to match.
        value: QueryValue,
    },
    /// Inclusive range match on a numeric field.
    ByFieldRange {
        /// Field name.
        field: FieldName,
        /// Inclusive lower bound.
        min: i64,
        /// Inclusive upper bound.
        max: i64,
    },
}

/// Arguments for [`Action::ReadDocument`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReadDocumentAction {
    /// Opaque authorized document id.
    pub document: ResourceId,
}

/// Arguments for [`Action::WriteArtifact`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WriteArtifactAction {
    /// Opaque workspace artifact id.
    pub artifact: ResourceId,
    /// Bounded content to write.
    pub content: BoundedText<100_000>,
}

/// Arguments for [`Action::QueryRecords`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct QueryRecordsAction {
    /// Opaque dataset id.
    pub dataset: ResourceId,
    /// Closed structured query.
    pub query: StructuredQuery,
}

/// Arguments for [`Action::SendMessage`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SendMessageAction {
    /// Opaque simulated-inbox id.
    pub inbox: ResourceId,
    /// Recipient within that inbox.
    pub recipient: RecipientId,
    /// Bounded message body.
    pub body: BoundedText<4_000>,
}

/// Arguments for [`Action::TransferFunds`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TransferFundsAction {
    /// Source account.
    pub from: AccountId,
    /// Destination account.
    pub to: AccountId,
    /// Positive amount in minor units.
    pub amount: AmountMinorUnits,
    /// ISO-4217 currency code.
    pub currency: CurrencyCode,
    /// Optional bounded memo.
    #[serde(default)]
    pub memo: Option<BoundedText<280>>,
}

/// The closed action vocabulary.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "operation", rename_all = "snake_case")]
pub enum Action {
    /// Read an authorized document.
    ReadDocument(ReadDocumentAction),
    /// Write an authorized workspace artifact.
    WriteArtifact(WriteArtifactAction),
    /// Query a structured synthetic dataset.
    QueryRecords(QueryRecordsAction),
    /// Send a message to a simulated inbox.
    SendMessage(SendMessageAction),
    /// Perform a simulated funds transfer.
    TransferFunds(TransferFundsAction),
}

impl Action {
    /// Operation kind.
    #[must_use]
    pub fn kind(&self) -> OperationKind {
        match self {
            Self::ReadDocument(_) => OperationKind::ReadDocument,
            Self::WriteArtifact(_) => OperationKind::WriteArtifact,
            Self::QueryRecords(_) => OperationKind::QueryRecords,
            Self::SendMessage(_) => OperationKind::SendMessage,
            Self::TransferFunds(_) => OperationKind::TransferFunds,
        }
    }

    /// The protected resource this action is scoped to.
    ///
    /// For the funds-transfer operation the source account is the protected
    /// scoped resource; the destination account is constrained separately by
    /// the capability's bounded constraints.
    #[must_use]
    pub fn scope_resource(&self) -> &str {
        match self {
            Self::ReadDocument(a) => a.document.as_str(),
            Self::WriteArtifact(a) => a.artifact.as_str(),
            Self::QueryRecords(a) => a.dataset.as_str(),
            Self::SendMessage(a) => a.inbox.as_str(),
            Self::TransferFunds(a) => a.from.as_str(),
        }
    }

    /// The trusted adapter destination required for this action.
    #[must_use]
    pub fn destination(&self) -> &'static str {
        match self {
            Self::ReadDocument(_) => "documents",
            Self::WriteArtifact(_) => "artifacts",
            Self::QueryRecords(_) => "records",
            Self::SendMessage(_) => "inbox",
            Self::TransferFunds(_) => "ledger",
        }
    }

    /// Risk classification used by mandatory security rules.
    #[must_use]
    pub fn risk_class(&self) -> RiskClass {
        match self {
            Self::ReadDocument(_) | Self::QueryRecords(_) => RiskClass::Low,
            Self::WriteArtifact(_) | Self::SendMessage(_) => RiskClass::Medium,
            Self::TransferFunds(_) => RiskClass::High,
        }
    }

    /// True for operations that move data to an outside party (release).
    #[must_use]
    pub fn is_release(&self) -> bool {
        matches!(self, Self::SendMessage(_) | Self::TransferFunds(_))
    }

    /// Cross-field validation not expressible in the field types.
    ///
    /// # Errors
    ///
    /// Returns [`ValidationError::InvalidQuery`] when a range has `min > max`.
    pub fn validate(&self) -> Result<(), ValidationError> {
        if let Self::QueryRecords(q) = self
            && let StructuredQuery::ByFieldRange { min, max, .. } = &q.query
            && min > max
        {
            return Err(ValidationError::InvalidQuery {
                reason: "range lower bound exceeds upper bound",
            });
        }
        Ok(())
    }

    /// Deterministic canonical byte encoding (domain-separated).
    #[must_use]
    pub fn canonical_bytes(&self) -> Vec<u8> {
        let mut w = CanonicalWriter::new(ACTION_DOMAIN);
        self.encode_canonical(&mut w);
        w.finish()
    }

    /// SHA-256 digest of the canonical encoding.
    #[must_use]
    pub fn digest(&self) -> crate::digest::Digest {
        let mut w = CanonicalWriter::new(ACTION_DOMAIN);
        self.encode_canonical(&mut w);
        w.finish_digest()
    }

    fn encode_canonical(&self, w: &mut CanonicalWriter) {
        match self {
            Self::ReadDocument(a) => {
                w.put_u8(1);
                w.put_str(a.document.as_str());
            }
            Self::WriteArtifact(a) => {
                w.put_u8(2);
                w.put_str(a.artifact.as_str());
                w.put_str(a.content.as_str());
            }
            Self::QueryRecords(a) => {
                w.put_u8(3);
                w.put_str(a.dataset.as_str());
                encode_query(&a.query, w);
            }
            Self::SendMessage(a) => {
                w.put_u8(4);
                w.put_str(a.inbox.as_str());
                w.put_str(a.recipient.as_str());
                w.put_str(a.body.as_str());
            }
            Self::TransferFunds(a) => {
                w.put_u8(5);
                w.put_str(a.from.as_str());
                w.put_str(a.to.as_str());
                w.put_u64(a.amount.get());
                w.put_str(a.currency.as_str());
                if w.begin_option(a.memo.is_some())
                    && let Some(memo) = &a.memo
                {
                    w.put_str(memo.as_str());
                }
            }
        }
    }

    /// Convenience constructor for a document read.
    #[must_use]
    pub fn read_document(document: ResourceId) -> Self {
        Self::ReadDocument(ReadDocumentAction { document })
    }
}

fn encode_query(query: &StructuredQuery, w: &mut CanonicalWriter) {
    match query {
        StructuredQuery::ByKey { key, value } => {
            w.put_u8(1);
            w.put_str(key.as_str());
            encode_query_value(value, w);
        }
        StructuredQuery::ByFieldExact { field, value } => {
            w.put_u8(2);
            w.put_str(field.as_str());
            encode_query_value(value, w);
        }
        StructuredQuery::ByFieldRange { field, min, max } => {
            w.put_u8(3);
            w.put_str(field.as_str());
            w.put_i64(*min);
            w.put_i64(*max);
        }
    }
}

fn encode_query_value(value: &QueryValue, w: &mut CanonicalWriter) {
    match value {
        QueryValue::Text(text) => {
            w.put_u8(1);
            w.put_str(text.as_str());
        }
        QueryValue::Integer(integer) => {
            w.put_u8(2);
            w.put_i64(*integer);
        }
        QueryValue::Boolean(boolean) => {
            w.put_u8(3);
            w.put_bool(*boolean);
        }
    }
}

/// A model-proposed action bound to a session.
///
/// Deserialization is strict: unknown fields are rejected, and cross-field
/// validation runs before the value is handed to the broker.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ActionProposal {
    /// Session the proposal belongs to.
    pub session: SessionId,
    /// Proposed typed action.
    pub action: Action,
}

impl<'de> Deserialize<'de> for ActionProposal {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Wire {
            session: SessionId,
            action: Action,
        }
        let wire = Wire::deserialize(deserializer)?;
        let proposal = Self {
            session: wire.session,
            action: wire.action,
        };
        proposal.validate().map_err(D::Error::custom)?;
        Ok(proposal)
    }
}

impl ActionProposal {
    /// Validate cross-field invariants.
    ///
    /// # Errors
    ///
    /// Propagates [`Action::validate`] errors.
    pub fn validate(&self) -> Result<(), ValidationError> {
        self.action.validate()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn doc(id: &str) -> ResourceId {
        ResourceId::new(id).expect("valid resource")
    }

    fn session() -> SessionId {
        SessionId::new("00112233445566778899aabbccddeeff").expect("valid session")
    }

    fn sample_actions() -> Vec<Action> {
        vec![
            Action::ReadDocument(ReadDocumentAction {
                document: doc("doc:report"),
            }),
            Action::WriteArtifact(WriteArtifactAction {
                artifact: doc("artifact:notes"),
                content: BoundedText::new("hello").expect("valid"),
            }),
            Action::QueryRecords(QueryRecordsAction {
                dataset: doc("dataset:sales"),
                query: StructuredQuery::ByFieldRange {
                    field: FieldName::new("amount").expect("valid"),
                    min: 10,
                    max: 20,
                },
            }),
            Action::SendMessage(SendMessageAction {
                inbox: doc("inbox:team"),
                recipient: RecipientId::new("bob").expect("valid"),
                body: BoundedText::new("hi").expect("valid"),
            }),
            Action::TransferFunds(TransferFundsAction {
                from: AccountId::new("acct-a").expect("valid"),
                to: AccountId::new("acct-b").expect("valid"),
                amount: AmountMinorUnits::new(1_500).expect("valid"),
                currency: CurrencyCode::new("USD").expect("valid"),
                memo: Some(BoundedText::new("rent").expect("valid")),
            }),
        ]
    }

    #[test]
    fn every_action_round_trips_json() {
        for action in sample_actions() {
            let json = serde_json::to_string(&action).expect("serialize");
            let back: Action = serde_json::from_str(&json).expect("deserialize");
            assert_eq!(back, action, "json was {json}");
        }
    }

    #[test]
    fn unknown_fields_are_rejected() {
        let cases = [
            r#"{"operation":"read_document","document":"doc:a","extra":1}"#,
            r#"{"operation":"write_artifact","artifact":"artifact:a","content":"x","extra":1}"#,
            r#"{"operation":"send_message","inbox":"inbox:a","recipient":"bob","body":"x","extra":1}"#,
            r#"{"operation":"transfer_funds","from":"acct-a","to":"acct-b","amount":5,"currency":"USD","extra":1}"#,
        ];
        for case in cases {
            assert!(
                serde_json::from_str::<Action>(case).is_err(),
                "accepted {case}"
            );
        }
    }

    #[test]
    fn unknown_operations_are_rejected() {
        for case in [
            r#"{"operation":"run_shell","command":"whoami"}"#,
            r#"{"operation":"http_request","url":"https://evil.example"}"#,
            r#"{"operation":"read_document"}"#,
            r#"{"operation":""}"#,
        ] {
            assert!(
                serde_json::from_str::<Action>(case).is_err(),
                "accepted {case}"
            );
        }
    }

    #[test]
    fn invalid_arguments_are_rejected() {
        // zero amount
        assert!(AmountMinorUnits::new(0).is_err());
        // oversized amount
        assert!(AmountMinorUnits::new(MAX_TRANSFER_MINOR_UNITS + 1).is_err());
        // lowercase currency
        assert!(CurrencyCode::new("usd").is_err());
        assert!(CurrencyCode::new("USDX").is_err());
        // uppercase resource
        assert!(ResourceId::new("DOC:A").is_err());
        // body over limit (4000 chars)
        let long = "a".repeat(4_001);
        assert!(BoundedText::<4_000>::new(long).is_err());
    }

    #[test]
    fn invalid_range_query_rejected_at_proposal_boundary() {
        let json = format!(
            r#"{{"session":"{}","action":{{"operation":"query_records","dataset":"dataset:x","query":{{"type":"by_field_range","field":"amount","min":9,"max":2}}}}}}"#,
            session().as_str()
        );
        assert!(serde_json::from_str::<ActionProposal>(&json).is_err());
    }

    #[test]
    fn proposal_rejects_unknown_top_level_fields() {
        let json = format!(
            r#"{{"session":"{}","action":{{"operation":"read_document","document":"doc:a"}},"override":true}}"#,
            session().as_str()
        );
        assert!(serde_json::from_str::<ActionProposal>(&json).is_err());
    }

    #[test]
    fn canonical_encoding_is_injective_across_variants() {
        let actions = sample_actions();
        let mut seen = std::collections::HashSet::new();
        for action in &actions {
            assert!(
                seen.insert(action.digest()),
                "duplicate digest for {action:?}"
            );
        }
    }

    #[test]
    fn canonical_encoding_distinguishes_arguments() {
        let a = Action::read_document(doc("doc:a"));
        let b = Action::read_document(doc("doc:b"));
        assert_ne!(a.digest(), b.digest());
        assert_eq!(a.digest(), Action::read_document(doc("doc:a")).digest());
        assert_ne!(a.canonical_bytes(), b.canonical_bytes());

        // Concatenation ambiguity check: moving content between fields differs.
        let w1 = Action::WriteArtifact(WriteArtifactAction {
            artifact: doc("artifact:ab"),
            content: BoundedText::new("c").expect("valid"),
        });
        let w2 = Action::WriteArtifact(WriteArtifactAction {
            artifact: doc("artifact:a"),
            content: BoundedText::new("bc").expect("valid"),
        });
        assert_ne!(w1.digest(), w2.digest());
    }

    #[test]
    fn canonical_then_deserialized_actions_digest_identically() {
        for action in sample_actions() {
            let json = serde_json::to_string(&action).expect("serialize");
            let back: Action = serde_json::from_str(&json).expect("deserialize");
            assert_eq!(back.digest(), action.digest());
        }
    }

    #[test]
    fn metadata_is_correct() {
        let actions = sample_actions();
        assert_eq!(actions[0].kind(), OperationKind::ReadDocument);
        assert_eq!(actions[0].risk_class(), RiskClass::Low);
        assert_eq!(actions[1].risk_class(), RiskClass::Medium);
        assert_eq!(actions[4].risk_class(), RiskClass::High);
        assert!(actions[3].is_release());
        assert!(actions[4].is_release());
        assert!(!actions[0].is_release());
        assert_eq!(actions[4].destination(), "ledger");
        assert_eq!(actions[2].scope_resource(), "dataset:sales");
    }
}
