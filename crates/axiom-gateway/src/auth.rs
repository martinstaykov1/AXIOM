//! Scoped API tokens and the independent administrative credential.
//!
//! * API tokens are 256-bit OS-random values shown to the operator exactly once;
//!   only their SHA-256 hashes are stored. Comparisons are constant-time.
//! * The administrative token is a separate credential; the admin plane is a
//!   separate listener and never shares authentication with the public API.
//! * No token value is ever logged or embedded in errors.

use std::collections::{BTreeSet, HashMap};
use std::fmt;
use std::sync::Mutex;

use axiom_core::ids::{PrincipalId, TenantId};
use sha2::{Digest as _, Sha256};
use subtle::ConstantTimeEq;
use zeroize::Zeroizing;

use crate::error::GatewayError;

/// Capability scope attached to an API token.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum ApiScope {
    /// Call model routes (`/v1/chat/completions`, `/v1/models`).
    Chat,
    /// Create sessions and propose typed actions.
    Actions,
    /// Read the tenant-scoped audit log.
    Audit,
}

impl ApiScope {
    /// Stable name.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Chat => "chat",
            Self::Actions => "actions",
            Self::Audit => "audit",
        }
    }

    /// Parse from a config/API string.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "chat" => Some(Self::Chat),
            "actions" => Some(Self::Actions),
            "audit" => Some(Self::Audit),
            _ => None,
        }
    }
}

/// Tenant/principal/scopes bound to a stored token hash.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApiTokenRecord {
    /// Token tenant.
    pub tenant: TenantId,
    /// Token principal.
    pub principal: PrincipalId,
    /// Granted scopes.
    pub scopes: BTreeSet<ApiScope>,
    /// Token is explicitly issued to a trusted-control channel: proposed
    /// actions are treated as originating from a trusted principal/human UI
    /// rather than untrusted model output. Default is `false`; only the admin
    /// plane can issue such tokens and the trust decision is audited.
    pub trusted_control: bool,
}

impl ApiTokenRecord {
    /// True if the record carries the scope.
    #[must_use]
    pub fn has_scope(&self, scope: ApiScope) -> bool {
        self.scopes.contains(&scope)
    }
}

/// A freshly issued token. The raw value is shown once and redacted in `Debug`.
#[derive(Clone)]
pub struct IssuedToken {
    /// Raw bearer token (show once to the operator; never log).
    pub token: String,
    /// Stored binding.
    pub record: ApiTokenRecord,
}

impl fmt::Debug for IssuedToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("IssuedToken")
            .field("token", &"<redacted>")
            .field("record", &self.record)
            .finish()
    }
}

/// In-memory hashed token store.
#[derive(Debug, Default)]
pub struct TokenStore {
    records: Mutex<HashMap<String, ApiTokenRecord>>,
}

impl TokenStore {
    /// Create an empty store.
    #[must_use]
    pub fn new() -> Self {
        Self {
            records: Mutex::new(HashMap::new()),
        }
    }

    /// Issue a fresh scoped token.
    ///
    /// # Errors
    ///
    /// Returns [`GatewayError::Internal`] if OS randomness or the internal lock
    /// fails.
    pub fn issue(
        &self,
        tenant: TenantId,
        principal: PrincipalId,
        scopes: impl IntoIterator<Item = ApiScope>,
    ) -> Result<IssuedToken, GatewayError> {
        self.issue_with_trust(tenant, principal, scopes, false)
    }

    /// Issue a token with an explicit control-trust decision.
    ///
    /// `trusted_control` must only be set for channels where the platform
    /// guarantees proposals originate from a trusted principal/human UI and are
    /// not derived from untrusted model/tool content. It changes only the
    /// control-taint input to the kernel; grants and mandatory approval rules
    /// still apply.
    ///
    /// # Errors
    ///
    /// Returns [`GatewayError::Internal`] if OS randomness or the lock fails.
    pub fn issue_with_trust(
        &self,
        tenant: TenantId,
        principal: PrincipalId,
        scopes: impl IntoIterator<Item = ApiScope>,
        trusted_control: bool,
    ) -> Result<IssuedToken, GatewayError> {
        let mut raw = [0u8; 32];
        getrandom::fill(&mut raw).map_err(|_| GatewayError::Internal)?;
        let token = hex::encode(raw);
        let record = ApiTokenRecord {
            tenant,
            principal,
            scopes: scopes.into_iter().collect(),
            trusted_control,
        };
        let mut records = self.records.lock().map_err(|_| GatewayError::Internal)?;
        records.insert(hash_token(&token), record.clone());
        Ok(IssuedToken { token, record })
    }

    /// Import an existing operator-generated token (trusted CLI bootstrap).
    ///
    /// The raw token must be 64 lowercase hex characters (256-bit). Only the
    /// SHA-256 hash is stored; the raw value is never retained here.
    ///
    /// # Errors
    ///
    /// Returns [`GatewayError::Internal`] for a malformed token or lock failure.
    pub fn import(
        &self,
        raw: &str,
        tenant: TenantId,
        principal: PrincipalId,
        scopes: impl IntoIterator<Item = ApiScope>,
    ) -> Result<ApiTokenRecord, GatewayError> {
        self.import_with_trust(raw, tenant, principal, scopes, false)
    }

    /// Import an operator token with an explicit control-trust decision.
    ///
    /// # Errors
    ///
    /// Returns [`GatewayError::Internal`] for a malformed token or lock failure.
    pub fn import_with_trust(
        &self,
        raw: &str,
        tenant: TenantId,
        principal: PrincipalId,
        scopes: impl IntoIterator<Item = ApiScope>,
        trusted_control: bool,
    ) -> Result<ApiTokenRecord, GatewayError> {
        if raw.len() != 64
            || !raw
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
        {
            return Err(GatewayError::Internal);
        }
        let record = ApiTokenRecord {
            tenant,
            principal,
            scopes: scopes.into_iter().collect(),
            trusted_control,
        };
        let mut records = self.records.lock().map_err(|_| GatewayError::Internal)?;
        records.insert(hash_token(raw), record.clone());
        Ok(record)
    }

    /// Authenticate a raw bearer token. Returns `None` for malformed or unknown
    /// tokens (constant-time hash comparison).
    #[must_use]
    pub fn authenticate(&self, raw: &str) -> Option<ApiTokenRecord> {
        if raw.len() != 64
            || !raw
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        {
            return None;
        }
        let digest = hash_token(raw);
        let records = self.records.lock().ok()?;
        let (stored_hash, record) = records.get_key_value(&digest)?;
        if stored_hash.as_bytes().ct_eq(digest.as_bytes()).into() {
            Some(record.clone())
        } else {
            None
        }
    }

    /// Revoke a token by raw value. Returns `true` if a token was removed.
    ///
    /// # Errors
    ///
    /// Returns [`GatewayError::Internal`] if the internal lock fails.
    pub fn revoke(&self, raw: &str) -> Result<bool, GatewayError> {
        let digest = hash_token(raw);
        let mut records = self.records.lock().map_err(|_| GatewayError::Internal)?;
        Ok(records.remove(&digest).is_some())
    }

    /// True if no tokens are stored.
    ///
    /// # Errors
    ///
    /// Returns [`GatewayError::Internal`] if the internal lock fails.
    pub fn is_empty(&self) -> Result<bool, GatewayError> {
        Ok(self.len()? == 0)
    }

    /// Number of active tokens (status display only).
    ///
    /// # Errors
    ///
    /// Returns [`GatewayError::Internal`] if the internal lock fails.
    pub fn len(&self) -> Result<usize, GatewayError> {
        Ok(self
            .records
            .lock()
            .map_err(|_| GatewayError::Internal)?
            .len())
    }
}

fn hash_token(raw: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(b"axiom-api-token-v1");
    hasher.update([0u8]);
    hasher.update(raw.as_bytes());
    hex::encode(hasher.finalize())
}

/// Independent administrative credential (256-bit bearer token).
#[derive(Clone)]
pub struct AdminToken(Zeroizing<String>);

impl AdminToken {
    /// Read from an environment variable.
    ///
    /// # Errors
    ///
    /// Returns [`GatewayError::Internal`] when the variable is missing or invalid.
    pub fn from_env(variable: &str) -> Result<Self, GatewayError> {
        let value = std::env::var(variable).map_err(|_| GatewayError::Internal)?;
        Self::from_string(value)
    }

    /// Construct from an in-memory value (tests/CLI-injected secret).
    ///
    /// # Errors
    ///
    /// Returns [`GatewayError::Internal`] for empty, oversized or
    /// control-character tokens.
    pub fn from_string(value: impl Into<String>) -> Result<Self, GatewayError> {
        let value: String = value.into();
        if value.is_empty() || value.len() > 4096 || value.chars().any(char::is_control) {
            return Err(GatewayError::Internal);
        }
        Ok(Self(Zeroizing::new(value)))
    }

    /// Constant-time verification of a presented raw token.
    #[must_use]
    pub fn verify(&self, presented: &str) -> bool {
        let expected = hash_admin_token(&self.0);
        let actual = hash_admin_token(presented);
        expected.as_bytes().ct_eq(actual.as_bytes()).into()
    }
}

impl fmt::Debug for AdminToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("AdminToken(<redacted>)")
    }
}

fn hash_admin_token(raw: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(b"axiom-admin-token-v1");
    hasher.update([0u8]);
    hasher.update(raw.as_bytes());
    hex::encode(hasher.finalize())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids() -> (TenantId, PrincipalId) {
        (
            TenantId::new("acme").expect("tenant"),
            PrincipalId::new("alice").expect("principal"),
        )
    }

    #[test]
    fn tokens_are_random_and_authenticate() {
        let store = TokenStore::new();
        let (tenant, principal) = ids();
        let issued = store
            .issue(
                tenant.clone(),
                principal.clone(),
                [ApiScope::Chat, ApiScope::Actions],
            )
            .expect("issue");
        assert_eq!(issued.token.len(), 64);
        assert!(!format!("{issued:?}").contains(&issued.token));
        let record = store.authenticate(&issued.token).expect("auth");
        assert_eq!(record.tenant, tenant);
        assert!(record.has_scope(ApiScope::Chat));
        assert!(!record.has_scope(ApiScope::Audit));
        // malformed / unknown tokens fail
        assert!(store.authenticate("not-a-token").is_none());
        let other = store
            .issue(tenant, principal, [ApiScope::Chat])
            .expect("issue 2");
        assert_ne!(issued.token, other.token);
        assert!(store.authenticate(&other.token).is_some());
        assert!(store.revoke(&other.token).expect("revoke"));
        assert!(store.authenticate(&other.token).is_none());
    }

    #[test]
    fn imported_tokens_authenticate_and_are_validated() {
        let store = TokenStore::new();
        let (tenant, principal) = ids();
        let raw = "a".repeat(64);
        let record = store
            .import(&raw, tenant.clone(), principal.clone(), [ApiScope::Chat])
            .expect("import");
        assert_eq!(record.tenant, tenant);
        assert!(store.authenticate(&raw).is_some());
        assert!(store.authenticate(&"A".repeat(64)).is_none());
        assert!(store.import("short", tenant, principal, []).is_err());
    }

    #[test]
    fn control_trust_is_recorded_and_defaults_to_false() {
        let store = TokenStore::new();
        let (tenant, principal) = ids();
        let untrusted = store
            .issue(tenant.clone(), principal.clone(), [ApiScope::Actions])
            .expect("issue");
        assert!(!untrusted.record.trusted_control);
        let trusted = store
            .issue_with_trust(tenant.clone(), principal.clone(), [ApiScope::Actions], true)
            .expect("trusted issue");
        assert!(trusted.record.trusted_control);
        assert!(
            store
                .authenticate(&trusted.token)
                .expect("auth")
                .trusted_control
        );
        let raw = "b".repeat(64);
        let imported = store
            .import_with_trust(&raw, tenant, principal, [ApiScope::Chat], true)
            .expect("import");
        assert!(imported.trusted_control);
    }

    #[test]
    fn admin_token_is_constant_time_verified_and_redacted() {
        let token = AdminToken::from_string("admin-secret-123").expect("token");
        assert!(token.verify("admin-secret-123"));
        assert!(!token.verify("admin-secret-124"));
        assert!(!token.verify(""));
        assert_eq!(format!("{token:?}"), "AdminToken(<redacted>)");
        assert!(AdminToken::from_string("").is_err());
    }
}
