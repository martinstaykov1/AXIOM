//! Capability records and policy grant templates.
//!
//! A [`CapabilityGrant`] is a validated template from the versioned policy. At
//! session creation the trusted broker materializes per-session
//! [`Capability`] records with opaque 256-bit identifiers from OS randomness.
//! Authorization matches against these records only; the model never sees a
//! capability id and can never create, widen or transfer authority.

use serde::{Deserialize, Serialize};

use crate::action::{Action, CurrencyCode, OperationKind};
use crate::digest::Digest;
use crate::ids::{
    AccountId, CapabilityId, DestinationId, GrantId, PrincipalId, RecipientId, ResourceId,
    SessionId, TenantId,
};
use crate::labels::Confidentiality;
use crate::policy::PolicyVersion;
use crate::time::Timestamp;

/// Optional bounded constraints attached to a grant.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CapabilityConstraints {
    /// Maximum confidentiality of data the capability may touch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_confidentiality: Option<Confidentiality>,
    /// Maximum transfer amount, in minor units.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_amount_minor_units: Option<u64>,
    /// Allowed currencies for transfers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub allowed_currencies: Option<Vec<CurrencyCode>>,
    /// Allowed message recipients.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub allowed_recipients: Option<Vec<RecipientId>>,
    /// Allowed transfer destination accounts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub allowed_accounts: Option<Vec<AccountId>>,
    /// Maximum message/artifact body length in characters.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_body_chars: Option<u32>,
    /// Require independent approval when the context has untrusted control.
    #[serde(default)]
    pub require_approval_if_untrusted: bool,
}

impl CapabilityConstraints {
    /// True if the action's arguments fall within the bounded constraints.
    #[must_use]
    pub fn arguments_permitted(&self, action: &Action) -> bool {
        match action {
            Action::ReadDocument(_) | Action::QueryRecords(_) => true,
            Action::WriteArtifact(a) => self.max_body_chars.is_none_or(|max| {
                usize::try_from(max).is_ok_and(|max| a.content.char_len() <= max)
            }),
            Action::SendMessage(a) => {
                let body_ok = self.max_body_chars.is_none_or(|max| {
                    usize::try_from(max).is_ok_and(|max| a.body.char_len() <= max)
                });
                let recipient_ok = self
                    .allowed_recipients
                    .as_ref()
                    .is_none_or(|list| list.contains(&a.recipient));
                body_ok && recipient_ok
            }
            Action::TransferFunds(a) => {
                let amount_ok = self
                    .max_amount_minor_units
                    .is_none_or(|max| a.amount.get() <= max);
                let currency_ok = self
                    .allowed_currencies
                    .as_ref()
                    .is_none_or(|list| list.contains(&a.currency));
                let account_ok = self
                    .allowed_accounts
                    .as_ref()
                    .is_none_or(|list| list.contains(&a.to));
                amount_ok && currency_ok && account_ok
            }
        }
    }

    /// True if data at `confidentiality` may be handled under this grant.
    #[must_use]
    pub fn confidentiality_permitted(&self, confidentiality: Confidentiality) -> bool {
        self.max_confidentiality
            .is_none_or(|max| confidentiality <= max)
    }
}

/// Which sessions a grant applies to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionSelector {
    /// Any active session of the principal.
    Any,
    /// One exact session.
    Exact(SessionId),
}

impl SessionSelector {
    /// True if the selector covers `session`.
    #[must_use]
    pub fn matches(&self, session: &SessionId) -> bool {
        match self {
            Self::Any => true,
            Self::Exact(id) => id == session,
        }
    }
}

/// A validated capability template from the policy document.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CapabilityGrant {
    /// Stable grant id (unique within the policy).
    pub id: GrantId,
    /// Tenant the grant belongs to.
    pub tenant: TenantId,
    /// Principal the grant belongs to.
    pub principal: PrincipalId,
    /// Session scope.
    pub session: SessionSelector,
    /// Operation the grant authorizes.
    pub operation: OperationKind,
    /// Exact protected resource.
    pub resource: ResourceId,
    /// Required trusted adapter destination.
    pub destination: DestinationId,
    /// Bounded argument constraints.
    #[serde(default)]
    pub constraints: CapabilityConstraints,
    /// Absolute expiry (required).
    pub expires_at: Timestamp,
    /// Maximum number of uses (1..=1_000_000).
    pub max_uses: u32,
}

/// Trusted context needed to materialize a capability at session creation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IssuanceContext {
    /// Tenant of the session.
    pub tenant: TenantId,
    /// Principal of the session.
    pub principal: PrincipalId,
    /// Target session.
    pub session: SessionId,
    /// Policy version bound to the capability.
    pub policy_version: PolicyVersion,
    /// Policy digest bound to the capability.
    pub policy_digest: Digest,
    /// Trusted issuance time.
    pub issued_at: Timestamp,
    /// Fresh opaque capability id.
    pub capability_id: CapabilityId,
}

impl IssuanceContext {
    /// Produce a capability record from a grant, if the grant applies.
    ///
    /// Returns `None` when the grant's tenant/principal/session/expiry do not
    /// apply to this issuance context; the caller treats that as "no authority".
    #[must_use]
    pub fn materialize(&self, grant: &CapabilityGrant) -> Option<Capability> {
        if grant.tenant != self.tenant
            || grant.principal != self.principal
            || !grant.session.matches(&self.session)
            || grant.expires_at <= self.issued_at
        {
            return None;
        }
        Some(Capability {
            id: self.capability_id.clone(),
            tenant: self.tenant.clone(),
            principal: self.principal.clone(),
            session: self.session.clone(),
            operation: grant.operation,
            resource: grant.resource.clone(),
            destination: grant.destination.clone(),
            constraints: grant.constraints.clone(),
            grant_id: grant.id.clone(),
            policy_version: self.policy_version,
            policy_digest: self.policy_digest,
            issued_at: self.issued_at,
            expires_at: grant.expires_at,
            max_uses: grant.max_uses,
        })
    }
}

/// A materialized per-session capability record (authority stays in the broker).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Capability {
    /// Opaque 256-bit capability identifier (never exposed to models/clients).
    pub id: CapabilityId,
    /// Tenant.
    pub tenant: TenantId,
    /// Principal.
    pub principal: PrincipalId,
    /// Session.
    pub session: SessionId,
    /// Operation.
    pub operation: OperationKind,
    /// Exact resource.
    pub resource: ResourceId,
    /// Required adapter destination.
    pub destination: DestinationId,
    /// Bounded constraints.
    pub constraints: CapabilityConstraints,
    /// Grant that produced this capability.
    pub grant_id: GrantId,
    /// Policy version bound to the capability.
    pub policy_version: PolicyVersion,
    /// Policy digest bound to the capability.
    pub policy_digest: Digest,
    /// Issuance time.
    pub issued_at: Timestamp,
    /// Absolute expiry.
    pub expires_at: Timestamp,
    /// Maximum uses.
    pub max_uses: u32,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::action::{
        AmountMinorUnits, ReadDocumentAction, SendMessageAction, TransferFundsAction,
    };
    use crate::text::BoundedText;

    fn ids() -> (TenantId, PrincipalId, SessionId) {
        (
            TenantId::new("acme").expect("tenant"),
            PrincipalId::new("alice").expect("principal"),
            SessionId::new("00112233445566778899aabbccddeeff").expect("session"),
        )
    }

    fn grant() -> CapabilityGrant {
        let (tenant, principal, _) = ids();
        CapabilityGrant {
            id: GrantId::new("g-docs").expect("grant"),
            tenant,
            principal,
            session: SessionSelector::Any,
            operation: OperationKind::ReadDocument,
            resource: ResourceId::new("doc:report").expect("resource"),
            destination: DestinationId::new("documents").expect("destination"),
            constraints: CapabilityConstraints::default(),
            expires_at: Timestamp::from_unix_seconds(2_000).expect("time"),
            max_uses: 3,
        }
    }

    fn issuance(at: i64) -> IssuanceContext {
        let (tenant, principal, session) = ids();
        IssuanceContext {
            tenant,
            principal,
            session,
            policy_version: PolicyVersion::new(2).expect("version"),
            policy_digest: Digest::sha256(b"policy"),
            issued_at: Timestamp::from_unix_seconds(at).expect("time"),
            capability_id: CapabilityId::new("ab".repeat(32)).expect("cap"),
        }
    }

    #[test]
    fn materializes_matching_grant() {
        let cap = issuance(1_000)
            .materialize(&grant())
            .expect("grant applies");
        assert_eq!(cap.max_uses, 3);
        assert_eq!(cap.operation, OperationKind::ReadDocument);
        assert_eq!(cap.id.as_str().len(), 64);
    }

    #[test]
    fn rejects_expired_or_mismatched_grants() {
        // At/after expiry: no authority.
        assert!(issuance(2_000).materialize(&grant()).is_none());
        // Wrong tenant.
        let mut g = grant();
        g.tenant = TenantId::new("other").expect("tenant");
        assert!(issuance(1_000).materialize(&g).is_none());
        // Exact session selector mismatch.
        let mut g = grant();
        g.session = SessionSelector::Exact(
            SessionId::new("ffffffffffffffffffffffffffffffff").expect("session"),
        );
        assert!(issuance(1_000).materialize(&g).is_none());
    }

    #[test]
    fn constraints_permit_expected_arguments() {
        let c = CapabilityConstraints {
            max_amount_minor_units: Some(1_000),
            allowed_currencies: Some(vec![CurrencyCode::new("USD").expect("code")]),
            allowed_accounts: Some(vec![AccountId::new("acct-b").expect("account")]),
            allowed_recipients: Some(vec![RecipientId::new("bob").expect("recipient")]),
            max_body_chars: Some(5),
            ..CapabilityConstraints::default()
        };
        let transfer = Action::TransferFunds(TransferFundsAction {
            from: AccountId::new("acct-a").expect("account"),
            to: AccountId::new("acct-b").expect("account"),
            amount: AmountMinorUnits::new(500).expect("amount"),
            currency: CurrencyCode::new("USD").expect("code"),
            memo: None,
        });
        assert!(c.arguments_permitted(&transfer));

        let too_much = Action::TransferFunds(TransferFundsAction {
            from: AccountId::new("acct-a").expect("account"),
            to: AccountId::new("acct-b").expect("account"),
            amount: AmountMinorUnits::new(1_001).expect("amount"),
            currency: CurrencyCode::new("USD").expect("code"),
            memo: None,
        });
        assert!(!c.arguments_permitted(&too_much));

        let wrong_currency = Action::TransferFunds(TransferFundsAction {
            from: AccountId::new("acct-a").expect("account"),
            to: AccountId::new("acct-b").expect("account"),
            amount: AmountMinorUnits::new(5).expect("amount"),
            currency: CurrencyCode::new("EUR").expect("code"),
            memo: None,
        });
        assert!(!c.arguments_permitted(&wrong_currency));

        let long_body = Action::SendMessage(SendMessageAction {
            inbox: ResourceId::new("inbox:team").expect("inbox"),
            recipient: RecipientId::new("bob").expect("recipient"),
            body: BoundedText::new("123456").expect("body"),
        });
        assert!(!c.arguments_permitted(&long_body));

        let read = Action::ReadDocument(ReadDocumentAction {
            document: ResourceId::new("doc:x").expect("doc"),
        });
        assert!(c.arguments_permitted(&read));
    }

    #[test]
    fn confidentiality_cap_respected() {
        let c = CapabilityConstraints {
            max_confidentiality: Some(Confidentiality::Internal),
            ..CapabilityConstraints::default()
        };
        assert!(c.confidentiality_permitted(Confidentiality::Public));
        assert!(c.confidentiality_permitted(Confidentiality::Internal));
        assert!(!c.confidentiality_permitted(Confidentiality::Confidential));
        assert!(!c.confidentiality_permitted(Confidentiality::Restricted));
    }
}
