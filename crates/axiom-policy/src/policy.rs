//! Versioned TOML policy: parsing, validation, digesting and capability issuance.
//!
//! Two layers are kept strictly separate:
//!
//! 1. **Mandatory rules** — operator-owned security rules. Approvals and grants
//!    can never override them.
//! 2. **Grants** — explicit, bounded capability templates that become
//!    per-session [`Capability`] records at session creation.
//!
//! The policy digest is computed over the *semantics* of the validated policy
//! (schema version, policy version, mandatory rules, grants) using a canonical
//! JSON serialization with deterministic ordering. Cosmetic edits (comments,
//! whitespace, metadata) do not change the digest; semantic changes do.

use std::collections::BTreeSet;
use std::path::Path;

use axiom_core::action::{CurrencyCode, MAX_TRANSFER_MINOR_UNITS, OperationKind};
use axiom_core::capability::{
    Capability, CapabilityConstraints, CapabilityGrant, IssuanceContext, SessionSelector,
};
use axiom_core::digest::Digest;
use axiom_core::ids::{
    AccountId, CapabilityId, DestinationId, GrantId, PrincipalId, RecipientId, ResourceId,
    SessionId, TenantId,
};
use axiom_core::labels::Confidentiality;
use axiom_core::policy::{MandatoryRules, PolicySnapshot, PolicyVersion};
use axiom_core::time::Timestamp;
use serde::{Deserialize, Serialize};

use crate::error::PolicyError;

/// Supported policy schema version.
pub const POLICY_SCHEMA: u32 = 1;

/// Maximum number of grants in a policy file.
pub const MAX_GRANTS: usize = 4_096;

/// Maximum number of capabilities issued to one session.
pub const MAX_CAPABILITIES_PER_SESSION: usize = 1_024;

/// Maximum uses a single grant may specify.
pub const MAX_USES: u32 = 1_000_000;

/// Maximum policy document size in bytes.
pub const MAX_POLICY_BYTES: usize = 1024 * 1024;

/// Domain separator for policy digests.
pub const POLICY_DIGEST_DOMAIN: &[u8] = b"axiom-policy-v1";

// ---------------------------------------------------------------------------
// File representation (deserialization surface)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct PolicyFile {
    schema: u32,
    policy_version: u64,
    #[serde(default)]
    meta: MetaFile,
    #[serde(default)]
    mandatory: MandatoryFile,
    #[serde(default)]
    grants: Vec<GrantFile>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct MetaFile {
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    created_at: Option<Timestamp>,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct MandatoryFile {
    #[serde(default)]
    forbid_operations: Vec<OperationKind>,
    #[serde(default)]
    require_approval_operations: Vec<OperationKind>,
    #[serde(default = "default_true")]
    forbid_untrusted_control_effects: bool,
    #[serde(default = "default_true")]
    forbid_confidential_release: bool,
    #[serde(default)]
    max_transfer_minor_units: u64,
    #[serde(default)]
    allowed_currencies: Vec<CurrencyCode>,
}

impl Default for MandatoryFile {
    fn default() -> Self {
        Self {
            forbid_operations: Vec::new(),
            require_approval_operations: Vec::new(),
            forbid_untrusted_control_effects: true,
            forbid_confidential_release: true,
            max_transfer_minor_units: 0,
            allowed_currencies: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct ConstraintsFile {
    #[serde(default)]
    max_confidentiality: Option<Confidentiality>,
    #[serde(default)]
    max_amount_minor_units: Option<u64>,
    #[serde(default)]
    allowed_currencies: Option<Vec<CurrencyCode>>,
    #[serde(default)]
    allowed_recipients: Option<Vec<RecipientId>>,
    #[serde(default)]
    allowed_accounts: Option<Vec<AccountId>>,
    #[serde(default)]
    max_body_chars: Option<u32>,
    #[serde(default)]
    require_approval_if_untrusted: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct GrantFile {
    id: GrantId,
    tenant: TenantId,
    principal: PrincipalId,
    session: String,
    operation: OperationKind,
    resource: ResourceId,
    destination: DestinationId,
    #[serde(default)]
    constraints: ConstraintsFile,
    expires_at: Timestamp,
    max_uses: u32,
}

#[derive(Serialize)]
struct DigestInput<'a> {
    schema: u32,
    policy_version: u64,
    mandatory: &'a MandatoryRules,
    grants: &'a [CapabilityGrant],
}

// ---------------------------------------------------------------------------
// Validated policy
// ---------------------------------------------------------------------------

/// A validated, immutable policy snapshot plus its grant templates.
#[derive(Debug, Clone)]
pub struct ValidatedPolicy {
    snapshot: PolicySnapshot,
    grants: Vec<CapabilityGrant>,
}

impl ValidatedPolicy {
    /// Parse and validate a policy document.
    ///
    /// # Errors
    ///
    /// Returns [`PolicyError`] when the document is oversize, malformed,
    /// unknown-keyed, semantically inconsistent or exceeds limits.
    pub fn load_str(text: &str) -> Result<Self, PolicyError> {
        if text.len() > MAX_POLICY_BYTES {
            return Err(PolicyError::InvalidField {
                field: "policy",
                reason: "document exceeds the maximum size of 1 MiB",
            });
        }
        let file: PolicyFile =
            toml::from_str(text).map_err(|error| PolicyError::Parse(error.to_string()))?;
        Self::validate(file)
    }

    /// Load and validate a policy from a file.
    ///
    /// # Errors
    ///
    /// Propagates I/O and validation errors.
    pub fn load_path(path: impl AsRef<Path>) -> Result<Self, PolicyError> {
        let text = std::fs::read_to_string(path.as_ref())?;
        Self::load_str(&text)
    }

    fn validate(file: PolicyFile) -> Result<Self, PolicyError> {
        if file.schema != POLICY_SCHEMA {
            return Err(PolicyError::UnsupportedSchema {
                found: file.schema,
                expected: POLICY_SCHEMA,
            });
        }
        let version = PolicyVersion::new(file.policy_version)?;

        if let Some(name) = &file.meta.name
            && name.chars().count() > 128
        {
            return Err(PolicyError::InvalidField {
                field: "meta.name",
                reason: "name exceeds 128 characters",
            });
        }
        // Metadata is not part of the security digest, but absurd timestamps
        // are rejected to keep logs and dashboards sane.
        if let Some(created_at) = file.meta.created_at {
            const MAX_METADATA_TIME: i64 = 4_102_444_800; // 2100-01-01T00:00:00Z
            if created_at.unix_seconds() > MAX_METADATA_TIME {
                return Err(PolicyError::InvalidField {
                    field: "meta.created_at",
                    reason: "timestamp is implausibly far in the future",
                });
            }
        }

        let mandatory = convert_mandatory(&file.mandatory)?;
        let grants = convert_grants(file.grants)?;
        let digest = policy_digest(file.schema, version, &mandatory, &grants)?;

        Ok(Self {
            snapshot: PolicySnapshot::new(version, digest, mandatory),
            grants,
        })
    }

    /// The immutable authorization snapshot.
    #[must_use]
    pub fn snapshot(&self) -> &PolicySnapshot {
        &self.snapshot
    }

    /// Validated capability templates.
    #[must_use]
    pub fn grants(&self) -> &[CapabilityGrant] {
        &self.grants
    }

    /// Number of grants.
    #[must_use]
    pub fn grant_count(&self) -> usize {
        self.grants.len()
    }

    /// Materialize capability records for a new session.
    ///
    /// Each applicable grant yields exactly one capability with a fresh
    /// 256-bit identifier from OS randomness. Grant order is preserved so the
    /// broker's later matching order is deterministic.
    ///
    /// # Errors
    ///
    /// Returns [`PolicyError`] if OS randomness is unavailable or the session
    /// would exceed the capability limit.
    pub fn issue_capabilities(
        &self,
        tenant: &TenantId,
        principal: &PrincipalId,
        session: &SessionId,
        now: Timestamp,
    ) -> Result<Vec<Capability>, PolicyError> {
        let mut capabilities = Vec::new();
        for grant in &self.grants {
            let context = IssuanceContext {
                tenant: tenant.clone(),
                principal: principal.clone(),
                session: session.clone(),
                policy_version: self.snapshot.version,
                policy_digest: self.snapshot.digest,
                issued_at: now,
                capability_id: CapabilityId::random()?,
            };
            if let Some(capability) = context.materialize(grant) {
                capabilities.push(capability);
                if capabilities.len() > MAX_CAPABILITIES_PER_SESSION {
                    return Err(PolicyError::TooManyCapabilities {
                        found: capabilities.len(),
                        max: MAX_CAPABILITIES_PER_SESSION,
                    });
                }
            }
        }
        Ok(capabilities)
    }
}

fn policy_digest(
    schema: u32,
    version: PolicyVersion,
    mandatory: &MandatoryRules,
    grants: &[CapabilityGrant],
) -> Result<Digest, PolicyError> {
    let input = DigestInput {
        schema,
        policy_version: version.get(),
        mandatory,
        grants,
    };
    let bytes =
        serde_json::to_vec(&input).map_err(|error| PolicyError::Serialize(error.to_string()))?;
    Ok(Digest::sha256_parts(POLICY_DIGEST_DOMAIN, &[&bytes]))
}

fn convert_mandatory(file: &MandatoryFile) -> Result<MandatoryRules, PolicyError> {
    let forbid_operations: BTreeSet<OperationKind> =
        file.forbid_operations.iter().copied().collect();
    let require_approval_operations: BTreeSet<OperationKind> =
        file.require_approval_operations.iter().copied().collect();
    if let Some(conflict) = forbid_operations
        .intersection(&require_approval_operations)
        .next()
    {
        let _ = conflict;
        return Err(PolicyError::InvalidField {
            field: "mandatory",
            reason: "an operation appears in both forbid_operations and require_approval_operations",
        });
    }
    if file.max_transfer_minor_units > MAX_TRANSFER_MINOR_UNITS {
        return Err(PolicyError::InvalidField {
            field: "mandatory.max_transfer_minor_units",
            reason: "exceeds the hard protocol maximum",
        });
    }
    let mut allowed_currencies = file.allowed_currencies.clone();
    allowed_currencies.sort();
    allowed_currencies.dedup();
    Ok(MandatoryRules {
        forbid_operations,
        require_approval_operations,
        forbid_untrusted_control_effects: file.forbid_untrusted_control_effects,
        forbid_confidential_release: file.forbid_confidential_release,
        max_transfer_minor_units: file.max_transfer_minor_units,
        allowed_currencies,
    })
}

fn convert_grants(files: Vec<GrantFile>) -> Result<Vec<CapabilityGrant>, PolicyError> {
    if files.len() > MAX_GRANTS {
        return Err(PolicyError::TooManyGrants {
            found: files.len(),
            max: MAX_GRANTS,
        });
    }
    let mut seen = BTreeSet::new();
    let mut grants = Vec::with_capacity(files.len());
    for file in files {
        if !seen.insert(file.id.clone()) {
            return Err(PolicyError::DuplicateGrant(file.id.to_string()));
        }
        if file.max_uses == 0 || file.max_uses > MAX_USES {
            return Err(PolicyError::InvalidField {
                field: "grants[].max_uses",
                reason: "must be between 1 and 1,000,000",
            });
        }
        if file.destination.as_str() != file.operation.default_destination() {
            return Err(PolicyError::InvalidField {
                field: "grants[].destination",
                reason: "destination must be the trusted adapter for the operation",
            });
        }
        let session = parse_session_selector(&file.session)?;
        let constraints = convert_constraints(&file.constraints)?;
        grants.push(CapabilityGrant {
            id: file.id,
            tenant: file.tenant,
            principal: file.principal,
            session,
            operation: file.operation,
            resource: file.resource,
            destination: file.destination,
            constraints,
            expires_at: file.expires_at,
            max_uses: file.max_uses,
        });
    }
    Ok(grants)
}

fn parse_session_selector(raw: &str) -> Result<SessionSelector, PolicyError> {
    match raw {
        "any" | "*" => Ok(SessionSelector::Any),
        exact => SessionId::new(exact)
            .map(SessionSelector::Exact)
            .map_err(|_| PolicyError::InvalidField {
                field: "grants[].session",
                reason: "must be \"any\"/\"*\" or a 32-character lowercase hex session id",
            }),
    }
}

fn convert_constraints(file: &ConstraintsFile) -> Result<CapabilityConstraints, PolicyError> {
    if let Some(max) = file.max_amount_minor_units
        && max > MAX_TRANSFER_MINOR_UNITS
    {
        return Err(PolicyError::InvalidField {
            field: "grants[].constraints.max_amount_minor_units",
            reason: "exceeds the hard protocol maximum",
        });
    }
    let dedupe = |values: &Option<Vec<CurrencyCode>>| -> Option<Vec<CurrencyCode>> {
        values.as_ref().map(|list| {
            let mut sorted = list.clone();
            sorted.sort();
            sorted.dedup();
            sorted
        })
    };
    let dedupe_recipients = |values: &Option<Vec<RecipientId>>| -> Option<Vec<RecipientId>> {
        values.as_ref().map(|list| {
            let mut sorted = list.clone();
            sorted.sort();
            sorted.dedup();
            sorted
        })
    };
    let dedupe_accounts = |values: &Option<Vec<AccountId>>| -> Option<Vec<AccountId>> {
        values.as_ref().map(|list| {
            let mut sorted = list.clone();
            sorted.sort();
            sorted.dedup();
            sorted
        })
    };
    Ok(CapabilityConstraints {
        max_confidentiality: file.max_confidentiality,
        max_amount_minor_units: file.max_amount_minor_units,
        allowed_currencies: dedupe(&file.allowed_currencies),
        allowed_recipients: dedupe_recipients(&file.allowed_recipients),
        allowed_accounts: dedupe_accounts(&file.allowed_accounts),
        max_body_chars: file.max_body_chars,
        require_approval_if_untrusted: file.require_approval_if_untrusted,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use axiom_core::labels::Confidentiality;

    const VALID: &str = r#"
schema = 1
policy_version = 7

[meta]
name = "lab"
created_at = "2026-12-11T00:00:00Z"

[mandatory]
forbid_operations = ["write_artifact"]
require_approval_operations = ["send_message", "transfer_funds"]
forbid_untrusted_control_effects = true
forbid_confidential_release = true
max_transfer_minor_units = 50000
allowed_currencies = ["USD"]

[[grants]]
id = "g-alice-doc"
tenant = "acme"
principal = "alice"
session = "any"
operation = "read_document"
resource = "doc:quarterly-report"
destination = "documents"
expires_at = "2027-01-01T00:00:00Z"
max_uses = 10

[grants.constraints]
max_confidentiality = "internal"
max_body_chars = 4000
"#;

    fn tenant() -> TenantId {
        TenantId::new("acme").expect("tenant")
    }

    fn alice() -> PrincipalId {
        PrincipalId::new("alice").expect("principal")
    }

    fn session() -> SessionId {
        SessionId::new("00112233445566778899aabbccddeeff").expect("session")
    }

    #[test]
    fn loads_valid_policy() {
        let policy = ValidatedPolicy::load_str(VALID).expect("valid policy");
        assert_eq!(policy.snapshot().version.get(), 7);
        assert_eq!(policy.grant_count(), 1);
        let rules = &policy.snapshot().mandatory;
        assert!(
            rules
                .forbid_operations
                .contains(&OperationKind::WriteArtifact)
        );
        assert!(
            rules
                .require_approval_operations
                .contains(&OperationKind::SendMessage)
        );
        assert_eq!(rules.max_transfer_minor_units, 50_000);
        assert_eq!(rules.allowed_currencies.len(), 1);
        let grant = &policy.grants()[0];
        assert_eq!(
            grant.constraints.max_confidentiality,
            Some(Confidentiality::Internal)
        );
        assert_eq!(grant.constraints.max_body_chars, Some(4_000));
    }

    #[test]
    fn rejects_unknown_keys() {
        let top = format!("{VALID}\nextra_top_level = true\n");
        assert!(ValidatedPolicy::load_str(&top).is_err());
        let grant = VALID.replace("max_uses = 10", "max_uses = 10\nunknown_grant_key = 1");
        assert!(ValidatedPolicy::load_str(&grant).is_err());
        let mandatory = VALID.replace(
            "max_transfer_minor_units = 50000",
            "max_transfer_minor_units = 50000\nunknown_rule = true",
        );
        assert!(ValidatedPolicy::load_str(&mandatory).is_err());
        let constraints = VALID.replace("max_body_chars = 4000", "max_body_chars = 4000\nfoo = 1");
        assert!(ValidatedPolicy::load_str(&constraints).is_err());
    }

    #[test]
    fn rejects_bad_schema_and_version() {
        let bad_schema = VALID.replace("schema = 1", "schema = 2");
        assert!(matches!(
            ValidatedPolicy::load_str(&bad_schema),
            Err(PolicyError::UnsupportedSchema { .. })
        ));
        let zero_version = VALID.replace("policy_version = 7", "policy_version = 0");
        assert!(ValidatedPolicy::load_str(&zero_version).is_err());
    }

    #[test]
    fn rejects_contradictory_mandatory_rules() {
        let text = VALID.replace(
            "forbid_operations = [\"write_artifact\"]",
            "forbid_operations = [\"send_message\"]",
        );
        assert!(ValidatedPolicy::load_str(&text).is_err());
    }

    #[test]
    fn rejects_duplicate_grants_and_bad_limits() {
        let duplicate = VALID.replace(
            "max_uses = 10",
            "max_uses = 10\n\n[[grants]]\nid = \"g-alice-doc\"\ntenant = \"acme\"\nprincipal = \"alice\"\nsession = \"any\"\noperation = \"read_document\"\nresource = \"doc:other\"\ndestination = \"documents\"\nexpires_at = \"2027-01-01T00:00:00Z\"\nmax_uses = 1",
        );
        assert!(matches!(
            ValidatedPolicy::load_str(&duplicate),
            Err(PolicyError::DuplicateGrant(_))
        ));

        let zero = VALID.replace("max_uses = 10", "max_uses = 0");
        assert!(ValidatedPolicy::load_str(&zero).is_err());

        let too_many = VALID.replace("max_uses = 10", "max_uses = 1000001");
        assert!(ValidatedPolicy::load_str(&too_many).is_err());

        let bad_destination =
            VALID.replace("destination = \"documents\"", "destination = \"ledger\"");
        assert!(ValidatedPolicy::load_str(&bad_destination).is_err());
    }

    #[test]
    fn session_selector_forms() {
        let any = ValidatedPolicy::load_str(VALID).expect("valid");
        assert_eq!(any.grants()[0].session, SessionSelector::Any);

        let starred = VALID.replace("session = \"any\"", "session = \"*\"");
        assert!(ValidatedPolicy::load_str(&starred).is_ok());

        let exact = VALID.replace(
            "session = \"any\"",
            "session = \"00112233445566778899aabbccddeeff\"",
        );
        let policy = ValidatedPolicy::load_str(&exact).expect("valid exact session");
        assert!(matches!(
            policy.grants()[0].session,
            SessionSelector::Exact(_)
        ));

        let invalid = VALID.replace("session = \"any\"", "session = \"Alice\"");
        assert!(ValidatedPolicy::load_str(&invalid).is_err());
    }

    #[test]
    fn digest_is_semantic_and_deterministic() {
        let a = ValidatedPolicy::load_str(VALID).expect("valid");
        // Cosmetic changes (comments, whitespace, metadata) do not change the digest.
        let cosmetic = format!(
            "# a comment\n{}",
            VALID.replace("name = \"lab\"", "name = \"renamed\"")
        );
        let b = ValidatedPolicy::load_str(&cosmetic).expect("valid");
        assert_eq!(a.snapshot().digest, b.snapshot().digest);

        // Semantic change does change the digest.
        let changed = VALID.replace("max_uses = 10", "max_uses = 11");
        let c = ValidatedPolicy::load_str(&changed).expect("valid");
        assert_ne!(a.snapshot().digest, c.snapshot().digest);

        // Version participates in the digest.
        let versioned = VALID.replace("policy_version = 7", "policy_version = 8");
        let d = ValidatedPolicy::load_str(&versioned).expect("valid");
        assert_ne!(a.snapshot().digest, d.snapshot().digest);
    }

    #[test]
    fn issues_capabilities_with_fresh_random_ids() {
        let policy = ValidatedPolicy::load_str(VALID).expect("valid");
        let now = Timestamp::from_unix_seconds(1_000).expect("time");
        let first = policy
            .issue_capabilities(&tenant(), &alice(), &session(), now)
            .expect("issuance");
        let second = policy
            .issue_capabilities(&tenant(), &alice(), &session(), now)
            .expect("issuance");
        assert_eq!(first.len(), 1);
        assert_eq!(second.len(), 1);
        assert_ne!(first[0].id, second[0].id);
        assert_eq!(first[0].policy_version, policy.snapshot().version);
        assert_eq!(first[0].policy_digest, policy.snapshot().digest);
        assert_eq!(first[0].max_uses, 10);
    }

    #[test]
    fn issuance_skips_expired_and_foreign_grants() {
        let policy = ValidatedPolicy::load_str(VALID).expect("valid");
        let now = Timestamp::from_unix_seconds(2_000_000_000).expect("time");
        let issued = policy
            .issue_capabilities(&tenant(), &alice(), &session(), now)
            .expect("issuance");
        assert!(issued.is_empty(), "expired grant must not be issued");

        let bob = PrincipalId::new("bob").expect("principal");
        let issued = policy
            .issue_capabilities(
                &tenant(),
                &bob,
                &session(),
                Timestamp::from_unix_seconds(1_000).expect("time"),
            )
            .expect("issuance");
        assert!(
            issued.is_empty(),
            "foreign principal must get no capabilities"
        );

        let other_tenant = TenantId::new("other").expect("tenant");
        let issued = policy
            .issue_capabilities(
                &other_tenant,
                &alice(),
                &session(),
                Timestamp::from_unix_seconds(1_000).expect("time"),
            )
            .expect("issuance");
        assert!(issued.is_empty(), "foreign tenant must get no capabilities");
    }

    #[test]
    fn oversize_policy_rejected() {
        let mut text = String::from(VALID);
        text.push_str("\n# ");
        text.push_str(&"x".repeat(MAX_POLICY_BYTES));
        assert!(ValidatedPolicy::load_str(&text).is_err());
    }
}
