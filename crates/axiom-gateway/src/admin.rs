//! Protected administrative plane (separate listener and independent
//! credential).
//!
//! Ordinary API clients and model processes never reach these routes: they are
//! served on a distinct loopback listener with a separate 256-bit admin token.
//! On Linux the reference deployment replaces the loopback listener with an
//! access-controlled Unix socket (Phase 8); on Windows the loopback listener is
//! the documented best-effort equivalent.

use std::sync::Arc;

use axum::Json;
use axum::Router;
use axum::extract::rejection::JsonRejection;
use axum::extract::{DefaultBodyLimit, FromRequestParts, Path, State};
use axum::http::{header, request::Parts};
use axum::routing::{get, post};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use axiom_core::audit::AuditKind;
use axiom_core::ids::{ApprovalId, PrincipalId, SessionId, TenantId};
use axiom_core::time::Timestamp;
use axiom_policy::ValidatedPolicy;

use crate::auth::{AdminToken, ApiScope};
use crate::config::AdminCredential;
use crate::error::GatewayError;
use crate::routes::broker_to_http;
use crate::state::AppState;

/// Authenticated administrative caller.
#[derive(Debug, Clone)]
pub struct AdminAuthenticated(pub AdminCredential);

impl FromRequestParts<Arc<AppState>> for AdminAuthenticated {
    type Rejection = GatewayError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &Arc<AppState>,
    ) -> Result<Self, Self::Rejection> {
        let credential = state
            .config
            .admin
            .clone()
            .ok_or(GatewayError::Forbidden("admin_disabled"))?;
        let header_value = parts
            .headers
            .get(header::AUTHORIZATION)
            .and_then(|value| value.to_str().ok())
            .ok_or(GatewayError::Unauthorized)?;
        let raw = header_value
            .strip_prefix("Bearer ")
            .ok_or(GatewayError::Unauthorized)?;
        if credential.token.verify(raw) {
            Ok(Self(credential))
        } else {
            Err(GatewayError::Unauthorized)
        }
    }
}

/// Build the administrative router.
pub fn admin_router(state: Arc<AppState>) -> Router {
    let max = state.config.max_request_bytes;
    Router::new()
        .route("/admin/status", get(status))
        .route("/admin/approvals/{id}/approve", post(approve))
        .route("/admin/approvals/{id}/reject", post(reject))
        .route("/admin/sessions/{id}/revoke", post(revoke_session))
        .route("/admin/stop", post(stop))
        .route("/admin/policy/reload", post(reload_policy))
        .route("/admin/tokens", post(issue_token))
        .layer(DefaultBodyLimit::max(max))
        .layer(tower_http::limit::RequestBodyLimitLayer::new(max))
        .with_state(state)
}

async fn status(
    State(state): State<Arc<AppState>>,
    _admin: AdminAuthenticated,
) -> Result<Json<Value>, GatewayError> {
    let broker_status = state.broker.status().map_err(broker_to_http)?;
    let tokens = state.tokens.len()?;
    Ok(Json(json!({
        "broker": broker_status,
        "gateway": {
            "started_at": state.started_at,
            "tokens": tokens,
            "routes": state.models.summaries(),
            "admin_enabled": state.config.admin.is_some(),
        }
    })))
}

fn parse_approval_id(raw: &str) -> Result<ApprovalId, GatewayError> {
    ApprovalId::new(raw).map_err(|_| GatewayError::BadRequest {
        code: "invalid_approval_id",
        message: "approval request id is invalid",
    })
}

fn parse_session_id(raw: &str) -> Result<SessionId, GatewayError> {
    SessionId::new(raw).map_err(|_| GatewayError::BadRequest {
        code: "invalid_session_id",
        message: "session id is invalid",
    })
}

async fn approve(
    State(state): State<Arc<AppState>>,
    admin: AdminAuthenticated,
    Path(id): Path<String>,
) -> Result<Json<Value>, GatewayError> {
    let request_id = parse_approval_id(&id)?;
    let approval = state
        .broker
        .approve_request(&request_id, &admin.0.principal, Timestamp::now_utc())
        .map_err(broker_to_http)?;
    Ok(Json(json!({
        "approval_id": approval.id,
        "status": "approved",
        "expires_at": approval.binding.expires_at,
        "approved_by": approval.approved_by,
    })))
}

async fn reject(
    State(state): State<Arc<AppState>>,
    _admin: AdminAuthenticated,
    Path(id): Path<String>,
) -> Result<Json<Value>, GatewayError> {
    let request_id = parse_approval_id(&id)?;
    state
        .broker
        .reject_request(&request_id, Timestamp::now_utc())
        .map_err(broker_to_http)?;
    Ok(Json(
        json!({ "approval_id": request_id, "status": "rejected" }),
    ))
}

async fn revoke_session(
    State(state): State<Arc<AppState>>,
    _admin: AdminAuthenticated,
    Path(id): Path<String>,
) -> Result<Json<Value>, GatewayError> {
    let session_id = parse_session_id(&id)?;
    state
        .broker
        .revoke_session(&session_id, Timestamp::now_utc())
        .map_err(broker_to_http)?;
    Ok(Json(
        json!({ "session_id": session_id, "state": "stopped" }),
    ))
}

async fn stop(
    State(state): State<Arc<AppState>>,
    _admin: AdminAuthenticated,
) -> Result<Json<Value>, GatewayError> {
    state
        .broker
        .emergency_stop(Timestamp::now_utc())
        .map_err(broker_to_http)?;
    Ok(Json(json!({ "shutdown": "acknowledged" })))
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ReloadPolicyRequest {
    policy_toml: String,
}

async fn reload_policy(
    State(state): State<Arc<AppState>>,
    _admin: AdminAuthenticated,
    body: Result<Json<ReloadPolicyRequest>, JsonRejection>,
) -> Result<Json<Value>, GatewayError> {
    let Json(request) = body?;
    let policy =
        ValidatedPolicy::load_str(&request.policy_toml).map_err(|_| GatewayError::BadRequest {
            code: "policy_invalid",
            message: "policy document is invalid",
        })?;
    let version = state
        .broker
        .reload_policy(policy, Timestamp::now_utc())
        .map_err(broker_to_http)?;
    Ok(Json(json!({ "policy_version": version })))
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct IssueTokenRequest {
    tenant: TenantId,
    principal: PrincipalId,
    scopes: Vec<String>,
    /// Explicit operator trust decision for the proposal channel (default
    /// `false` = untrusted control). Only set for channels where the platform
    /// guarantees proposals are human/trusted-principal originated.
    #[serde(default)]
    trusted_control: bool,
}

#[derive(Debug, Serialize)]
struct IssueTokenResponse {
    token: String,
    tenant: TenantId,
    principal: PrincipalId,
    scopes: Vec<String>,
    trusted_control: bool,
}

async fn issue_token(
    State(state): State<Arc<AppState>>,
    _admin: AdminAuthenticated,
    body: Result<Json<IssueTokenRequest>, JsonRejection>,
) -> Result<Json<IssueTokenResponse>, GatewayError> {
    let Json(request) = body?;
    let mut scopes = Vec::with_capacity(request.scopes.len());
    for raw in &request.scopes {
        let scope = ApiScope::parse(raw).ok_or(GatewayError::BadRequest {
            code: "invalid_scope",
            message: "scope must be one of chat, actions, audit",
        })?;
        scopes.push(scope);
    }
    if scopes.is_empty() || scopes.len() > 3 {
        return Err(GatewayError::BadRequest {
            code: "invalid_scope",
            message: "at least one scope is required",
        });
    }
    let issued = state.tokens.issue_with_trust(
        request.tenant.clone(),
        request.principal.clone(),
        scopes.clone(),
        request.trusted_control,
    )?;
    // The trust decision is a privileged action: audit it (metadata only, never
    // the token value). If the audit chain is unavailable, revoke and fail.
    let detail = format!(
        "admin issued API token (trusted_control={}, scopes={})",
        request.trusted_control,
        scopes
            .iter()
            .map(|scope| scope.as_str())
            .collect::<Vec<_>>()
            .join(",")
    );
    if state
        .broker
        .record_event(
            &request.tenant,
            AuditKind::AdminTokenIssued,
            None,
            &detail,
            Timestamp::now_utc(),
        )
        .is_err()
    {
        let _ = state.tokens.revoke(&issued.token);
        return Err(GatewayError::Internal);
    }
    Ok(Json(IssueTokenResponse {
        token: issued.token,
        tenant: request.tenant,
        principal: request.principal,
        scopes: scopes
            .iter()
            .map(|scope| scope.as_str().to_string())
            .collect(),
        trusted_control: request.trusted_control,
    }))
}

/// Convenience: hash/verify helper re-exported for tests that construct admin
/// tokens directly.
#[must_use]
pub fn admin_token_from_str(value: &str) -> Option<AdminToken> {
    AdminToken::from_string(value).ok()
}
