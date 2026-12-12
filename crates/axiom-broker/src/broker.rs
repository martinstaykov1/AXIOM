//! The execution broker: sole authority for protected effects.
//!
//! # Execution algorithm (normative, `SPECIFICATION.md` §9)
//!
//! 1. Load the session and trusted context supplied by the gateway.
//! 2. Build broker-owned authorization state (capabilities, committed uses,
//!    revocations, shutdown flag, MAC-verified approval).
//! 3. Call the **pure** [`axiom_core::authz::authorize`] kernel.
//! 4. `Deny` → audit and return; `RequireApproval` → persist a pending request
//!    bound to the exact action and return the challenge.
//! 5. `Allow` → re-check the adapter exists (fail closed), then call
//!    [`crate::store::Store::commit_effect`] (the linearization point) and only
//!    then execute the typed adapter, finalizing the receipt with its outcome.
//!
//! Everything that changes authority state is serialized: the store's single
//! SQLite connection is guarded by a mutex, and the atomic `UPDATE ... WHERE
//! uses < max_uses AND revoked = 0 AND expires_at > now` in the commit
//! transaction is the decision point for consumption. Authorization never
//! awaits while holding a lock.
//!
//! # Crash semantics
//!
//! If the process dies after commit but before the adapter reports, the
//! receipt stays `Uncertain`; [`Broker::recover`] records the scan and nothing
//! is retried. Adapters that are irreversible are surfaced, never replayed.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::{Arc, RwLock};
use std::time::Duration;

use axiom_core::action::{Action, ActionProposal};
use axiom_core::approval::{Approval, ApprovalBinding};
use axiom_core::audit::{AuditEvent, AuditKind};
use axiom_core::authz::{AuthState, TrustedContext, authorize};
use axiom_core::capability::Capability;
use axiom_core::decision::{ApprovalChallenge, Decision, DenyCode};
use axiom_core::digest::{Digest, Nonce};
use axiom_core::ids::{ApprovalId, DestinationId, OperationId, SessionId, TenantId};
use axiom_core::labels::DataLabel;
use axiom_core::policy::{PolicySnapshot, PolicyVersion};
use axiom_core::receipt::{ExecutionReceipt, IdempotencyKey, ReceiptDraft};
use axiom_core::session::{Session, SessionState};
use axiom_core::text::BoundedText;
use axiom_core::time::Timestamp;
use axiom_policy::{AdminKey, ValidatedPolicy};
use serde::Serialize;

use crate::adapter::{EffectAdapter, EffectRequest};
use crate::error::BrokerError;
use crate::store::{PendingApproval, PendingStatus, Store, StoreCounts};

/// Broker runtime configuration.
#[derive(Debug, Clone)]
pub struct BrokerConfig {
    /// Approval request time-to-live in seconds (default 300, max enforced by CLI).
    pub approval_ttl_secs: i64,
    /// Maximum time an adapter may run before the outcome is left uncertain.
    pub adapter_timeout: Duration,
    /// Maximum outstanding pending approvals (abuse control).
    pub max_pending_approvals: usize,
}

impl Default for BrokerConfig {
    fn default() -> Self {
        Self {
            approval_ttl_secs: 300,
            adapter_timeout: Duration::from_secs(30),
            max_pending_approvals: 256,
        }
    }
}

/// Trusted context data supplied by the gateway for one proposal.
///
/// These values come from trusted provenance tracking, never from model output.
#[derive(Debug, Clone)]
pub struct TrustedInput {
    /// Conservative join of data labels in the model context.
    pub context_labels: DataLabel,
    /// Trusted label of the target protected resource, when applicable.
    pub resource_label: Option<DataLabel>,
    /// True when untrusted third-party content influenced the action's control
    /// flow (documents, tool results, other sessions).
    pub control_tainted: bool,
}

/// Public information about a pending approval requirement.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ApprovalRequestInfo {
    /// Random request id the operator approves via the protected admin plane.
    pub request_id: ApprovalId,
    /// Deterministic challenge describing exactly what is being approved.
    pub challenge: ApprovalChallenge,
    /// Request expiry.
    pub expires_at: Timestamp,
}

/// Outcome of one typed action proposal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum ProposalResult {
    /// The effect was committed and executed (or left explicitly uncertain).
    Executed(ExecutionReceipt),
    /// The action was denied; no effect occurred.
    Denied {
        /// Closed denial code.
        code: DenyCode,
    },
    /// A human approval is required before the action can execute.
    ApprovalRequired {
        /// Pending request details.
        request: ApprovalRequestInfo,
    },
}

/// Broker status for dashboards and the CLI.
#[derive(Debug, Clone, Serialize)]
pub struct BrokerStatus {
    /// Active policy version.
    pub policy_version: PolicyVersion,
    /// Active policy digest.
    pub policy_digest: Digest,
    /// Emergency stop acknowledged.
    pub shutdown_ack: bool,
    /// Revocation epoch.
    pub revocation_epoch: u64,
    /// Registered typed adapters.
    pub adapters: Vec<String>,
    /// Durable counts.
    pub sessions: u64,
    /// Active sessions.
    pub active_sessions: u64,
    /// Pending approval requests.
    pub pending_approvals: u64,
    /// Committed-but-unfinalized effects (no automatic retry).
    pub uncertain_receipts: u64,
    /// Total audit events.
    pub audit_events: u64,
}

struct BrokerInner {
    store: Arc<Store>,
    policy: RwLock<ValidatedPolicy>,
    admin_key: AdminKey,
    adapters: HashMap<String, Arc<dyn EffectAdapter>>,
    config: BrokerConfig,
}

impl std::fmt::Debug for BrokerInner {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BrokerInner")
            .field("store", &self.store)
            .field("adapters", &self.adapters.keys().collect::<Vec<_>>())
            .field("config", &self.config)
            .finish_non_exhaustive()
    }
}

/// The execution broker.
///
/// Cloning yields another handle to the same broker state (all clones share the
/// store, policy snapshot, adapters and admin key).
pub struct Broker {
    inner: Arc<BrokerInner>,
}

impl Clone for Broker {
    fn clone(&self) -> Self {
        Self {
            inner: Arc::clone(&self.inner),
        }
    }
}

impl std::fmt::Debug for Broker {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Broker")
            .field("inner", &self.inner)
            .finish()
    }
}

impl Broker {
    /// Create a broker over an open store.
    ///
    /// # Errors
    ///
    /// Returns [`BrokerError`] if adapters share a destination, the policy
    /// version cannot be persisted, or a lock is poisoned.
    pub fn new(
        store: Arc<Store>,
        policy: ValidatedPolicy,
        admin_key: AdminKey,
        adapters: Vec<Arc<dyn EffectAdapter>>,
        config: BrokerConfig,
    ) -> Result<Self, BrokerError> {
        let mut map: HashMap<String, Arc<dyn EffectAdapter>> = HashMap::new();
        for adapter in adapters {
            let destination = adapter.destination().to_string();
            if map.insert(destination.clone(), adapter).is_some() {
                return Err(BrokerError::CorruptData(format!(
                    "duplicate effect adapter destination '{destination}'"
                )));
            }
        }
        let version = policy.snapshot().version;
        store.set_policy_version(version.get())?;
        Ok(Self {
            inner: Arc::new(BrokerInner {
                store,
                policy: RwLock::new(policy),
                admin_key,
                adapters: map,
                config,
            }),
        })
    }

    /// Broker configuration.
    #[must_use]
    pub fn config(&self) -> &BrokerConfig {
        &self.inner.config
    }

    /// Active policy snapshot (cloned; cheap for typical policy sizes).
    ///
    /// # Errors
    ///
    /// Returns [`BrokerError::Poisoned`] if the policy lock is poisoned.
    pub fn policy_snapshot(&self) -> Result<PolicySnapshot, BrokerError> {
        self.inner
            .policy
            .read()
            .map_err(|_| BrokerError::Poisoned)
            .map(|policy| policy.snapshot().clone())
    }

    /// Create a new session and materialize its capabilities from policy.
    ///
    /// # Errors
    ///
    /// Returns [`BrokerError`] if issuance or persistence fails.
    pub fn create_session(
        &self,
        tenant: &TenantId,
        principal: &axiom_core::ids::PrincipalId,
        now: Timestamp,
    ) -> Result<Session, BrokerError> {
        let (session_id, version, capabilities) = {
            let policy = self
                .inner
                .policy
                .read()
                .map_err(|_| BrokerError::Poisoned)?;
            let session_id = SessionId::random()?;
            let capabilities = policy.issue_capabilities(tenant, principal, &session_id, now)?;
            (session_id, policy.snapshot().version, capabilities)
        };
        let session = Session::new(
            session_id,
            axiom_core::session::Principal::new(principal.clone(), tenant.clone()),
            now,
            version,
        );
        self.inner
            .store
            .create_session(&session, &capabilities, now)?;
        Ok(session)
    }

    /// Replace the active policy snapshot.
    ///
    /// Existing active sessions are closed first: their capabilities were
    /// issued under the old policy version and must not remain usable. This is
    /// intentionally conservative (fail closed) rather than migrating authority.
    ///
    /// # Errors
    ///
    /// Returns [`BrokerError`] on storage failure.
    pub fn reload_policy(
        &self,
        policy: ValidatedPolicy,
        now: Timestamp,
    ) -> Result<PolicyVersion, BrokerError> {
        let version = policy.snapshot().version;
        let sessions = self.inner.store.sessions()?;
        for session in sessions {
            if session.state == SessionState::Active {
                self.inner.store.set_session_state(
                    &session.id,
                    SessionState::Closed,
                    now,
                    AuditKind::SessionClosed,
                    "session closed by policy reload",
                )?;
            }
        }
        for tenant in self.inner.store.tenants()? {
            let event = AuditEvent::new(
                0,
                now,
                tenant,
                AuditKind::PolicyLoaded,
                bounded_detail("policy snapshot reloaded; active sessions closed"),
            );
            self.inner.store.append_audit(event)?;
        }
        self.inner.store.set_policy_version(version.get())?;
        *self
            .inner
            .policy
            .write()
            .map_err(|_| BrokerError::Poisoned)? = policy;
        Ok(version)
    }

    /// Approve a pending request after a human decision on the trusted admin
    /// plane. The MAC is computed here with the admin key.
    ///
    /// # Errors
    ///
    /// Returns [`BrokerError`] if the request is unknown, not pending, expired,
    /// or the signed approval cannot be stored.
    pub fn approve_request(
        &self,
        request_id: &ApprovalId,
        approver: &axiom_core::ids::PrincipalId,
        now: Timestamp,
    ) -> Result<Approval, BrokerError> {
        let pending = self
            .inner
            .store
            .pending(request_id)?
            .ok_or(BrokerError::ApprovalRequestNotFound)?;
        if pending.status != PendingStatus::Pending {
            return Err(BrokerError::ApprovalRequestNotPending);
        }
        if pending.binding.expires_at <= now {
            return Err(BrokerError::ApprovalRequestExpired);
        }
        let approval = self.inner.admin_key.sign(
            pending.request_id.clone(),
            pending.binding.clone(),
            approver.clone(),
            now,
        )?;
        self.inner
            .store
            .approve_pending(request_id, &approval, now)?;
        Ok(approval)
    }

    /// Reject a pending request (audited).
    ///
    /// # Errors
    ///
    /// Returns [`BrokerError`] if the request is unknown or not pending.
    pub fn reject_request(
        &self,
        request_id: &ApprovalId,
        now: Timestamp,
    ) -> Result<(), BrokerError> {
        self.inner.store.reject_pending(request_id, now)
    }

    /// Propose a typed action for a session and execute it if authorized.
    ///
    /// `now` is the trusted clock value supplied by the caller; the broker keeps
    /// no clock of its own so decisions are reproducible in tests.
    ///
    /// # Errors
    ///
    /// Returns [`BrokerError`] for unknown sessions, missing adapters, storage
    /// failures, or pending-approval resource exhaustion. Authorization denials
    /// are returned as [`ProposalResult::Denied`], not errors.
    pub async fn propose(
        &self,
        session_id: &SessionId,
        action: Action,
        input: TrustedInput,
        now: Timestamp,
    ) -> Result<ProposalResult, BrokerError> {
        let session = self
            .inner
            .store
            .session(session_id)?
            .ok_or_else(|| BrokerError::SessionNotFound(session_id.to_string()))?;
        let snapshot = self.policy_snapshot()?;
        let proposal = ActionProposal {
            session: session_id.clone(),
            action: action.clone(),
        };
        if proposal.validate().is_err() {
            self.record_decision(
                &session,
                &action,
                Some(DenyCode::InvalidProposal),
                "invalid proposal rejected at broker boundary",
                now,
            )?;
            return Ok(ProposalResult::Denied {
                code: DenyCode::InvalidProposal,
            });
        }

        let flags = self.inner.store.flags()?;
        let mut state = self.build_auth_state(session_id, &action.digest(), now)?;
        state.shutdown_ack = flags.shutdown_ack;
        let context = TrustedContext {
            tenant: session.principal.tenant.clone(),
            principal: session.principal.id.clone(),
            session: session.clone(),
            policy_version: snapshot.version,
            policy_digest: snapshot.digest,
            labels: input.context_labels,
            resource_label: input.resource_label,
            control_tainted: input.control_tainted,
            now,
        };
        let decision = authorize(&context, &snapshot, &proposal, &state);

        match decision {
            Decision::Deny { code } => {
                self.record_decision(&session, &action, Some(code), "authorization denied", now)?;
                Ok(ProposalResult::Denied { code })
            }
            Decision::RequireApproval { challenge } => {
                let pending_count = self.inner.store.pending_count()?;
                let max = u64::try_from(self.inner.config.max_pending_approvals)
                    .map_err(|_| BrokerError::Conversion)?;
                if pending_count >= max {
                    return Err(BrokerError::TooManyPendingApprovals(
                        pending_count,
                        self.inner.config.max_pending_approvals,
                    ));
                }
                let request_id = ApprovalId::random()?;
                let nonce = Nonce::fresh()?;
                let expires_at = now
                    .checked_add_secs(self.inner.config.approval_ttl_secs)
                    .ok_or(BrokerError::Conversion)?;
                let binding = ApprovalBinding {
                    session: session_id.clone(),
                    action_digest: challenge.action_digest,
                    policy_version: challenge.policy_version,
                    policy_digest: challenge.policy_digest,
                    nonce,
                    expires_at,
                };
                let pending = PendingApproval {
                    request_id: request_id.clone(),
                    binding,
                    reason: challenge.reason,
                    created_at: now,
                    status: PendingStatus::Pending,
                };
                self.inner.store.insert_pending(&pending, now)?;
                Ok(ProposalResult::ApprovalRequired {
                    request: ApprovalRequestInfo {
                        request_id,
                        challenge,
                        expires_at,
                    },
                })
            }
            Decision::Allow {
                capability_id,
                policy_version,
            } => {
                let _ = policy_version;
                let destination = action.destination();
                // Fail closed *before* consuming authority if the typed adapter
                // is not configured: nothing must be committed without a way to
                // perform (or deliberately not perform) the effect.
                let adapter = self
                    .inner
                    .adapters
                    .get(destination)
                    .cloned()
                    .ok_or_else(|| BrokerError::NoAdapter(destination.to_string()))?;
                let draft = ReceiptDraft {
                    operation_id: OperationId::random()?,
                    tenant: session.principal.tenant.clone(),
                    session: session_id.clone(),
                    action_digest: action.digest(),
                    capability_id,
                    approval_id: state.approval.as_ref().map(|approval| approval.id.clone()),
                    adapter: DestinationId::new(destination)?,
                    idempotency_key: IdempotencyKey::random()?,
                    decided_at: now,
                };
                let placeholder = match self.inner.store.commit_effect(&draft, now) {
                    Ok(receipt) => receipt,
                    Err(BrokerError::CommitConflict) => {
                        // Intervening revocation/consumption/shutdown: classify the
                        // refreshed decision and deny without any effect.
                        let flags = self.inner.store.flags()?;
                        let mut refreshed =
                            self.build_auth_state(session_id, &action.digest(), now)?;
                        refreshed.shutdown_ack = flags.shutdown_ack;
                        let code = match authorize(&context, &snapshot, &proposal, &refreshed) {
                            Decision::Deny { code } => code,
                            Decision::RequireApproval { .. } => DenyCode::ApprovalInvalid,
                            Decision::Allow { .. } => DenyCode::DefaultDeny,
                        };
                        self.record_decision(
                            &session,
                            &action,
                            Some(code),
                            "effect not committed: authority no longer consumable",
                            now,
                        )?;
                        return Ok(ProposalResult::Denied { code });
                    }
                    Err(error) => return Err(error),
                };
                self.record_decision(
                    &session,
                    &action,
                    None,
                    "authorization allowed; effect committed",
                    now,
                )?;

                let request = EffectRequest {
                    operation_id: draft.operation_id.clone(),
                    action: action.clone(),
                    idempotency_key: draft.idempotency_key.clone(),
                };
                let result = tokio::time::timeout(
                    self.inner.config.adapter_timeout,
                    adapter.execute(request),
                )
                .await;
                match result {
                    Ok(Ok(outcome)) => {
                        let receipt =
                            draft.succeeded(placeholder.committed_at, now, outcome.outcome_digest);
                        self.inner.store.finalize_effect(&receipt)?;
                        Ok(ProposalResult::Executed(receipt))
                    }
                    Ok(Err(failure)) => {
                        let _ = failure;
                        let receipt = draft.failed(placeholder.committed_at, now);
                        self.inner.store.finalize_effect(&receipt)?;
                        Ok(ProposalResult::Executed(receipt))
                    }
                    Err(_elapsed) => {
                        let note = format!(
                            "adapter timeout for destination '{}' ({}): outcome uncertain and never auto-retried",
                            destination,
                            adapter.reversibility().as_str()
                        );
                        let event = AuditEvent::new(
                            0,
                            now,
                            session.principal.tenant.clone(),
                            AuditKind::EffectUncertain,
                            bounded_detail(&note),
                        )
                        .with_session(session_id.clone())
                        .with_operation(draft.operation_id.clone())
                        .with_capability(draft.capability_id.clone())
                        .with_action_digest(draft.action_digest);
                        self.inner.store.append_audit(event)?;
                        Ok(ProposalResult::Executed(placeholder))
                    }
                }
            }
        }
    }

    /// Revoke a session (all authority stops immediately).
    ///
    /// # Errors
    ///
    /// Returns [`BrokerError::SessionNotFound`] for unknown sessions.
    pub fn revoke_session(&self, session: &SessionId, now: Timestamp) -> Result<(), BrokerError> {
        self.inner.store.set_session_state(
            session,
            SessionState::Stopped,
            now,
            AuditKind::SessionRevoked,
            "session revoked administratively",
        )
    }

    /// Revoke a single capability. Returns `true` if this changed state.
    ///
    /// # Errors
    ///
    /// Returns [`BrokerError::CapabilityNotFound`] for unknown capabilities.
    pub fn revoke_capability(
        &self,
        capability: &axiom_core::ids::CapabilityId,
        now: Timestamp,
    ) -> Result<bool, BrokerError> {
        self.inner.store.revoke_capability(capability, now)
    }

    /// Emergency stop: durably disable all new effects and acknowledge.
    ///
    /// # Errors
    ///
    /// Returns [`BrokerError`] on storage failure.
    pub fn emergency_stop(&self, now: Timestamp) -> Result<(), BrokerError> {
        self.inner.store.emergency_stop(now)?;
        Ok(())
    }

    /// Run the crash-recovery scan (never retries effects).
    ///
    /// # Errors
    ///
    /// Returns [`BrokerError`] on storage failure.
    pub fn recover(&self, now: Timestamp) -> Result<crate::store::RecoveryReport, BrokerError> {
        self.inner.store.recover(now)
    }

    /// Session lookup (used by the gateway for tenant/session separation and
    /// status display).
    ///
    /// # Errors
    ///
    /// Returns [`BrokerError`] on storage failure.
    pub fn session(&self, session: &SessionId) -> Result<Option<Session>, BrokerError> {
        self.inner.store.session(session)
    }

    /// Append a trusted, gateway-originated audit event (e.g. model call
    /// outcomes) to a tenant's hash chain. The detail text must be trusted and
    /// must not contain prompts, responses or secrets.
    ///
    /// # Errors
    ///
    /// Returns [`BrokerError`] on storage failure.
    pub fn record_event(
        &self,
        tenant: &TenantId,
        kind: AuditKind,
        session: Option<SessionId>,
        detail: &str,
        at: Timestamp,
    ) -> Result<(), BrokerError> {
        let mut event = AuditEvent::new(0, at, tenant.clone(), kind, bounded_detail(detail));
        if let Some(session) = session {
            event = event.with_session(session);
        }
        self.inner.store.append_audit(event)?;
        Ok(())
    }

    /// Receipt lookup.
    ///
    /// # Errors
    ///
    /// Returns [`BrokerError`] on storage failure.
    pub fn receipt(
        &self,
        operation: &OperationId,
    ) -> Result<Option<ExecutionReceipt>, BrokerError> {
        self.inner.store.receipt(operation)
    }

    /// Pending approval request lookup (admin plane only).
    ///
    /// # Errors
    ///
    /// Returns [`BrokerError`] on storage failure.
    pub fn pending(&self, request: &ApprovalId) -> Result<Option<PendingApproval>, BrokerError> {
        self.inner.store.pending(request)
    }

    /// Audit events for a tenant.
    ///
    /// # Errors
    ///
    /// Returns [`BrokerError`] on storage failure.
    pub fn audit_events(
        &self,
        tenant: &TenantId,
        after_seq: u64,
        limit: usize,
    ) -> Result<Vec<AuditEvent>, BrokerError> {
        self.inner.store.audit_events(tenant, after_seq, limit)
    }

    /// Verify a tenant's audit hash chain.
    ///
    /// # Errors
    ///
    /// Returns [`BrokerError::AuditChain`] if tampered/corrupt.
    pub fn verify_audit_chain(&self, tenant: &TenantId) -> Result<(), BrokerError> {
        self.inner.store.verify_audit_chain(tenant)
    }

    /// Status snapshot for dashboards/CLI.
    ///
    /// # Errors
    ///
    /// Returns [`BrokerError`] on storage failure.
    pub fn status(&self) -> Result<BrokerStatus, BrokerError> {
        let snapshot = self.policy_snapshot()?;
        let flags = self.inner.store.flags()?;
        let counts: StoreCounts = self.inner.store.status_counts()?;
        let mut adapters: Vec<String> = self.inner.adapters.keys().cloned().collect();
        adapters.sort();
        Ok(BrokerStatus {
            policy_version: snapshot.version,
            policy_digest: snapshot.digest,
            shutdown_ack: flags.shutdown_ack,
            revocation_epoch: flags.revocation_epoch,
            adapters,
            sessions: counts.sessions,
            active_sessions: counts.active_sessions,
            pending_approvals: counts.pending_approvals,
            uncertain_receipts: counts.uncertain_receipts,
            audit_events: counts.audit_events,
        })
    }

    // -- internals ---------------------------------------------------------

    fn build_auth_state(
        &self,
        session_id: &SessionId,
        action_digest: &Digest,
        now: Timestamp,
    ) -> Result<AuthState, BrokerError> {
        let stored = self.inner.store.capabilities_for_session(session_id)?;
        let mut capabilities: Vec<Capability> = Vec::with_capacity(stored.len());
        let mut used: BTreeMap<axiom_core::ids::CapabilityId, u32> = BTreeMap::new();
        let mut revoked: BTreeSet<axiom_core::ids::CapabilityId> = BTreeSet::new();
        for item in stored {
            if item.uses > 0 {
                used.insert(item.capability.id.clone(), item.uses);
            }
            if item.revoked {
                revoked.insert(item.capability.id.clone());
            }
            capabilities.push(item.capability);
        }
        let approval = self
            .inner
            .store
            .approval_for(session_id, action_digest, now)?
            .filter(|approval| {
                // Defence in depth: the kernel trusts only MAC-verified
                // approvals. A stored record whose MAC does not verify under
                // the admin key (forgery or store tampering) is dropped, so
                // the proposal falls back to RequireApproval instead of
                // executing.
                self.inner.admin_key.verify(approval).is_ok()
            });
        Ok(AuthState {
            capabilities,
            used,
            revoked,
            shutdown_ack: false,
            approval,
            approval_uses: 0,
        })
    }

    fn record_decision(
        &self,
        session: &Session,
        action: &Action,
        code: Option<DenyCode>,
        note: &str,
        at: Timestamp,
    ) -> Result<(), BrokerError> {
        let mut event = AuditEvent::new(
            0,
            at,
            session.principal.tenant.clone(),
            AuditKind::AuthorizationDecision,
            bounded_detail(note),
        )
        .with_session(session.id.clone())
        .with_action_digest(action.digest());
        if let Some(code) = code {
            event = event.with_decision(code);
        }
        self.inner.store.append_audit(event)?;
        Ok(())
    }
}

fn bounded_detail(value: &str) -> BoundedText<512> {
    let truncated: String = value.chars().take(500).collect();
    BoundedText::new(truncated).unwrap_or_else(|_| BoundedText::empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_config_is_conservative() {
        let config = BrokerConfig::default();
        assert_eq!(config.approval_ttl_secs, 300);
        assert_eq!(config.adapter_timeout, Duration::from_secs(30));
        assert_eq!(config.max_pending_approvals, 256);
    }

    #[test]
    fn bounded_detail_truncates() {
        let detail = bounded_detail(&"y".repeat(10_000));
        assert!(detail.char_len() <= 500);
    }
}
