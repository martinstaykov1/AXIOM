//! Sessions, principals and user intent.
//!
//! A session binds an authenticated principal (tenant-scoped) to the policy
//! version in force when it was created. All capability records, approvals,
//! receipts and audit events are scoped to a session and tenant, which is the
//! basis of the cross-tenant isolation invariant.

use serde::{Deserialize, Serialize};

use crate::ids::{IntentId, PrincipalId, SessionId, TenantId};
use crate::labels::DataLabel;
use crate::policy::PolicyVersion;
use crate::text::BoundedText;
use crate::time::Timestamp;

/// An authenticated principal inside a tenant.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Principal {
    /// Stable principal identifier (lowercase slug).
    pub id: PrincipalId,
    /// Owning tenant; principals never span tenants.
    pub tenant: TenantId,
}

impl Principal {
    /// Construct a principal.
    #[must_use]
    pub fn new(id: PrincipalId, tenant: TenantId) -> Self {
        Self { id, tenant }
    }
}

/// Lifecycle state of a session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionState {
    /// Session may authorize and execute effects.
    Active,
    /// Session closed normally; no new effects.
    Closed,
    /// Session revoked administratively; no new effects ever.
    Stopped,
}

impl SessionState {
    /// True only for [`SessionState::Active`].
    #[must_use]
    pub fn is_active(self) -> bool {
        matches!(self, Self::Active)
    }
}

/// A model-facing conversation session belonging to exactly one principal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Session {
    /// Random 128-bit session identifier.
    pub id: SessionId,
    /// Owning principal.
    pub principal: Principal,
    /// Trusted creation time.
    pub created_at: Timestamp,
    /// Current lifecycle state.
    pub state: SessionState,
    /// Policy version in force when the session was created.
    pub policy_version: PolicyVersion,
}

impl Session {
    /// Construct a new active session.
    #[must_use]
    pub fn new(
        id: SessionId,
        principal: Principal,
        created_at: Timestamp,
        policy_version: PolicyVersion,
    ) -> Self {
        Self {
            id,
            principal,
            created_at,
            state: SessionState::Active,
            policy_version,
        }
    }

    /// True if the session is active.
    #[must_use]
    pub fn is_active(&self) -> bool {
        self.state.is_active()
    }
}

/// The authenticated user's declared purpose for a session.
///
/// This is created by trusted gateway code from the authenticated request, not
/// from model output. It exists for display/approval context and is labelled
/// conservatively.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UserIntent {
    /// Random identifier.
    pub id: IntentId,
    /// Session this intent belongs to.
    pub session: SessionId,
    /// Bounded declared purpose.
    pub purpose: BoundedText<2048>,
    /// Trusted declaration time.
    pub declared_at: Timestamp,
    /// Provenance label assigned by trusted code.
    pub labels: DataLabel,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids() -> (TenantId, PrincipalId, SessionId) {
        (
            TenantId::new("acme").expect("tenant"),
            PrincipalId::new("alice").expect("principal"),
            SessionId::new("00112233445566778899aabbccddeeff").expect("session"),
        )
    }

    #[test]
    fn session_state_activity() {
        assert!(SessionState::Active.is_active());
        assert!(!SessionState::Closed.is_active());
        assert!(!SessionState::Stopped.is_active());
    }

    #[test]
    fn session_round_trips_json() {
        let (tenant, principal, session_id) = ids();
        let session = Session::new(
            session_id,
            Principal::new(principal, tenant),
            Timestamp::from_unix_seconds(1_000).expect("time"),
            PolicyVersion::new(3).expect("version"),
        );
        let json = serde_json::to_string(&session).expect("serialize");
        let back: Session = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(back, session);
        assert!(back.is_active());
    }

    #[test]
    fn session_rejects_unknown_fields_and_bad_state() {
        let json = r#"{
            "id": "00112233445566778899aabbccddeeff",
            "principal": {"id": "alice", "tenant": "acme"},
            "created_at": "2026-12-11T00:00:00Z",
            "state": "active",
            "policy_version": 1,
            "extra": true
        }"#;
        assert!(serde_json::from_str::<Session>(json).is_err());

        let bad_state = json
            .replace("\"extra\": true", "\"state\": \"active\"")
            .replace("\"state\": \"active\",\n", "");
        let _ = bad_state; // structural check below is simpler
        let json2 = r#"{
            "id": "00112233445566778899aabbccddeeff",
            "principal": {"id": "alice", "tenant": "acme"},
            "created_at": "2026-12-11T00:00:00Z",
            "state": "paused",
            "policy_version": 1
        }"#;
        assert!(serde_json::from_str::<Session>(json2).is_err());
    }
}
