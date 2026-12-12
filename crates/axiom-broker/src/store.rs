//! Durable broker storage: SQLite with WAL and fully synchronous transactions.
//!
//! # Linearization point
//!
//! The linearization point for a protected effect is the commit of
//! [`Store::commit_effect`]: in one transaction it atomically increments the
//! capability use counter (subject to `uses < max_uses` and non-revocation),
//! consumes the approval (if any), inserts the *placeholder* receipt in status
//! `Uncertain`, and appends the `EffectCommitted` audit event. A crash after
//! this point leaves the receipt `Uncertain`; [`Store::recover`] records the
//! recovery scan and never retries.
//!
//! # Durability
//!
//! `journal_mode=WAL`, `synchronous=FULL`, `foreign_keys=ON`, busy timeout.
//! Concurrent in-process access is serialized by a `Mutex<Connection>`; the
//! broker additionally serializes multi-step decisions above this layer.
//!
//! # Audit chain
//!
//! Every audit append computes `hash = SHA256("axiom-audit-v1" || prev_hash ||
//! canonical event)` with `seq` and `prev_hash` taken from the latest event for
//! the same tenant. Audit appends are transactional with the state change they
//! describe where possible.

use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

use axiom_core::approval::{Approval, ApprovalBinding};
use axiom_core::audit::{AuditEvent, AuditKind, verify_chain};
use axiom_core::capability::Capability;
use axiom_core::decision::ApprovalReason;
use axiom_core::digest::Digest;
use axiom_core::ids::{ApprovalId, CapabilityId, OperationId, SessionId, TenantId};
use axiom_core::receipt::{ExecutionReceipt, ReceiptDraft, ReceiptStatus};
use axiom_core::session::{Session, SessionState};
use axiom_core::text::BoundedText;
use axiom_core::time::Timestamp;
use rusqlite::{Connection, OptionalExtension, Transaction, params};

use crate::error::BrokerError;

/// Current on-disk schema version.
pub const SCHEMA_VERSION: i64 = 1;

// ---------------------------------------------------------------------------
// Stored record types
// ---------------------------------------------------------------------------

/// A capability together with its mutable broker-owned usage/revocation state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredCapability {
    /// Immutable capability record (never leaves the broker).
    pub capability: Capability,
    /// Committed use count.
    pub uses: u32,
    /// Explicit revocation flag.
    pub revoked: bool,
}

/// Lifecycle state of a pending approval request.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PendingStatus {
    /// Awaiting a human decision.
    Pending,
    /// Signed and stored as an approval.
    Approved,
    /// Rejected by the operator.
    Rejected,
    /// Expired before a decision.
    Expired,
}

impl PendingStatus {
    fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Approved => "approved",
            Self::Rejected => "rejected",
            Self::Expired => "expired",
        }
    }
}

/// A recorded approval request awaiting (or having received) a human decision.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PendingApproval {
    /// Random request id shown to the operator.
    pub request_id: ApprovalId,
    /// Exact binding the approval would authorize (nonce fixed at request time).
    pub binding: ApprovalBinding,
    /// Why approval was required.
    pub reason: ApprovalReason,
    /// Trusted request time.
    pub created_at: Timestamp,
    /// Current lifecycle state.
    pub status: PendingStatus,
}

/// Durable runtime flags.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RuntimeFlags {
    /// Emergency stop acknowledged (durable barrier).
    pub shutdown_ack: bool,
    /// Monotonic revocation epoch (bumped by emergency stop).
    pub revocation_epoch: u64,
    /// Policy version currently bound in durable state.
    pub policy_version: u64,
}

impl RuntimeFlags {
    /// Default state before any stop/epoch bump.
    #[must_use]
    pub fn initial() -> Self {
        Self {
            shutdown_ack: false,
            revocation_epoch: 0,
            policy_version: 0,
        }
    }
}

/// Result of a crash-recovery scan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecoveryReport {
    /// Operations whose outcome is unknown (committed but never finalized).
    /// They are preserved as `Uncertain` and never automatically retried.
    pub uncertain_operations: Vec<OperationId>,
}

/// Aggregate durable counts for status endpoints.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StoreCounts {
    /// Total sessions ever created.
    pub sessions: u64,
    /// Sessions in state `Active`.
    pub active_sessions: u64,
    /// Pending approval requests.
    pub pending_approvals: u64,
    /// Receipts still in `Uncertain` status.
    pub uncertain_receipts: u64,
    /// Total audit events across all tenants.
    pub audit_events: u64,
}

// ---------------------------------------------------------------------------
// Store
// ---------------------------------------------------------------------------

/// Durable broker store.
pub struct Store {
    conn: Mutex<Connection>,
    path: PathBuf,
}

impl fmt::Debug for Store {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Store")
            .field("path", &self.path)
            .finish_non_exhaustive()
    }
}

impl Store {
    /// Open (creating if necessary) a file-backed store.
    ///
    /// # Errors
    ///
    /// Returns [`BrokerError`] if the directory or database cannot be created,
    /// configured or migrated.
    pub fn open(path: impl AsRef<Path>) -> Result<Self, BrokerError> {
        let path = path.as_ref().to_path_buf();
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent).map_err(|error| {
                BrokerError::CorruptData(format!("cannot create storage directory: {error}"))
            })?;
        }
        let conn = Connection::open(&path)?;
        Self::configure(&conn, true)?;
        Self::migrate(&conn)?;
        Ok(Self {
            conn: Mutex::new(conn),
            path,
        })
    }

    /// Open an in-memory store (tests only; WAL is not available).
    ///
    /// # Errors
    ///
    /// Returns [`BrokerError`] on migration failure.
    pub fn open_in_memory() -> Result<Self, BrokerError> {
        let conn = Connection::open_in_memory()?;
        Self::configure(&conn, false)?;
        Self::migrate(&conn)?;
        Ok(Self {
            conn: Mutex::new(conn),
            path: PathBuf::from(":memory:"),
        })
    }

    /// Storage path (or `:memory:`).
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    fn configure(conn: &Connection, wal: bool) -> Result<(), BrokerError> {
        // WAL + FULL synchronous is the durable configuration for file stores.
        // In-memory databases fall back to MEMORY journaling (WAL unsupported).
        let journal = if wal {
            "PRAGMA journal_mode=WAL;"
        } else {
            "PRAGMA journal_mode=MEMORY;"
        };
        conn.execute_batch(&format!(
            "{journal} PRAGMA synchronous=FULL; PRAGMA foreign_keys=ON; PRAGMA busy_timeout=5000;"
        ))?;
        Ok(())
    }

    fn migrate(conn: &Connection) -> Result<(), BrokerError> {
        conn.execute_batch(
            "
            CREATE TABLE IF NOT EXISTS meta (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS sessions (
                id TEXT PRIMARY KEY,
                tenant TEXT NOT NULL,
                principal TEXT NOT NULL,
                state TEXT NOT NULL,
                policy_version INTEGER NOT NULL,
                data_json TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS capabilities (
                id TEXT PRIMARY KEY,
                session TEXT NOT NULL,
                tenant TEXT NOT NULL,
                principal TEXT NOT NULL,
                operation TEXT NOT NULL,
                resource TEXT NOT NULL,
                destination TEXT NOT NULL,
                policy_version INTEGER NOT NULL,
                expires_at INTEGER NOT NULL,
                max_uses INTEGER NOT NULL,
                uses INTEGER NOT NULL,
                revoked INTEGER NOT NULL,
                data_json TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_capabilities_session ON capabilities(session);
            CREATE TABLE IF NOT EXISTS approvals (
                id TEXT PRIMARY KEY,
                session TEXT NOT NULL,
                action_digest TEXT NOT NULL,
                policy_version INTEGER NOT NULL,
                expires_at INTEGER NOT NULL,
                uses INTEGER NOT NULL,
                data_json TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_approvals_lookup
                ON approvals(session, action_digest, uses);
            CREATE TABLE IF NOT EXISTS pending_approvals (
                id TEXT PRIMARY KEY,
                session TEXT NOT NULL,
                action_digest TEXT NOT NULL,
                policy_version INTEGER NOT NULL,
                policy_digest TEXT NOT NULL,
                nonce TEXT NOT NULL,
                expires_at INTEGER NOT NULL,
                status TEXT NOT NULL,
                created_at INTEGER NOT NULL,
                data_json TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_pending_status ON pending_approvals(status);
            CREATE TABLE IF NOT EXISTS receipts (
                operation_id TEXT PRIMARY KEY,
                tenant TEXT NOT NULL,
                session TEXT NOT NULL,
                status TEXT NOT NULL,
                committed_at INTEGER NOT NULL,
                completed_at INTEGER,
                data_json TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_receipts_status ON receipts(status);
            CREATE TABLE IF NOT EXISTS audit_events (
                tenant TEXT NOT NULL,
                seq INTEGER NOT NULL,
                at INTEGER NOT NULL,
                kind TEXT NOT NULL,
                prev_hash TEXT NOT NULL,
                hash TEXT NOT NULL,
                data_json TEXT NOT NULL,
                PRIMARY KEY (tenant, seq)
            );
            CREATE TABLE IF NOT EXISTS runtime_state (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );
            ",
        )?;
        conn.execute(
            "INSERT INTO meta (key, value) VALUES ('schema_version', ?1)
             ON CONFLICT(key) DO NOTHING",
            params![SCHEMA_VERSION.to_string()],
        )?;
        let stored: String = conn.query_row(
            "SELECT value FROM meta WHERE key = 'schema_version'",
            [],
            |row| row.get(0),
        )?;
        if stored != SCHEMA_VERSION.to_string() {
            return Err(BrokerError::CorruptData(format!(
                "unsupported schema version {stored}; expected {SCHEMA_VERSION}"
            )));
        }
        conn.execute(
            "INSERT INTO meta (key, value) VALUES ('last_recovery_at', '0')
             ON CONFLICT(key) DO NOTHING",
            [],
        )?;
        Ok(())
    }

    fn lock(&self) -> Result<MutexGuard<'_, Connection>, BrokerError> {
        self.conn.lock().map_err(|_| BrokerError::Poisoned)
    }

    // -----------------------------------------------------------------
    // Sessions
    // -----------------------------------------------------------------

    /// Persist a new session and its materialized capabilities, with audit.
    ///
    /// # Errors
    ///
    /// Returns [`BrokerError`] on storage/serialization failure.
    pub fn create_session(
        &self,
        session: &Session,
        capabilities: &[Capability],
        at: Timestamp,
    ) -> Result<(), BrokerError> {
        let mut guard = self.lock()?;
        let tx = guard.transaction()?;
        let policy_version =
            i64::try_from(session.policy_version.get()).map_err(|_| BrokerError::Conversion)?;
        tx.execute(
            "INSERT INTO sessions (id, tenant, principal, state, policy_version, data_json)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                session.id.as_str(),
                session.principal.tenant.as_str(),
                session.principal.id.as_str(),
                session_state_str(session.state),
                policy_version,
                serde_json::to_string(session)?,
            ],
        )?;
        let created = AuditEvent::new(
            0,
            at,
            session.principal.tenant.clone(),
            AuditKind::SessionCreated,
            detail("session created"),
        )
        .with_session(session.id.clone());
        Self::append_audit_tx(&tx, created)?;
        for capability in capabilities {
            tx.execute(
                "INSERT INTO capabilities (
                    id, session, tenant, principal, operation, resource, destination,
                    policy_version, expires_at, max_uses, uses, revoked, data_json
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, 0, 0, ?11)",
                params![
                    capability.id.as_str(),
                    capability.session.as_str(),
                    capability.tenant.as_str(),
                    capability.principal.as_str(),
                    capability.operation.as_str(),
                    capability.resource.as_str(),
                    capability.destination.as_str(),
                    i64::try_from(capability.policy_version.get())
                        .map_err(|_| BrokerError::Conversion)?,
                    capability.expires_at.unix_seconds(),
                    i64::from(capability.max_uses),
                    serde_json::to_string(capability)?,
                ],
            )?;
            let issued = AuditEvent::new(
                0,
                at,
                session.principal.tenant.clone(),
                AuditKind::CapabilityIssued,
                detail("capability issued"),
            )
            .with_session(session.id.clone())
            .with_capability(capability.id.clone());
            Self::append_audit_tx(&tx, issued)?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Load a session by id.
    ///
    /// # Errors
    ///
    /// Returns [`BrokerError`] on storage/corruption failure.
    pub fn session(&self, session: &SessionId) -> Result<Option<Session>, BrokerError> {
        let guard = self.lock()?;
        let json: Option<String> = guard
            .query_row(
                "SELECT data_json FROM sessions WHERE id = ?1",
                params![session.as_str()],
                |row| row.get(0),
            )
            .optional()?;
        match json {
            Some(text) => Ok(Some(serde_json::from_str(&text)?)),
            None => Ok(None),
        }
    }

    /// Change a session's lifecycle state and audit the transition.
    ///
    /// # Errors
    ///
    /// Returns [`BrokerError::SessionNotFound`] if the session does not exist.
    pub fn set_session_state(
        &self,
        session: &SessionId,
        state: SessionState,
        at: Timestamp,
        kind: AuditKind,
        note: &str,
    ) -> Result<(), BrokerError> {
        let mut guard = self.lock()?;
        let tx = guard.transaction()?;
        let json: Option<String> = tx
            .query_row(
                "SELECT data_json FROM sessions WHERE id = ?1",
                params![session.as_str()],
                |row| row.get(0),
            )
            .optional()?;
        let Some(text) = json else {
            return Err(BrokerError::SessionNotFound(session.to_string()));
        };
        let mut record: Session = serde_json::from_str(&text)?;
        record.state = state;
        let tenant = record.principal.tenant.clone();
        tx.execute(
            "UPDATE sessions SET state = ?1, data_json = ?2 WHERE id = ?3",
            params![
                session_state_str(state),
                serde_json::to_string(&record)?,
                session.as_str()
            ],
        )?;
        let event =
            AuditEvent::new(0, at, tenant, kind, detail(note)).with_session(session.clone());
        Self::append_audit_tx(&tx, event)?;
        tx.commit()?;
        Ok(())
    }

    /// Number of sessions in `Active` state.
    ///
    /// # Errors
    ///
    /// Returns [`BrokerError`] on storage failure.
    pub fn active_session_count(&self) -> Result<u64, BrokerError> {
        let guard = self.lock()?;
        let count: i64 = guard.query_row(
            "SELECT COUNT(*) FROM sessions WHERE state = 'active'",
            [],
            |row| row.get(0),
        )?;
        u64::try_from(count).map_err(|_| BrokerError::Conversion)
    }

    // -----------------------------------------------------------------
    // Capabilities
    // -----------------------------------------------------------------

    /// Load all capabilities issued to a session with usage/revocation state.
    ///
    /// # Errors
    ///
    /// Returns [`BrokerError`] on storage/corruption failure.
    pub fn capabilities_for_session(
        &self,
        session: &SessionId,
    ) -> Result<Vec<StoredCapability>, BrokerError> {
        let guard = self.lock()?;
        let mut statement = guard.prepare(
            "SELECT uses, revoked, data_json FROM capabilities WHERE session = ?1 ORDER BY rowid",
        )?;
        let rows = statement.query_map(params![session.as_str()], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, i64>(1)?,
                row.get::<_, String>(2)?,
            ))
        })?;
        let mut out = Vec::new();
        for row in rows {
            let (uses, revoked, json) = row?;
            let capability: Capability = serde_json::from_str(&json)?;
            out.push(StoredCapability {
                capability,
                uses: u32::try_from(uses).map_err(|_| BrokerError::Conversion)?,
                revoked: revoked != 0,
            });
        }
        Ok(out)
    }

    /// Revoke a capability. Returns `true` if this call changed the state.
    ///
    /// # Errors
    ///
    /// Returns [`BrokerError::CapabilityNotFound`] if it does not exist.
    pub fn revoke_capability(
        &self,
        capability: &CapabilityId,
        at: Timestamp,
    ) -> Result<bool, BrokerError> {
        let mut guard = self.lock()?;
        let tx = guard.transaction()?;
        let json: Option<String> = tx
            .query_row(
                "SELECT data_json FROM capabilities WHERE id = ?1",
                params![capability.as_str()],
                |row| row.get(0),
            )
            .optional()?;
        let Some(text) = json else {
            return Err(BrokerError::CapabilityNotFound);
        };
        let record: Capability = serde_json::from_str(&text)?;
        let changed = tx.execute(
            "UPDATE capabilities SET revoked = 1 WHERE id = ?1 AND revoked = 0",
            params![capability.as_str()],
        )?;
        if changed > 0 {
            let event = AuditEvent::new(
                0,
                at,
                record.tenant.clone(),
                AuditKind::CapabilityRevoked,
                detail("capability revoked"),
            )
            .with_session(record.session.clone())
            .with_capability(record.id.clone());
            Self::append_audit_tx(&tx, event)?;
        }
        tx.commit()?;
        Ok(changed > 0)
    }

    // -----------------------------------------------------------------
    // Effects and receipts
    // -----------------------------------------------------------------

    /// Linearization point: atomically consume authority and commit the effect
    /// intent.
    ///
    /// On success returns the placeholder receipt (status `Uncertain`) that the
    /// adapter result will finalize. If authority is no longer consumable, returns
    /// [`BrokerError::CommitConflict`] with **no** state change.
    ///
    /// # Errors
    ///
    /// Returns [`BrokerError::CommitConflict`], [`BrokerError::Storage`] or
    /// serialization errors.
    pub fn commit_effect(
        &self,
        draft: &ReceiptDraft,
        at: Timestamp,
    ) -> Result<ExecutionReceipt, BrokerError> {
        let mut guard = self.lock()?;
        let tx = guard.transaction()?;
        // Linearization fence, rechecked inside the committing transaction:
        // an effect authorized before a stop/revoke/policy-reload must not
        // linearize after that fence has been acknowledged. Policy reload
        // closes sessions, so the session-state check covers reload too.
        let shutdown: Option<String> = tx
            .query_row(
                "SELECT value FROM runtime_state WHERE key = 'shutdown_ack'",
                [],
                |row| row.get(0),
            )
            .optional()?;
        if shutdown.as_deref() == Some("1") {
            return Err(BrokerError::CommitConflict);
        }
        let session_state: Option<String> = tx
            .query_row(
                "SELECT state FROM sessions WHERE id = ?1",
                params![draft.session.as_str()],
                |row| row.get(0),
            )
            .optional()?;
        if session_state.as_deref() != Some("active") {
            return Err(BrokerError::CommitConflict);
        }
        let consumed = tx.execute(
            "UPDATE capabilities
             SET uses = uses + 1
             WHERE id = ?1 AND uses < max_uses AND revoked = 0 AND expires_at > ?2",
            params![draft.capability_id.as_str(), at.unix_seconds()],
        )?;
        if consumed != 1 {
            return Err(BrokerError::CommitConflict);
        }
        if let Some(approval) = &draft.approval_id {
            let used = tx.execute(
                "UPDATE approvals SET uses = uses + 1
                 WHERE id = ?1 AND uses = 0 AND expires_at > ?2",
                params![approval.as_str(), at.unix_seconds()],
            )?;
            if used != 1 {
                return Err(BrokerError::CommitConflict);
            }
        }
        let receipt = draft.committed(at);
        tx.execute(
            "INSERT INTO receipts
             (operation_id, tenant, session, status, committed_at, completed_at, data_json)
             VALUES (?1, ?2, ?3, ?4, ?5, NULL, ?6)",
            params![
                receipt.operation_id.as_str(),
                receipt.tenant.as_str(),
                receipt.session.as_str(),
                receipt.status.as_str(),
                receipt.committed_at.unix_seconds(),
                serde_json::to_string(&receipt)?,
            ],
        )?;
        let event = AuditEvent::new(
            0,
            at,
            draft.tenant.clone(),
            AuditKind::EffectCommitted,
            detail("effect committed at linearization point"),
        )
        .with_session(draft.session.clone())
        .with_operation(draft.operation_id.clone())
        .with_capability(draft.capability_id.clone())
        .with_action_digest(draft.action_digest);
        Self::append_audit_tx(&tx, event)?;
        tx.commit()?;
        Ok(receipt)
    }

    /// Finalize a committed receipt with the adapter-reported outcome.
    ///
    /// Only an `Uncertain` (unfinalized) receipt can be finalized; this refuses
    /// to overwrite history.
    ///
    /// # Errors
    ///
    /// Returns [`BrokerError::AlreadyFinalized`] if the receipt was finalized.
    pub fn finalize_effect(&self, receipt: &ExecutionReceipt) -> Result<(), BrokerError> {
        let mut guard = self.lock()?;
        let tx = guard.transaction()?;
        let kind = match receipt.status {
            ReceiptStatus::Succeeded => AuditKind::EffectSucceeded,
            ReceiptStatus::Failed => AuditKind::EffectFailed,
            ReceiptStatus::Uncertain => AuditKind::EffectUncertain,
            ReceiptStatus::Rejected => AuditKind::EffectFailed,
        };
        let note = match receipt.status {
            ReceiptStatus::Succeeded => "effect succeeded",
            ReceiptStatus::Failed => "effect failed",
            ReceiptStatus::Uncertain => "effect outcome uncertain",
            ReceiptStatus::Rejected => "effect rejected",
        };
        let completed_at = receipt.completed_at.map(|stamp| stamp.unix_seconds());
        let updated = tx.execute(
            "UPDATE receipts
             SET status = ?1, completed_at = ?2, data_json = ?3
             WHERE operation_id = ?4 AND status = 'uncertain'",
            params![
                receipt.status.as_str(),
                completed_at,
                serde_json::to_string(receipt)?,
                receipt.operation_id.as_str(),
            ],
        )?;
        if updated != 1 {
            return Err(BrokerError::AlreadyFinalized);
        }
        let at = receipt.completed_at.unwrap_or(receipt.committed_at);
        let event = AuditEvent::new(0, at, receipt.tenant.clone(), kind, detail(note))
            .with_session(receipt.session.clone())
            .with_operation(receipt.operation_id.clone())
            .with_capability(receipt.capability_id.clone())
            .with_action_digest(receipt.action_digest);
        Self::append_audit_tx(&tx, event)?;
        tx.commit()?;
        Ok(())
    }

    /// Load a receipt.
    ///
    /// # Errors
    ///
    /// Returns [`BrokerError`] on storage/corruption failure.
    pub fn receipt(
        &self,
        operation: &OperationId,
    ) -> Result<Option<ExecutionReceipt>, BrokerError> {
        let guard = self.lock()?;
        let json: Option<String> = guard
            .query_row(
                "SELECT data_json FROM receipts WHERE operation_id = ?1",
                params![operation.as_str()],
                |row| row.get(0),
            )
            .optional()?;
        match json {
            Some(text) => Ok(Some(serde_json::from_str(&text)?)),
            None => Ok(None),
        }
    }

    /// Operations whose committed outcome was never recorded.
    ///
    /// # Errors
    ///
    /// Returns [`BrokerError`] on storage/corruption failure.
    pub fn uncertain_receipts(&self) -> Result<Vec<OperationId>, BrokerError> {
        let guard = self.lock()?;
        let mut statement = guard.prepare(
            "SELECT operation_id FROM receipts
             WHERE status = 'uncertain' AND completed_at IS NULL ORDER BY rowid",
        )?;
        let rows = statement.query_map([], |row| row.get::<_, String>(0))?;
        let mut out = Vec::new();
        for row in rows {
            out.push(OperationId::new(row?)?);
        }
        Ok(out)
    }

    // -----------------------------------------------------------------
    // Approvals
    // -----------------------------------------------------------------

    /// Persist a new pending approval request and audit the request.
    ///
    /// # Errors
    ///
    /// Returns [`BrokerError`] on storage failure.
    pub fn insert_pending(
        &self,
        pending: &PendingApproval,
        at: Timestamp,
    ) -> Result<(), BrokerError> {
        let mut guard = self.lock()?;
        let tx = guard.transaction()?;
        tx.execute(
            "INSERT INTO pending_approvals
             (id, session, action_digest, policy_version, policy_digest, nonce,
              expires_at, status, created_at, data_json)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                pending.request_id.as_str(),
                pending.binding.session.as_str(),
                pending.binding.action_digest.to_hex(),
                i64::try_from(pending.binding.policy_version.get())
                    .map_err(|_| BrokerError::Conversion)?,
                pending.binding.policy_digest.to_hex(),
                pending.binding.nonce.to_hex(),
                pending.binding.expires_at.unix_seconds(),
                pending.status.as_str(),
                pending.created_at.unix_seconds(),
                serde_json::to_string(pending)?,
            ],
        )?;
        let tenant = Self::tenant_for_session_tx(&tx, &pending.binding.session)?;
        let event = AuditEvent::new(
            0,
            at,
            tenant,
            AuditKind::ApprovalRequested,
            detail(&format!("approval requested: {:?}", pending.reason)),
        )
        .with_session(pending.binding.session.clone())
        .with_action_digest(pending.binding.action_digest);
        Self::append_audit_tx(&tx, event)?;
        tx.commit()?;
        Ok(())
    }

    /// Load a pending approval request.
    ///
    /// # Errors
    ///
    /// Returns [`BrokerError`] on storage/corruption failure.
    pub fn pending(&self, id: &ApprovalId) -> Result<Option<PendingApproval>, BrokerError> {
        let guard = self.lock()?;
        let json: Option<String> = guard
            .query_row(
                "SELECT data_json FROM pending_approvals WHERE id = ?1",
                params![id.as_str()],
                |row| row.get(0),
            )
            .optional()?;
        match json {
            Some(text) => Ok(Some(serde_json::from_str(&text)?)),
            None => Ok(None),
        }
    }

    /// Count pending approval requests (bounded-abuse control).
    ///
    /// # Errors
    ///
    /// Returns [`BrokerError`] on storage failure.
    pub fn pending_count(&self) -> Result<u64, BrokerError> {
        let guard = self.lock()?;
        let count: i64 = guard.query_row(
            "SELECT COUNT(*) FROM pending_approvals WHERE status = 'pending'",
            [],
            |row| row.get(0),
        )?;
        u64::try_from(count).map_err(|_| BrokerError::Conversion)
    }

    /// Sign-off transition: store the approval and mark the request approved.
    ///
    /// # Errors
    ///
    /// Returns [`BrokerError::ApprovalRequestNotFound`],
    /// [`BrokerError::ApprovalRequestNotPending`],
    /// [`BrokerError::ApprovalRequestExpired`] or [`BrokerError::ApprovalMismatch`].
    pub fn approve_pending(
        &self,
        id: &ApprovalId,
        approval: &Approval,
        at: Timestamp,
    ) -> Result<(), BrokerError> {
        let mut guard = self.lock()?;
        let tx = guard.transaction()?;
        let json: Option<String> = tx
            .query_row(
                "SELECT data_json FROM pending_approvals WHERE id = ?1",
                params![id.as_str()],
                |row| row.get(0),
            )
            .optional()?;
        let Some(text) = json else {
            return Err(BrokerError::ApprovalRequestNotFound);
        };
        let mut pending: PendingApproval = serde_json::from_str(&text)?;
        if pending.status != PendingStatus::Pending {
            return Err(BrokerError::ApprovalRequestNotPending);
        }
        if pending.binding.expires_at <= at {
            return Err(BrokerError::ApprovalRequestExpired);
        }
        if approval.id != pending.request_id || approval.binding != pending.binding {
            return Err(BrokerError::ApprovalMismatch);
        }
        pending.status = PendingStatus::Approved;
        tx.execute(
            "UPDATE pending_approvals SET status = 'approved', data_json = ?1 WHERE id = ?2",
            params![serde_json::to_string(&pending)?, id.as_str()],
        )?;
        tx.execute(
            "INSERT INTO approvals
             (id, session, action_digest, policy_version, expires_at, uses, data_json)
             VALUES (?1, ?2, ?3, ?4, ?5, 0, ?6)",
            params![
                approval.id.as_str(),
                approval.binding.session.as_str(),
                approval.binding.action_digest.to_hex(),
                i64::try_from(approval.binding.policy_version.get())
                    .map_err(|_| BrokerError::Conversion)?,
                approval.binding.expires_at.unix_seconds(),
                serde_json::to_string(approval)?,
            ],
        )?;
        let tenant = Self::tenant_for_session_tx(&tx, &approval.binding.session)?;
        let event = AuditEvent::new(
            0,
            at,
            tenant,
            AuditKind::ApprovalGranted,
            detail("approval granted"),
        )
        .with_session(approval.binding.session.clone())
        .with_action_digest(approval.binding.action_digest);
        Self::append_audit_tx(&tx, event)?;
        tx.commit()?;
        Ok(())
    }

    /// Reject a pending approval request (audited).
    ///
    /// # Errors
    ///
    /// Returns [`BrokerError::ApprovalRequestNotFound`] or not-pending errors.
    pub fn reject_pending(&self, id: &ApprovalId, at: Timestamp) -> Result<(), BrokerError> {
        let mut guard = self.lock()?;
        let tx = guard.transaction()?;
        let json: Option<String> = tx
            .query_row(
                "SELECT data_json FROM pending_approvals WHERE id = ?1",
                params![id.as_str()],
                |row| row.get(0),
            )
            .optional()?;
        let Some(text) = json else {
            return Err(BrokerError::ApprovalRequestNotFound);
        };
        let mut pending: PendingApproval = serde_json::from_str(&text)?;
        if pending.status != PendingStatus::Pending {
            return Err(BrokerError::ApprovalRequestNotPending);
        }
        pending.status = PendingStatus::Rejected;
        tx.execute(
            "UPDATE pending_approvals SET status = 'rejected', data_json = ?1 WHERE id = ?2",
            params![serde_json::to_string(&pending)?, id.as_str()],
        )?;
        let tenant = Self::tenant_for_session_tx(&tx, &pending.binding.session)?;
        let event = AuditEvent::new(
            0,
            at,
            tenant,
            AuditKind::ApprovalRejected,
            detail("approval rejected"),
        )
        .with_session(pending.binding.session.clone())
        .with_action_digest(pending.binding.action_digest);
        Self::append_audit_tx(&tx, event)?;
        tx.commit()?;
        Ok(())
    }

    /// Find an unconsumed, unexpired approval exactly bound to the action.
    ///
    /// # Errors
    ///
    /// Returns [`BrokerError`] on storage/corruption failure.
    pub fn approval_for(
        &self,
        session: &SessionId,
        action_digest: &Digest,
        now: Timestamp,
    ) -> Result<Option<Approval>, BrokerError> {
        let guard = self.lock()?;
        let json: Option<String> = guard
            .query_row(
                "SELECT data_json FROM approvals
                 WHERE session = ?1 AND action_digest = ?2 AND uses = 0 AND expires_at > ?3
                 ORDER BY rowid DESC LIMIT 1",
                params![session.as_str(), action_digest.to_hex(), now.unix_seconds()],
                |row| row.get(0),
            )
            .optional()?;
        match json {
            Some(text) => Ok(Some(serde_json::from_str(&text)?)),
            None => Ok(None),
        }
    }

    // -----------------------------------------------------------------
    // Audit
    // -----------------------------------------------------------------

    /// Append an audit event with chain linking.
    ///
    /// # Errors
    ///
    /// Returns [`BrokerError`] on storage failure.
    pub fn append_audit(&self, event: AuditEvent) -> Result<AuditEvent, BrokerError> {
        let mut guard = self.lock()?;
        let tx = guard.transaction()?;
        let sealed = Self::append_audit_tx(&tx, event)?;
        tx.commit()?;
        Ok(sealed)
    }

    fn append_audit_tx(
        tx: &Transaction<'_>,
        mut event: AuditEvent,
    ) -> Result<AuditEvent, BrokerError> {
        let tenant = event.tenant.clone();
        let last: Option<(i64, String)> = tx
            .query_row(
                "SELECT seq, hash FROM audit_events
                 WHERE tenant = ?1 ORDER BY seq DESC LIMIT 1",
                params![tenant.as_str()],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        let (next_seq, prev) = match last {
            Some((seq, hash)) => {
                let seq = u64::try_from(seq).map_err(|_| BrokerError::Conversion)?;
                let next = seq.checked_add(1).ok_or(BrokerError::Conversion)?;
                (next, Digest::from_hex(&hash)?)
            }
            None => (0, Digest::ZERO),
        };
        event.seq = next_seq;
        let sealed = event.seal(prev);
        tx.execute(
            "INSERT INTO audit_events (tenant, seq, at, kind, prev_hash, hash, data_json)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                sealed.tenant.as_str(),
                i64::try_from(sealed.seq).map_err(|_| BrokerError::Conversion)?,
                sealed.at.unix_seconds(),
                sealed.kind.as_str(),
                sealed.prev_hash.to_hex(),
                sealed.hash.to_hex(),
                serde_json::to_string(&sealed)?,
            ],
        )?;
        Ok(sealed)
    }

    /// Read audit events for one tenant in sequence order.
    ///
    /// # Errors
    ///
    /// Returns [`BrokerError`] on storage/corruption failure.
    pub fn audit_events(
        &self,
        tenant: &TenantId,
        after_seq: u64,
        limit: usize,
    ) -> Result<Vec<AuditEvent>, BrokerError> {
        let guard = self.lock()?;
        let mut statement = guard.prepare(
            "SELECT data_json FROM audit_events
             WHERE tenant = ?1 AND seq >= ?2 ORDER BY seq LIMIT ?3",
        )?;
        let after = i64::try_from(after_seq).map_err(|_| BrokerError::Conversion)?;
        let limit = i64::try_from(limit.min(10_000)).map_err(|_| BrokerError::Conversion)?;
        let rows = statement.query_map(params![tenant.as_str(), after, limit], |row| {
            row.get::<_, String>(0)
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(serde_json::from_str(&row?)?);
        }
        Ok(out)
    }

    /// Latest audit sequence and hash for a tenant.
    ///
    /// # Errors
    ///
    /// Returns [`BrokerError`] on storage failure.
    pub fn audit_head(&self, tenant: &TenantId) -> Result<Option<(u64, Digest)>, BrokerError> {
        let guard = self.lock()?;
        let row: Option<(i64, String)> = guard
            .query_row(
                "SELECT seq, hash FROM audit_events WHERE tenant = ?1 ORDER BY seq DESC LIMIT 1",
                params![tenant.as_str()],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        match row {
            Some((seq, hash)) => Ok(Some((
                u64::try_from(seq).map_err(|_| BrokerError::Conversion)?,
                Digest::from_hex(&hash)?,
            ))),
            None => Ok(None),
        }
    }

    /// Verify a tenant's full audit hash chain.
    ///
    /// # Errors
    ///
    /// Returns [`BrokerError::AuditChain`] if the chain is broken or tampered.
    pub fn verify_audit_chain(&self, tenant: &TenantId) -> Result<(), BrokerError> {
        let events = self.audit_events(tenant, 0, usize::MAX)?;
        verify_chain(&events, &Digest::ZERO)?;
        Ok(())
    }

    // -----------------------------------------------------------------
    // Runtime flags, shutdown, recovery, status
    // -----------------------------------------------------------------

    /// Read durable runtime flags.
    ///
    /// # Errors
    ///
    /// Returns [`BrokerError`] on storage/corruption failure.
    pub fn flags(&self) -> Result<RuntimeFlags, BrokerError> {
        let guard = self.lock()?;
        let shutdown: Option<String> = guard
            .query_row(
                "SELECT value FROM runtime_state WHERE key = 'shutdown_ack'",
                [],
                |row| row.get(0),
            )
            .optional()?;
        let epoch: Option<String> = guard
            .query_row(
                "SELECT value FROM runtime_state WHERE key = 'revocation_epoch'",
                [],
                |row| row.get(0),
            )
            .optional()?;
        let version: Option<String> = guard
            .query_row(
                "SELECT value FROM runtime_state WHERE key = 'policy_version'",
                [],
                |row| row.get(0),
            )
            .optional()?;
        let mut flags = RuntimeFlags::initial();
        if shutdown.as_deref() == Some("1") {
            flags.shutdown_ack = true;
        }
        if let Some(value) = epoch {
            flags.revocation_epoch = value
                .parse()
                .map_err(|_| BrokerError::CorruptData("invalid revocation_epoch".to_string()))?;
        }
        if let Some(value) = version {
            flags.policy_version = value
                .parse()
                .map_err(|_| BrokerError::CorruptData("invalid policy_version".to_string()))?;
        }
        Ok(flags)
    }

    fn set_runtime_value_tx(
        tx: &Transaction<'_>,
        key: &str,
        value: &str,
    ) -> Result<(), BrokerError> {
        tx.execute(
            "INSERT INTO runtime_state (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }

    /// Bind the durable policy version.
    ///
    /// # Errors
    ///
    /// Returns [`BrokerError`] on storage failure.
    pub fn set_policy_version(&self, version: u64) -> Result<(), BrokerError> {
        let mut guard = self.lock()?;
        let tx = guard.transaction()?;
        Self::set_runtime_value_tx(&tx, "policy_version", &version.to_string())?;
        tx.commit()?;
        Ok(())
    }

    /// Emergency-stop barrier: durably disable all new effects and bump the
    /// revocation epoch, then acknowledge.
    ///
    /// # Errors
    ///
    /// Returns [`BrokerError`] on storage failure.
    pub fn emergency_stop(&self, at: Timestamp) -> Result<RuntimeFlags, BrokerError> {
        let mut guard = self.lock()?;
        let tx = guard.transaction()?;
        let current = {
            let epoch: Option<String> = tx
                .query_row(
                    "SELECT value FROM runtime_state WHERE key = 'revocation_epoch'",
                    [],
                    |row| row.get(0),
                )
                .optional()?;
            epoch
                .and_then(|value| value.parse::<u64>().ok())
                .unwrap_or(0)
        };
        let next_epoch = current.checked_add(1).ok_or(BrokerError::Conversion)?;
        Self::set_runtime_value_tx(&tx, "shutdown_ack", "1")?;
        Self::set_runtime_value_tx(&tx, "revocation_epoch", &next_epoch.to_string())?;
        let tenant = Self::first_tenant_tx(&tx)?;
        if let Some(tenant) = tenant {
            let event = AuditEvent::new(
                0,
                at,
                tenant,
                AuditKind::ShutdownAck,
                detail("emergency stop acknowledged; new effects disabled"),
            );
            Self::append_audit_tx(&tx, event)?;
        }
        tx.commit()?;
        drop(guard);
        self.flags()
    }

    fn first_tenant_tx(tx: &Transaction<'_>) -> Result<Option<TenantId>, BrokerError> {
        let value: Option<String> = tx
            .query_row(
                "SELECT tenant FROM sessions ORDER BY rowid LIMIT 1",
                [],
                |row| row.get(0),
            )
            .optional()?;
        match value {
            Some(text) => Ok(Some(TenantId::new(text)?)),
            None => Ok(None),
        }
    }

    fn tenant_for_session_tx(
        tx: &Transaction<'_>,
        session: &SessionId,
    ) -> Result<TenantId, BrokerError> {
        let value: Option<String> = tx
            .query_row(
                "SELECT tenant FROM sessions WHERE id = ?1",
                params![session.as_str()],
                |row| row.get(0),
            )
            .optional()?;
        match value {
            Some(text) => Ok(TenantId::new(text)?),
            None => Err(BrokerError::SessionNotFound(session.to_string())),
        }
    }

    /// Crash-recovery scan: identify committed-but-unfinalized effects and
    /// record the scan. Never retries anything.
    ///
    /// # Errors
    ///
    /// Returns [`BrokerError`] on storage failure.
    pub fn recover(&self, at: Timestamp) -> Result<RecoveryReport, BrokerError> {
        let mut guard = self.lock()?;
        let tx = guard.transaction()?;
        let mut uncertain = Vec::new();
        {
            let mut statement = tx.prepare(
                "SELECT operation_id FROM receipts
                 WHERE status = 'uncertain' AND completed_at IS NULL ORDER BY rowid",
            )?;
            let rows = statement.query_map([], |row| row.get::<_, String>(0))?;
            for row in rows {
                uncertain.push(OperationId::new(row?)?);
            }
        }
        let tenant = Self::first_tenant_tx(&tx)?;
        if let Some(tenant) = tenant {
            let note = format!(
                "recovery scan complete: {} uncertain operation(s) preserved, none retried",
                uncertain.len()
            );
            let event = AuditEvent::new(0, at, tenant, AuditKind::RecoveryCompleted, detail(&note));
            Self::append_audit_tx(&tx, event)?;
        }
        Self::set_runtime_value_tx(&tx, "last_recovery_at", &at.unix_seconds().to_string())?;
        tx.commit()?;
        Ok(RecoveryReport {
            uncertain_operations: uncertain,
        })
    }

    /// Load all sessions (used by policy reload to close active sessions).
    ///
    /// # Errors
    ///
    /// Returns [`BrokerError`] on storage/corruption failure.
    pub fn sessions(&self) -> Result<Vec<Session>, BrokerError> {
        let guard = self.lock()?;
        let mut statement = guard.prepare("SELECT data_json FROM sessions ORDER BY rowid")?;
        let rows = statement.query_map([], |row| row.get::<_, String>(0))?;
        let mut out = Vec::new();
        for row in rows {
            out.push(serde_json::from_str(&row?)?);
        }
        Ok(out)
    }

    /// Distinct tenants that own at least one session.
    ///
    /// # Errors
    ///
    /// Returns [`BrokerError`] on storage/corruption failure.
    pub fn tenants(&self) -> Result<Vec<TenantId>, BrokerError> {
        let guard = self.lock()?;
        let mut statement =
            guard.prepare("SELECT DISTINCT tenant FROM sessions ORDER BY tenant")?;
        let rows = statement.query_map([], |row| row.get::<_, String>(0))?;
        let mut out = Vec::new();
        for row in rows {
            out.push(TenantId::new(row?)?);
        }
        Ok(out)
    }

    /// Aggregate counts for status reporting.
    ///
    /// # Errors
    ///
    /// Returns [`BrokerError`] on storage failure.
    pub fn status_counts(&self) -> Result<StoreCounts, BrokerError> {
        let guard = self.lock()?;
        let sessions: i64 =
            guard.query_row("SELECT COUNT(*) FROM sessions", [], |row| row.get(0))?;
        let active: i64 = guard.query_row(
            "SELECT COUNT(*) FROM sessions WHERE state = 'active'",
            [],
            |row| row.get(0),
        )?;
        let pending: i64 = guard.query_row(
            "SELECT COUNT(*) FROM pending_approvals WHERE status = 'pending'",
            [],
            |row| row.get(0),
        )?;
        let uncertain: i64 = guard.query_row(
            "SELECT COUNT(*) FROM receipts WHERE status = 'uncertain' AND completed_at IS NULL",
            [],
            |row| row.get(0),
        )?;
        let audit: i64 =
            guard.query_row("SELECT COUNT(*) FROM audit_events", [], |row| row.get(0))?;
        Ok(StoreCounts {
            sessions: u64::try_from(sessions).map_err(|_| BrokerError::Conversion)?,
            active_sessions: u64::try_from(active).map_err(|_| BrokerError::Conversion)?,
            pending_approvals: u64::try_from(pending).map_err(|_| BrokerError::Conversion)?,
            uncertain_receipts: u64::try_from(uncertain).map_err(|_| BrokerError::Conversion)?,
            audit_events: u64::try_from(audit).map_err(|_| BrokerError::Conversion)?,
        })
    }

    /// Tenant id of the first session created, used by admin operations that
    /// need a chain if no explicit tenant is given.
    ///
    /// # Errors
    ///
    /// Returns [`BrokerError`] on storage failure.
    pub fn first_tenant(&self) -> Result<Option<TenantId>, BrokerError> {
        let guard = self.lock()?;
        let value: Option<String> = guard
            .query_row(
                "SELECT tenant FROM sessions ORDER BY rowid LIMIT 1",
                [],
                |row| row.get(0),
            )
            .optional()?;
        match value {
            Some(text) => Ok(Some(TenantId::new(text)?)),
            None => Ok(None),
        }
    }
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/// Bounded, sanitized audit detail (trusted strings only, never payloads).
fn detail(value: &str) -> BoundedText<512> {
    let truncated: String = value.chars().take(500).collect();
    BoundedText::new(truncated).unwrap_or_else(|_| BoundedText::empty())
}

fn session_state_str(state: SessionState) -> &'static str {
    match state {
        SessionState::Active => "active",
        SessionState::Closed => "closed",
        SessionState::Stopped => "stopped",
    }
}

/// Current UTC timestamp helper for trusted callers that do not carry a clock.
#[must_use]
pub fn trusted_now() -> Timestamp {
    Timestamp::now_utc()
}

#[cfg(test)]
mod tests {
    use super::*;
    use axiom_core::action::{Action, ReadDocumentAction};
    use axiom_core::digest::Nonce;
    use axiom_core::ids::{DestinationId, PrincipalId, ResourceId};
    use axiom_core::receipt::{IdempotencyKey, ReceiptDraft};
    use axiom_core::session::Principal;
    use axiom_policy::ValidatedPolicy;

    fn policy() -> ValidatedPolicy {
        ValidatedPolicy::load_str(
            r#"
schema = 1
policy_version = 4
[mandatory]
forbid_untrusted_control_effects = true
forbid_confidential_release = true
max_transfer_minor_units = 1000
allowed_currencies = ["USD"]
[[grants]]
id = "g-read"
tenant = "acme"
principal = "alice"
session = "any"
operation = "read_document"
resource = "doc:report"
destination = "documents"
expires_at = "2030-01-01T00:00:00Z"
max_uses = 5
"#,
        )
        .expect("test policy valid")
    }

    fn session_and_caps() -> (Session, Vec<Capability>) {
        let policy = policy();
        let tenant = TenantId::new("acme").expect("tenant");
        let principal = PrincipalId::new("alice").expect("principal");
        let session_id = SessionId::new("00112233445566778899aabbccddeeff").expect("session");
        let at = Timestamp::from_unix_seconds(1_000).expect("time");
        let session = Session::new(
            session_id.clone(),
            Principal::new(principal.clone(), tenant.clone()),
            at,
            policy.snapshot().version,
        );
        let caps = policy
            .issue_capabilities(&tenant, &principal, &session_id, at)
            .expect("issue");
        (session, caps)
    }

    fn read_action() -> Action {
        Action::ReadDocument(ReadDocumentAction {
            document: ResourceId::new("doc:report").expect("resource"),
        })
    }

    fn draft(capability: &Capability) -> ReceiptDraft {
        let action = read_action();
        ReceiptDraft {
            operation_id: OperationId::random().expect("entropy"),
            tenant: capability.tenant.clone(),
            session: capability.session.clone(),
            action_digest: action.digest(),
            capability_id: capability.id.clone(),
            approval_id: None,
            adapter: DestinationId::new("documents").expect("destination"),
            idempotency_key: IdempotencyKey::random().expect("entropy"),
            decided_at: Timestamp::from_unix_seconds(1_001).expect("time"),
        }
    }

    #[test]
    fn create_session_persists_and_chains_audit() {
        let store = Store::open_in_memory().expect("open");
        let (session, caps) = session_and_caps();
        let at = Timestamp::from_unix_seconds(1_000).expect("time");
        store.create_session(&session, &caps, at).expect("create");
        let loaded = store.session(&session.id).expect("load").expect("exists");
        assert_eq!(loaded, session);
        let stored = store
            .capabilities_for_session(&session.id)
            .expect("capabilities");
        assert_eq!(stored.len(), 1);
        assert_eq!(stored[0].uses, 0);
        assert!(!stored[0].revoked);
        let tenant = session.principal.tenant.clone();
        store.verify_audit_chain(&tenant).expect("chain valid");
        let head = store.audit_head(&tenant).expect("head").expect("some");
        assert_eq!(head.0, 1); // session_created + capability_issued
    }

    #[test]
    fn commit_effect_consumes_capability_and_finalize_is_durable() {
        let path = tempfile::tempdir().expect("tempdir").keep();
        let db_path = path.join("axiom.sqlite3");
        let (session, caps) = session_and_caps();
        let at = Timestamp::from_unix_seconds(1_000).expect("time");
        let receipt = {
            let store = Store::open(&db_path).expect("open");
            store.create_session(&session, &caps, at).expect("create");
            let draft = draft(&caps[0]);
            let receipt = store.commit_effect(&draft, at).expect("commit");
            assert_eq!(receipt.status, ReceiptStatus::Uncertain);
            store.finalize_effect(&receipt).expect("finalize");
            receipt
        };
        // Reopen: WAL + FULL synchronous must have persisted everything.
        let store = Store::open(&db_path).expect("reopen");
        let loaded = store
            .receipt(&receipt.operation_id)
            .expect("read")
            .expect("exists");
        assert_eq!(loaded.operation_id, receipt.operation_id);
        let stored = store
            .capabilities_for_session(&session.id)
            .expect("capabilities");
        assert_eq!(stored[0].uses, 1);
        store
            .verify_audit_chain(&session.principal.tenant)
            .expect("chain");
    }

    #[test]
    fn exhausted_capability_commit_conflicts() {
        let store = Store::open_in_memory().expect("open");
        let (session, caps) = session_and_caps();
        let at = Timestamp::from_unix_seconds(1_000).expect("time");
        store.create_session(&session, &caps, at).expect("create");
        for expected_use in 1..=5 {
            let receipt = store
                .commit_effect(&draft(&caps[0]), at)
                .expect("commit within budget");
            assert_eq!(receipt.status, ReceiptStatus::Uncertain);
            let uses = store.capabilities_for_session(&session.id).expect("caps")[0].uses;
            assert_eq!(uses, expected_use);
        }
        assert!(matches!(
            store.commit_effect(&draft(&caps[0]), at),
            Err(BrokerError::CommitConflict)
        ));
    }

    #[test]
    fn expired_capability_commit_conflicts() {
        let store = Store::open_in_memory().expect("open");
        let (session, caps) = session_and_caps();
        let at = Timestamp::from_unix_seconds(1_000).expect("time");
        store.create_session(&session, &caps, at).expect("create");
        let later = Timestamp::from_unix_seconds(2_000_000_000).expect("time");
        assert!(matches!(
            store.commit_effect(&draft(&caps[0]), later),
            Err(BrokerError::CommitConflict)
        ));
    }

    #[test]
    fn commit_after_emergency_stop_conflicts_without_consuming() {
        // Fence recheck at the linearization point: a commit that arrives
        // after the durable shutdown acknowledgement must not linearize,
        // even if it was authorized before the stop.
        let store = Store::open_in_memory().expect("open");
        let (session, caps) = session_and_caps();
        let at = Timestamp::from_unix_seconds(1_000).expect("time");
        store.create_session(&session, &caps, at).expect("create");
        store.emergency_stop(at).expect("stop");
        assert!(matches!(
            store.commit_effect(&draft(&caps[0]), at),
            Err(BrokerError::CommitConflict)
        ));
        let stored = store
            .capabilities_for_session(&session.id)
            .expect("capabilities");
        assert_eq!(stored[0].uses, 0);
    }

    #[test]
    fn commit_after_session_closed_conflicts_without_consuming() {
        // Same fence for revocation / policy reload (which closes sessions):
        // a non-active session must not linearize a new effect.
        let store = Store::open_in_memory().expect("open");
        let (session, caps) = session_and_caps();
        let at = Timestamp::from_unix_seconds(1_000).expect("time");
        store.create_session(&session, &caps, at).expect("create");
        store
            .set_session_state(
                &session.id,
                SessionState::Closed,
                at,
                AuditKind::SessionClosed,
                "closed by test",
            )
            .expect("close");
        assert!(matches!(
            store.commit_effect(&draft(&caps[0]), at),
            Err(BrokerError::CommitConflict)
        ));
        let stored = store
            .capabilities_for_session(&session.id)
            .expect("capabilities");
        assert_eq!(stored[0].uses, 0);
    }

    #[test]
    fn pending_approval_flow_signs_and_issues_approval() {
        let store = Store::open_in_memory().expect("open");
        let (session, caps) = session_and_caps();
        let at = Timestamp::from_unix_seconds(1_000).expect("time");
        store.create_session(&session, &caps, at).expect("create");

        let action = read_action();
        let binding = ApprovalBinding {
            session: session.id.clone(),
            action_digest: action.digest(),
            policy_version: session.policy_version,
            policy_digest: policy().snapshot().digest,
            nonce: Nonce::from_bytes([9u8; 32]),
            expires_at: Timestamp::from_unix_seconds(1_300).expect("time"),
        };
        let request_id = ApprovalId::new("ab".repeat(32)).expect("id");
        let pending = PendingApproval {
            request_id: request_id.clone(),
            binding: binding.clone(),
            reason: ApprovalReason::MandatoryOperation,
            created_at: at,
            status: PendingStatus::Pending,
        };
        store.insert_pending(&pending, at).expect("insert pending");
        assert_eq!(store.pending_count().expect("count"), 1);

        let approval = Approval {
            id: request_id.clone(),
            binding: binding.clone(),
            approved_by: PrincipalId::new("operator").expect("principal"),
            approved_at: at,
            mac: axiom_core::digest::MacTag::from_mac_bytes([1u8; 32]),
        };
        store
            .approve_pending(&request_id, &approval, at)
            .expect("approve");
        let stored = store
            .approval_for(&session.id, &action.digest(), at)
            .expect("lookup")
            .expect("approval available");
        assert_eq!(stored.id, request_id);
        // Approval is consumed exactly once.
        let draft = ReceiptDraft {
            approval_id: Some(approval.id.clone()),
            ..draft(&caps[0])
        };
        store.commit_effect(&draft, at).expect("consume approval");
        assert!(
            store
                .approval_for(&session.id, &action.digest(), at)
                .expect("lookup")
                .is_none()
        );
        store
            .verify_audit_chain(&session.principal.tenant)
            .expect("chain");
    }

    #[test]
    fn recovery_preserves_uncertain_receipts_and_audits_scan() {
        let store = Store::open_in_memory().expect("open");
        let (session, caps) = session_and_caps();
        let at = Timestamp::from_unix_seconds(1_000).expect("time");
        store.create_session(&session, &caps, at).expect("create");
        let receipt = store
            .commit_effect(&draft(&caps[0]), at)
            .expect("commit without finalization (simulated crash)");
        let report = store.recover(at).expect("recover");
        assert_eq!(
            report.uncertain_operations,
            vec![receipt.operation_id.clone()]
        );
        // Still uncertain, never retried.
        let stored = store
            .receipt(&receipt.operation_id)
            .expect("read")
            .expect("exists");
        assert_eq!(stored.status, ReceiptStatus::Uncertain);
        store
            .verify_audit_chain(&session.principal.tenant)
            .expect("chain");
    }

    #[test]
    fn emergency_stop_is_durable_and_bumps_epoch() {
        let store = Store::open_in_memory().expect("open");
        let (session, caps) = session_and_caps();
        let at = Timestamp::from_unix_seconds(1_000).expect("time");
        store.create_session(&session, &caps, at).expect("create");
        let before = store.flags().expect("flags");
        assert!(!before.shutdown_ack);
        let flags = store.emergency_stop(at).expect("stop");
        assert!(flags.shutdown_ack);
        assert_eq!(flags.revocation_epoch, before.revocation_epoch + 1);
        assert!(store.flags().expect("flags").shutdown_ack);
        store
            .verify_audit_chain(&session.principal.tenant)
            .expect("chain");
    }

    #[test]
    fn tampered_audit_event_breaks_chain_verification() {
        let store = Store::open_in_memory().expect("open");
        let (session, caps) = session_and_caps();
        let at = Timestamp::from_unix_seconds(1_000).expect("time");
        store.create_session(&session, &caps, at).expect("create");
        // Simulate an attacker modifying an audit row.
        {
            let guard = store.lock().expect("lock");
            guard
                .execute(
                    "UPDATE audit_events SET data_json = replace(data_json, 'session created', 'session created ')
                     WHERE seq = 0",
                    [],
                )
                .expect("tamper");
        }
        assert!(store.verify_audit_chain(&session.principal.tenant).is_err());
    }

    #[test]
    fn missing_session_is_reported() {
        let store = Store::open_in_memory().expect("open");
        let missing = SessionId::new("ffffffffffffffffffffffffffffffff").expect("session");
        assert!(store.session(&missing).expect("lookup").is_none());
        assert!(matches!(
            store.set_session_state(
                &missing,
                SessionState::Closed,
                Timestamp::from_unix_seconds(1_000).expect("time"),
                AuditKind::SessionClosed,
                "close"
            ),
            Err(BrokerError::SessionNotFound(_))
        ));
    }
}
