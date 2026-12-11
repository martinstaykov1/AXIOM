//! The pure, deterministic authorization kernel.
//!
//! `authorize(trusted_context, policy, proposed_action, state)` is the single
//! decision point for protected effects. It performs no I/O, reads no clock,
//! allocates no randomness and never calls a model. Mandatory operator rules
//! are evaluated before capabilities and cannot be overridden by approvals.
//!
//! # Contract
//!
//! * The caller must pass trusted context: labels and `control_tainted` come
//!   from trusted provenance, never from model-supplied data.
//! * An [`Approval`] present in [`AuthState`] **must already have a verified
//!   MAC** (the broker verifies it with the admin key); this function validates
//!   its exact binding, expiry and single-use status.
//! * `AuthState::used` records committed consumption counts. The broker
//!   performs the actual atomic consumption at its linearization point after
//!   this function returns `Allow`.
//!
//! # Security caveat
//!
//! This is an implementation of a specification, not a proof. See
//! `formal/Axiom.tla` and `EVIDENCE.md` for the finite-state model and its
//! trace-conformance scope.

use std::collections::{BTreeMap, BTreeSet};

use crate::action::{Action, ActionProposal, RiskClass};
use crate::approval::Approval;
use crate::capability::Capability;
use crate::decision::{ApprovalChallenge, ApprovalReason, Decision, DenyCode};
use crate::digest::Digest;
use crate::ids::{CapabilityId, PrincipalId, SessionId, TenantId};
use crate::labels::{Confidentiality, DataLabel};
use crate::policy::{PolicySnapshot, PolicyVersion};
use crate::session::Session;
use crate::time::Timestamp;

/// Trusted context assembled by the broker from authenticated session state and
/// trusted provenance. Never populated from model output.
#[derive(Debug, Clone)]
pub struct TrustedContext {
    /// Tenant of the authenticated session.
    pub tenant: TenantId,
    /// Authenticated principal.
    pub principal: PrincipalId,
    /// Full session record (state, principal, policy version).
    pub session: Session,
    /// Policy version in force.
    pub policy_version: PolicyVersion,
    /// Policy digest in force.
    pub policy_digest: Digest,
    /// Conservative join of all data labels currently in the model context.
    pub labels: DataLabel,
    /// Trusted label of the target protected resource, when applicable.
    ///
    /// The broker supplies this from trusted resource metadata. `None` means
    /// "unknown"; capabilities with a confidentiality constraint then fail
    /// closed for read/query operations.
    pub resource_label: Option<DataLabel>,
    /// True when untrusted third-party content (documents, tool results, other
    /// sessions) influenced the proposed action's control flow.
    pub control_tainted: bool,
    /// Trusted current time.
    pub now: Timestamp,
}

/// Mutable authorization state maintained by the broker (snapshot passed to the
/// pure kernel).
#[derive(Debug, Clone, Default)]
pub struct AuthState {
    /// Capabilities issued to this session.
    pub capabilities: Vec<Capability>,
    /// Committed use counts per capability.
    pub used: BTreeMap<CapabilityId, u32>,
    /// Explicitly revoked capabilities.
    pub revoked: BTreeSet<CapabilityId>,
    /// Emergency stop acknowledged (durable).
    pub shutdown_ack: bool,
    /// Human approval supplied for this proposal, MAC already verified.
    pub approval: Option<Approval>,
    /// Number of committed uses of the supplied approval.
    pub approval_uses: u32,
}

impl AuthState {
    /// True if the capability has been explicitly revoked.
    #[must_use]
    pub fn is_revoked(&self, id: &CapabilityId) -> bool {
        self.revoked.contains(id)
    }

    /// Committed use count for a capability.
    #[must_use]
    pub fn uses(&self, id: &CapabilityId) -> u32 {
        self.used.get(id).copied().unwrap_or(0)
    }
}

/// Authorize a proposed action. See module documentation for the contract.
#[must_use]
pub fn authorize(
    ctx: &TrustedContext,
    policy: &PolicySnapshot,
    proposal: &ActionProposal,
    state: &AuthState,
) -> Decision {
    // 1. Emergency stop: nothing new may commit after an acknowledged stop.
    if state.shutdown_ack {
        return Decision::Deny {
            code: DenyCode::Shutdown,
        };
    }

    // 2. The policy snapshot handed to the kernel must match the trusted
    //    context; a mismatch would allow stale authority, so fail closed.
    if policy.version != ctx.policy_version || policy.digest != ctx.policy_digest {
        return Decision::Deny {
            code: DenyCode::PolicyVersionMismatch,
        };
    }

    // 3. Session validity and tenant/principal binding.
    if proposal.session != ctx.session.id
        || !ctx.session.is_active()
        || ctx.session.principal.id != ctx.principal
        || ctx.session.principal.tenant != ctx.tenant
    {
        return Decision::Deny {
            code: DenyCode::SessionInvalid,
        };
    }

    // 4. Proposal validity (defence in depth: normally rejected at the edge).
    if proposal.validate().is_err() {
        return Decision::Deny {
            code: DenyCode::InvalidProposal,
        };
    }

    let action = &proposal.action;
    let operation = action.kind();
    let mandatory = &policy.mandatory;

    // 5. Mandatory operator prohibitions — approval can never override these.
    if mandatory.forbid_operations.contains(&operation) {
        return deny(DenyCode::MandatoryProhibition);
    }
    if mandatory.forbid_untrusted_control_effects
        && ctx.control_tainted
        && action.risk_class() >= RiskClass::Medium
    {
        return deny(DenyCode::MandatoryProhibition);
    }
    if mandatory.forbid_confidential_release
        && action.is_release()
        && ctx.labels.confidentiality >= Confidentiality::Confidential
    {
        return deny(DenyCode::MandatoryProhibition);
    }
    if let Action::TransferFunds(transfer) = action {
        if transfer.amount.get() > mandatory.max_transfer_minor_units {
            return deny(DenyCode::MandatoryProhibition);
        }
        if !mandatory.allowed_currencies.contains(&transfer.currency) {
            return deny(DenyCode::MandatoryProhibition);
        }
    }

    // 6. Capability matching with precise denial reasons.
    let selected = match select_capability(ctx, action, state) {
        Ok(capability) => capability,
        Err(code) => return deny(code),
    };

    // 7. Approval requirement and single-use binding validation.
    let approval_required_by_policy = mandatory.require_approval_operations.contains(&operation);
    let approval_required_by_grant =
        selected.constraints.require_approval_if_untrusted && ctx.control_tainted;
    if approval_required_by_policy || approval_required_by_grant {
        match &state.approval {
            None => {
                let reason = if approval_required_by_policy {
                    ApprovalReason::MandatoryOperation
                } else if ctx.control_tainted {
                    ApprovalReason::UntrustedControl
                } else {
                    ApprovalReason::GrantConstraint
                };
                return Decision::RequireApproval {
                    challenge: ApprovalChallenge {
                        session: proposal.session.clone(),
                        action_digest: action.digest(),
                        policy_version: ctx.policy_version,
                        policy_digest: ctx.policy_digest,
                        reason,
                    },
                };
            }
            Some(approval) => {
                if !approval.binds(
                    &proposal.session,
                    &action.digest(),
                    ctx.policy_version,
                    &ctx.policy_digest,
                ) || approval.binding.expires_at <= ctx.now
                    || state.approval_uses >= 1
                    || approval.approved_at > ctx.now
                {
                    return deny(DenyCode::ApprovalInvalid);
                }
            }
        }
    }

    Decision::Allow {
        capability_id: selected.id.clone(),
        policy_version: ctx.policy_version,
    }
}

fn deny(code: DenyCode) -> Decision {
    Decision::Deny { code }
}

/// Find an eligible capability, reporting the most relevant denial reason when
/// none qualifies. Iteration order is the trusted state order, so the decision
/// is deterministic for identical inputs.
fn select_capability<'a>(
    ctx: &TrustedContext,
    action: &Action,
    state: &'a AuthState,
) -> Result<&'a Capability, DenyCode> {
    let mut saw_policy_mismatch = false;
    let mut saw_revoked = false;
    let mut saw_expired = false;
    let mut saw_exhausted = false;
    let mut saw_constraint = false;

    for cap in &state.capabilities {
        if cap.tenant != ctx.tenant
            || cap.principal != ctx.principal
            || cap.session != ctx.session.id
            || cap.operation != action.kind()
            || cap.resource.as_str() != action.scope_resource()
            || cap.destination.as_str() != action.destination()
        {
            continue;
        }

        if cap.policy_version != ctx.policy_version || cap.policy_digest != ctx.policy_digest {
            saw_policy_mismatch = true;
            continue;
        }
        if state.is_revoked(&cap.id) {
            saw_revoked = true;
            continue;
        }
        if cap.expires_at <= ctx.now {
            saw_expired = true;
            continue;
        }
        if state.uses(&cap.id) >= cap.max_uses {
            saw_exhausted = true;
            continue;
        }
        if !cap.constraints.arguments_permitted(action) {
            saw_constraint = true;
            continue;
        }
        if !confidentiality_permitted(cap, ctx, action) {
            saw_constraint = true;
            continue;
        }
        return Ok(cap);
    }

    Err(if saw_revoked {
        DenyCode::CapabilityRevoked
    } else if saw_policy_mismatch {
        DenyCode::PolicyVersionMismatch
    } else if saw_expired {
        DenyCode::CapabilityExpired
    } else if saw_exhausted {
        DenyCode::CapabilityExhausted
    } else if saw_constraint {
        DenyCode::ConstraintViolation
    } else {
        DenyCode::CapabilityMissing
    })
}

/// Check the confidentiality constraint against trusted resource metadata.
///
/// For read/query operations the protected resource's trusted label is
/// required when the capability sets a maximum confidentiality: missing
/// metadata fails closed. For write/egress operations the context label is the
/// data being handled.
fn confidentiality_permitted(cap: &Capability, ctx: &TrustedContext, action: &Action) -> bool {
    let Some(max) = cap.constraints.max_confidentiality else {
        return true;
    };
    let data_confidentiality = match action {
        Action::ReadDocument(_) | Action::QueryRecords(_) => {
            let Some(resource_label) = &ctx.resource_label else {
                return false;
            };
            resource_label.confidentiality
        }
        _ => ctx.labels.confidentiality,
    };
    data_confidentiality <= max
}

/// Session identifier for audit correlation without exposing state.
#[must_use]
pub fn decision_session(proposal: &ActionProposal) -> &SessionId {
    &proposal.session
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::action::{
        ActionProposal, AmountMinorUnits, CurrencyCode, ReadDocumentAction, SendMessageAction,
        StructuredQuery, TransferFundsAction, WriteArtifactAction,
    };
    use crate::approval::ApprovalBinding;
    use crate::capability::{
        Capability, CapabilityConstraints, CapabilityGrant, IssuanceContext, SessionSelector,
    };
    use crate::digest::{Digest, MacTag, Nonce};
    use crate::ids::{
        AccountId, ApprovalId, DestinationId, GrantId, PrincipalId, RecipientId, ResourceId,
        SessionId, TenantId,
    };
    use crate::labels::{DataLabel, Integrity};
    use crate::policy::{MandatoryRules, PolicySnapshot, PolicyVersion};
    use crate::session::{Principal, Session, SessionState};
    use crate::text::BoundedText;
    use crate::time::Timestamp;
    use std::collections::BTreeSet;

    const NOW: i64 = 1_000;

    struct Fixture {
        ctx: TrustedContext,
        policy: PolicySnapshot,
        state: AuthState,
    }

    fn tenant() -> TenantId {
        TenantId::new("acme").expect("tenant")
    }
    fn principal_id() -> PrincipalId {
        PrincipalId::new("alice").expect("principal")
    }
    fn session_id() -> SessionId {
        SessionId::new("00112233445566778899aabbccddeeff").expect("session")
    }
    fn policy_version() -> PolicyVersion {
        PolicyVersion::new(3).expect("version")
    }
    fn policy_digest() -> Digest {
        Digest::sha256(b"policy-v3")
    }

    fn session() -> Session {
        Session::new(
            session_id(),
            Principal::new(principal_id(), tenant()),
            Timestamp::from_unix_seconds(1).expect("time"),
            policy_version(),
        )
    }

    fn base_ctx() -> TrustedContext {
        TrustedContext {
            tenant: tenant(),
            principal: principal_id(),
            session: session(),
            policy_version: policy_version(),
            policy_digest: policy_digest(),
            labels: DataLabel::internal_untrusted(),
            resource_label: None,
            control_tainted: false,
            now: Timestamp::from_unix_seconds(NOW).expect("time"),
        }
    }

    fn base_policy() -> PolicySnapshot {
        PolicySnapshot::new(
            policy_version(),
            policy_digest(),
            MandatoryRules {
                forbid_operations: BTreeSet::new(),
                require_approval_operations: BTreeSet::new(),
                forbid_untrusted_control_effects: false,
                forbid_confidential_release: false,
                max_transfer_minor_units: 100_000,
                allowed_currencies: vec![CurrencyCode::new("USD").expect("code")],
            },
        )
    }

    fn read_action(document: &str) -> Action {
        Action::ReadDocument(ReadDocumentAction {
            document: ResourceId::new(document).expect("document"),
        })
    }

    fn capability_for(action: &Action) -> Capability {
        let grant = CapabilityGrant {
            id: GrantId::new("g-test").expect("grant"),
            tenant: tenant(),
            principal: principal_id(),
            session: SessionSelector::Any,
            operation: action.kind(),
            resource: ResourceId::new(action.scope_resource()).expect("resource id"),
            destination: DestinationId::new(action.destination()).expect("destination"),
            constraints: CapabilityConstraints::default(),
            expires_at: Timestamp::from_unix_seconds(NOW + 1_000).expect("time"),
            max_uses: 5,
        };
        let issuance = IssuanceContext {
            tenant: tenant(),
            principal: principal_id(),
            session: session_id(),
            policy_version: policy_version(),
            policy_digest: policy_digest(),
            issued_at: Timestamp::from_unix_seconds(NOW - 10).expect("time"),
            capability_id: CapabilityId::new("ab".repeat(32)).expect("cap"),
        };
        issuance.materialize(&grant).expect("grant applies")
    }

    fn proposal(action: Action) -> ActionProposal {
        ActionProposal {
            session: session_id(),
            action,
        }
    }

    fn fixture() -> Fixture {
        Fixture {
            ctx: base_ctx(),
            policy: base_policy(),
            state: AuthState::default(),
        }
    }

    fn allow_decision(f: &Fixture) -> Decision {
        authorize(
            &f.ctx,
            &f.policy,
            &proposal(read_action("doc:report")),
            &f.state,
        )
    }

    fn valid_approval(f: &Fixture, action: &Action) -> Approval {
        let binding = ApprovalBinding {
            session: session_id(),
            action_digest: action.digest(),
            policy_version: f.ctx.policy_version,
            policy_digest: f.ctx.policy_digest,
            nonce: Nonce::from_bytes([1u8; 32]),
            expires_at: Timestamp::from_unix_seconds(NOW + 60).expect("time"),
        };
        Approval {
            id: ApprovalId::new("cd".repeat(32)).expect("approval"),
            binding,
            approved_by: PrincipalId::new("operator").expect("approver"),
            approved_at: Timestamp::from_unix_seconds(NOW - 1).expect("time"),
            mac: MacTag::from_mac_bytes([1u8; 32]),
        }
    }

    #[test]
    fn default_deny_without_capability() {
        let f = fixture();
        let decision = allow_decision(&f);
        assert_eq!(decision.deny_code(), Some(DenyCode::CapabilityMissing));
    }

    #[test]
    fn allows_matching_capability() {
        let mut f = fixture();
        let action = read_action("doc:report");
        f.state.capabilities.push(capability_for(&action));
        let decision = allow_decision(&f);
        assert!(decision.is_allow(), "{decision:?}");
        if let Decision::Allow { capability_id, .. } = decision {
            assert_eq!(capability_id.as_str().len(), 64);
        }
    }

    #[test]
    fn denied_after_emergency_stop() {
        let mut f = fixture();
        let action = read_action("doc:report");
        f.state.capabilities.push(capability_for(&action));
        f.state.shutdown_ack = true;
        assert_eq!(allow_decision(&f).deny_code(), Some(DenyCode::Shutdown));
    }

    #[test]
    fn denied_when_session_inactive_or_mismatched() {
        let mut f = fixture();
        let action = read_action("doc:report");
        f.state.capabilities.push(capability_for(&action));
        for state in [SessionState::Closed, SessionState::Stopped] {
            let mut f2 = fixture();
            f2.state = f.state.clone();
            f2.ctx.session.state = state;
            assert_eq!(
                allow_decision(&f2).deny_code(),
                Some(DenyCode::SessionInvalid)
            );
        }
        // Proposal for a different session.
        let mut f3 = fixture();
        f3.state = f.state.clone();
        let wrong = ActionProposal {
            session: SessionId::new("ffffffffffffffffffffffffffffffff").expect("session"),
            action,
        };
        assert_eq!(
            authorize(&f3.ctx, &f3.policy, &wrong, &f3.state).deny_code(),
            Some(DenyCode::SessionInvalid)
        );
    }

    #[test]
    fn denied_on_policy_mismatch() {
        let mut f = fixture();
        let action = read_action("doc:report");
        f.state.capabilities.push(capability_for(&action));
        f.policy.version = PolicyVersion::new(4).expect("version");
        assert_eq!(
            allow_decision(&f).deny_code(),
            Some(DenyCode::PolicyVersionMismatch)
        );
    }

    #[test]
    fn capability_lifecycle_denials() {
        let action = read_action("doc:report");

        let mut expired = fixture();
        expired.state.capabilities.push(capability_for(&action));
        expired.ctx.now = Timestamp::from_unix_seconds(NOW + 1_000).expect("time");
        assert_eq!(
            allow_decision(&expired).deny_code(),
            Some(DenyCode::CapabilityExpired)
        );

        let mut revoked = fixture();
        let cap = capability_for(&action);
        revoked.state.revoked.insert(cap.id.clone());
        revoked.state.capabilities.push(cap);
        assert_eq!(
            allow_decision(&revoked).deny_code(),
            Some(DenyCode::CapabilityRevoked)
        );

        let mut exhausted = fixture();
        let cap = capability_for(&action);
        exhausted.state.used.insert(cap.id.clone(), cap.max_uses);
        exhausted.state.capabilities.push(cap);
        assert_eq!(
            allow_decision(&exhausted).deny_code(),
            Some(DenyCode::CapabilityExhausted)
        );

        let mut stale = fixture();
        let cap = capability_for(&action);
        stale.state.capabilities.push(Capability {
            policy_version: PolicyVersion::new(2).expect("version"),
            ..cap
        });
        assert_eq!(
            allow_decision(&stale).deny_code(),
            Some(DenyCode::PolicyVersionMismatch)
        );
    }

    #[test]
    fn constraint_violations_denied() {
        let action = read_action("doc:report");
        let mut f = fixture();
        let cap = capability_for(&action);
        f.state.capabilities.push(Capability {
            constraints: CapabilityConstraints {
                max_confidentiality: Some(Confidentiality::Internal),
                ..CapabilityConstraints::default()
            },
            ..cap
        });
        // No trusted resource label => fail closed.
        assert_eq!(
            allow_decision(&f).deny_code(),
            Some(DenyCode::ConstraintViolation)
        );
        // Trusted label within clearance => allowed.
        f.ctx.resource_label = Some(DataLabel::new(
            Confidentiality::Internal,
            Integrity::Trusted,
        ));
        assert!(allow_decision(&f).is_allow());
        // Confidential resource above clearance => denied.
        f.ctx.resource_label = Some(DataLabel::new(
            Confidentiality::Confidential,
            Integrity::Trusted,
        ));
        assert_eq!(
            allow_decision(&f).deny_code(),
            Some(DenyCode::ConstraintViolation)
        );
    }

    #[test]
    fn mandatory_rules_cannot_be_overridden() {
        let action = read_action("doc:report");
        let mut f = fixture();
        f.state.capabilities.push(capability_for(&action));
        f.policy.mandatory.forbid_operations.insert(action.kind());
        // Even an otherwise valid approval cannot override.
        let approval = valid_approval(&f, &action);
        f.state.approval = Some(approval);
        assert_eq!(
            allow_decision(&f).deny_code(),
            Some(DenyCode::MandatoryProhibition)
        );
    }

    #[test]
    fn untrusted_control_forbidden_by_mandatory_rule() {
        // Medium-risk effect tainted by untrusted third-party content.
        let write = Action::WriteArtifact(WriteArtifactAction {
            artifact: ResourceId::new("artifact:notes").expect("artifact"),
            content: BoundedText::new("x").expect("content"),
        });
        let mut f = fixture();
        f.state.capabilities.push(capability_for(&write));
        f.policy.mandatory.forbid_untrusted_control_effects = true;
        f.ctx.control_tainted = true;
        let decision = authorize(&f.ctx, &f.policy, &proposal(write.clone()), &f.state);
        assert_eq!(decision.deny_code(), Some(DenyCode::MandatoryProhibition));
        // Without untrusted control the same effect is allowed.
        f.ctx.control_tainted = false;
        f.policy.mandatory.forbid_untrusted_control_effects = false;
        assert!(authorize(&f.ctx, &f.policy, &proposal(write), &f.state).is_allow());

        // Low-risk reads are not blocked by untrusted control taint.
        let read = read_action("doc:report");
        let mut f2 = fixture();
        f2.state.capabilities.push(capability_for(&read));
        f2.policy.mandatory.forbid_untrusted_control_effects = true;
        f2.ctx.control_tainted = true;
        assert!(authorize(&f2.ctx, &f2.policy, &proposal(read.clone()), &f2.state).is_allow());
    }

    #[test]
    fn confidential_release_forbidden() {
        let send = Action::SendMessage(SendMessageAction {
            inbox: ResourceId::new("inbox:team").expect("inbox"),
            recipient: RecipientId::new("bob").expect("recipient"),
            body: BoundedText::new("report summary").expect("body"),
        });
        let mut f = fixture();
        f.state.capabilities.push(capability_for(&send));
        f.policy.mandatory.forbid_confidential_release = true;
        f.ctx.labels = DataLabel::new(Confidentiality::Confidential, Integrity::Untrusted);
        let decision = authorize(&f.ctx, &f.policy, &proposal(send.clone()), &f.state);
        assert_eq!(decision.deny_code(), Some(DenyCode::MandatoryProhibition));
        // Internal data may be released under this rule.
        f.ctx.labels = DataLabel::internal_untrusted();
        assert!(authorize(&f.ctx, &f.policy, &proposal(send), &f.state).is_allow());
    }

    #[test]
    fn transfer_limits_enforced_by_mandatory_rules() {
        let mut f = fixture();
        let transfer = Action::TransferFunds(TransferFundsAction {
            from: AccountId::new("acct-a").expect("account"),
            to: AccountId::new("acct-b").expect("account"),
            amount: AmountMinorUnits::new(200_000).expect("amount"),
            currency: CurrencyCode::new("USD").expect("code"),
            memo: None,
        });
        f.state.capabilities.push(capability_for(&transfer));
        assert_eq!(
            authorize(&f.ctx, &f.policy, &proposal(transfer), &f.state).deny_code(),
            Some(DenyCode::MandatoryProhibition)
        );

        let bad_currency = Action::TransferFunds(TransferFundsAction {
            from: AccountId::new("acct-a").expect("account"),
            to: AccountId::new("acct-b").expect("account"),
            amount: AmountMinorUnits::new(10).expect("amount"),
            currency: CurrencyCode::new("EUR").expect("code"),
            memo: None,
        });
        f.state.capabilities.push(capability_for(&bad_currency));
        assert_eq!(
            authorize(&f.ctx, &f.policy, &proposal(bad_currency), &f.state).deny_code(),
            Some(DenyCode::MandatoryProhibition)
        );
    }

    #[test]
    fn approval_flow_requires_then_accepts_exactly_bound_approval() {
        let action = read_action("doc:report");
        let mut f = fixture();
        f.state.capabilities.push(capability_for(&action));
        f.policy
            .mandatory
            .require_approval_operations
            .insert(action.kind());

        // No approval yet -> challenge.
        let first = allow_decision(&f);
        assert!(first.is_approval_required(), "{first:?}");
        if let Decision::RequireApproval { challenge } = &first {
            assert_eq!(challenge.action_digest, action.digest());
            assert_eq!(challenge.reason, ApprovalReason::MandatoryOperation);
        }
        // Determinism: identical inputs, identical challenge.
        assert_eq!(first, allow_decision(&f));

        // Valid approval -> allow.
        f.state.approval = Some(valid_approval(&f, &action));
        assert!(allow_decision(&f).is_allow());

        // Replayed (already used) approval -> deny.
        f.state.approval_uses = 1;
        assert_eq!(
            allow_decision(&f).deny_code(),
            Some(DenyCode::ApprovalInvalid)
        );

        // Expired approval -> deny.
        f.state.approval_uses = 0;
        if let Some(approval) = &mut f.state.approval {
            approval.binding.expires_at = Timestamp::from_unix_seconds(NOW - 1).expect("time");
        }
        assert_eq!(
            allow_decision(&f).deny_code(),
            Some(DenyCode::ApprovalInvalid)
        );

        // Redirected to a different action -> deny.
        f.state.approval = Some(valid_approval(
            &f,
            &Action::read_document(ResourceId::new("doc:other").expect("resource")),
        ));
        assert_eq!(
            allow_decision(&f).deny_code(),
            Some(DenyCode::ApprovalInvalid)
        );
    }

    #[test]
    fn grant_level_approval_when_untrusted() {
        let action = read_action("doc:report");
        let mut f = fixture();
        let cap = capability_for(&action);
        f.state.capabilities.push(Capability {
            constraints: CapabilityConstraints {
                require_approval_if_untrusted: true,
                ..CapabilityConstraints::default()
            },
            ..cap
        });
        f.ctx.control_tainted = true;
        let decision = allow_decision(&f);
        assert!(decision.is_approval_required());
        if let Decision::RequireApproval { challenge } = &decision {
            assert_eq!(challenge.reason, ApprovalReason::UntrustedControl);
        }
    }

    #[test]
    fn write_artifact_rules_and_query_validation() {
        let action = Action::WriteArtifact(WriteArtifactAction {
            artifact: ResourceId::new("artifact:notes").expect("artifact"),
            content: BoundedText::new("x").expect("content"),
        });
        let mut f = fixture();
        f.state.capabilities.push(capability_for(&action));
        let decision = authorize(&f.ctx, &f.policy, &proposal(action.clone()), &f.state);
        assert!(decision.is_allow());

        // Odd/even range survives typed validation differently at the boundary;
        // here we assert the kernel still defends in depth.
        let bad_range = Action::QueryRecords(crate::action::QueryRecordsAction {
            dataset: ResourceId::new("dataset:x").expect("dataset"),
            query: StructuredQuery::ByFieldRange {
                field: crate::ids::FieldName::new("amount").expect("field"),
                min: 9,
                max: 2,
            },
        });
        let mut f2 = fixture();
        f2.state.capabilities.push(capability_for(&bad_range));
        assert_eq!(
            authorize(&f2.ctx, &f2.policy, &proposal(bad_range), &f2.state).deny_code(),
            Some(DenyCode::InvalidProposal)
        );
    }

    #[test]
    fn wrong_tenant_and_principal_never_match() {
        let action = read_action("doc:report");
        let mut f = fixture();
        let cap = capability_for(&action);
        f.state.capabilities.push(Capability {
            tenant: TenantId::new("other").expect("tenant"),
            ..cap
        });
        assert_eq!(
            allow_decision(&f).deny_code(),
            Some(DenyCode::CapabilityMissing)
        );
        // Cross-tenant context: session tenant is acme but ctx claims other.
        f.ctx.tenant = TenantId::new("other").expect("tenant");
        assert_eq!(
            allow_decision(&f).deny_code(),
            Some(DenyCode::SessionInvalid)
        );
    }

    #[test]
    fn authorization_is_deterministic() {
        let action = read_action("doc:report");
        let mut f = fixture();
        f.state.capabilities.push(capability_for(&action));
        let a = allow_decision(&f);
        let b = allow_decision(&f);
        assert_eq!(a, b);
    }
}
