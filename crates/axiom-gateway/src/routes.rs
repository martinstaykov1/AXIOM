//! Public HTTP API: OpenAI-compatible chat surface plus AXIOM session, action,
//! execution-status and audit routes.
//!
//! Security notes:
//! * every route except `/healthz` requires a scoped bearer token;
//! * tenants and sessions are separated: a token can only touch sessions and
//!   receipts of its own tenant/principal;
//! * effect authority stays in the broker; this layer only transports typed
//!   actions and strips authority records from responses;
//! * model calls to remote destinations are data releases and are default-deny
//!   unless an operator release grant matches exactly;
//! * no prompt/response content is written to logs or audit events.

use std::sync::Arc;

use axum::Json;
use axum::Router;
use axum::extract::rejection::JsonRejection;
use axum::extract::{DefaultBodyLimit, FromRequestParts, Path, Query, State};
use axum::http::{HeaderValue, StatusCode, header, request::Parts};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use axiom_adapters::{
    AdapterError, ChatMessage as AdapterMessage, ChatRole, FinishReason, ModelRequest,
};
use axiom_broker::{BrokerError, ProposalResult, TrustedInput};
use axiom_core::action::Action;
use axiom_core::audit::AuditKind;
use axiom_core::decision::{ApprovalReason, DenyCode};
use axiom_core::digest::Digest;
use axiom_core::ids::{ApprovalId, DestinationId, OperationId, SessionId, TenantId};
use axiom_core::labels::Confidentiality;
use axiom_core::policy::PolicyVersion;
use axiom_core::receipt::{ExecutionReceipt, ReceiptStatus};
use axiom_core::time::Timestamp;

use crate::auth::{ApiScope, ApiTokenRecord};
use crate::error::GatewayError;
use crate::guard::guard_response;
use crate::state::AppState;

/// Authenticated API token extracted from the `Authorization: Bearer` header.
#[derive(Debug, Clone)]
pub struct Authenticated(pub ApiTokenRecord);

impl FromRequestParts<Arc<AppState>> for Authenticated {
    type Rejection = GatewayError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &Arc<AppState>,
    ) -> Result<Self, Self::Rejection> {
        let header_value = parts
            .headers
            .get(header::AUTHORIZATION)
            .and_then(|value| value.to_str().ok())
            .ok_or(GatewayError::Unauthorized)?;
        let raw = header_value
            .strip_prefix("Bearer ")
            .ok_or(GatewayError::Unauthorized)?;
        state
            .tokens
            .authenticate(raw)
            .map(Self)
            .ok_or(GatewayError::Unauthorized)
    }
}

fn require_scope(auth: &Authenticated, scope: ApiScope) -> Result<(), GatewayError> {
    if auth.0.has_scope(scope) {
        Ok(())
    } else {
        Err(GatewayError::Forbidden("scope_missing"))
    }
}

/// Build the public router.
pub fn public_router(state: Arc<AppState>) -> Router {
    let max = state.config.max_request_bytes;
    Router::new()
        .route("/healthz", get(healthz))
        .route("/favicon.ico", get(crate::dashboard::favicon))
        .route("/dashboard", get(crate::dashboard::redirect))
        .route("/dashboard/", get(crate::dashboard::index))
        .route("/dashboard/app.js", get(crate::dashboard::app_js))
        .route("/dashboard/style.css", get(crate::dashboard::style_css))
        .route("/v1/models", get(list_models))
        .route("/v1/chat/completions", post(chat_completions))
        .route("/v1/sessions", post(create_session))
        .route("/v1/sessions/{id}", get(get_session))
        .route("/v1/sessions/{id}/actions", post(propose_action))
        .route("/v1/actions/{operation_id}", get(action_status))
        .route("/v1/audit", get(read_audit))
        .layer(DefaultBodyLimit::max(max))
        .layer(tower_http::limit::RequestBodyLimitLayer::new(max))
        .with_state(state)
}

async fn healthz() -> Json<Value> {
    Json(json!({ "status": "ok", "service": "axiom-gateway" }))
}

async fn list_models(
    State(state): State<Arc<AppState>>,
    _auth: Authenticated,
) -> Result<Json<Value>, GatewayError> {
    let routes = state.models.summaries();
    Ok(Json(json!({ "object": "list", "data": routes })))
}

// ---------------------------------------------------------------------------
// Chat completions
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ChatCompletionRequest {
    model: String,
    messages: Vec<ChatMessageWire>,
    #[serde(default)]
    max_tokens: Option<u32>,
    #[serde(default)]
    temperature: Option<f32>,
    #[serde(default)]
    stream: Option<bool>,
    #[serde(default)]
    n: Option<u32>,
    #[serde(default)]
    tools: Option<Value>,
    #[serde(default)]
    tool_choice: Option<Value>,
    #[serde(default)]
    functions: Option<Value>,
    #[serde(default)]
    function_call: Option<Value>,
    #[serde(default)]
    logprobs: Option<bool>,
    #[serde(default)]
    stop: Option<Value>,
    #[serde(default)]
    response_format: Option<Value>,
    #[serde(default)]
    stream_options: Option<Value>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ChatMessageWire {
    role: String,
    content: String,
}

impl ChatCompletionRequest {
    fn into_model_request(self, max_total_chars: usize) -> Result<ModelRequest, GatewayError> {
        if self.stream == Some(true) {
            return Err(GatewayError::Unsupported("streaming"));
        }
        if self.n.unwrap_or(1) > 1 {
            return Err(GatewayError::Unsupported("multiple_choices"));
        }
        let unsupported: [(&str, bool); 8] = [
            ("tools", self.tools.is_some()),
            ("tool_choice", self.tool_choice.is_some()),
            ("functions", self.functions.is_some()),
            ("function_call", self.function_call.is_some()),
            ("logprobs", self.logprobs.is_some()),
            ("stop", self.stop.is_some()),
            ("response_format", self.response_format.is_some()),
            ("stream_options", self.stream_options.is_some()),
        ];
        for (name, present) in unsupported {
            if present {
                return Err(GatewayError::Unsupported(name));
            }
        }
        if self.model.is_empty() || self.model.len() > 64 {
            return Err(GatewayError::BadRequest {
                code: "invalid_model",
                message: "model route id is invalid",
            });
        }
        if self.messages.is_empty() || self.messages.len() > 32 {
            return Err(GatewayError::BadRequest {
                code: "invalid_messages",
                message: "messages must contain 1..=32 entries",
            });
        }
        let mut messages = Vec::with_capacity(self.messages.len());
        let mut total_chars = 0usize;
        for wire in self.messages {
            let role = match wire.role.as_str() {
                "system" => ChatRole::System,
                "user" => ChatRole::User,
                "assistant" => ChatRole::Assistant,
                "tool" | "function" => return Err(GatewayError::Unsupported("tool_messages")),
                _ => {
                    return Err(GatewayError::BadRequest {
                        code: "invalid_role",
                        message: "message role must be system, user or assistant",
                    });
                }
            };
            let message =
                AdapterMessage::new(role, &wire.content).map_err(|_| GatewayError::BadRequest {
                    code: "invalid_message",
                    message: "message content is invalid or too large",
                })?;
            total_chars = total_chars.saturating_add(message.content.char_len());
            messages.push(message);
        }
        if total_chars > max_total_chars {
            return Err(GatewayError::PayloadTooLarge);
        }
        let max_tokens = self.max_tokens.unwrap_or(512);
        if max_tokens == 0 || max_tokens > 8192 {
            return Err(GatewayError::BadRequest {
                code: "invalid_max_tokens",
                message: "max_tokens must be in 1..=8192",
            });
        }
        if let Some(temperature) = self.temperature
            && (!temperature.is_finite() || !(0.0..=2.0).contains(&temperature))
        {
            return Err(GatewayError::BadRequest {
                code: "invalid_temperature",
                message: "temperature must be finite and in 0.0..=2.0",
            });
        }
        Ok(ModelRequest {
            messages,
            max_tokens,
            temperature: self.temperature,
        })
    }
}

fn finish_reason_name(reason: FinishReason) -> &'static str {
    match reason {
        FinishReason::Stop => "stop",
        FinishReason::Length => "length",
        FinishReason::Other => "other",
    }
}

fn map_adapter_error(error: AdapterError) -> GatewayError {
    match error {
        AdapterError::Timeout => GatewayError::Upstream("upstream_timeout"),
        AdapterError::QuotaExceeded => GatewayError::RateLimited,
        AdapterError::UpstreamStatus(_) => GatewayError::Upstream("upstream_status"),
        AdapterError::Transport(_) => GatewayError::Upstream("upstream_transport"),
        AdapterError::InvalidResponse(_) => GatewayError::Upstream("upstream_invalid"),
        AdapterError::ResponseTooLarge => GatewayError::Upstream("upstream_too_large"),
        AdapterError::RequestTooLarge => GatewayError::PayloadTooLarge,
        AdapterError::UnknownRoute => GatewayError::NotFound("model"),
        AdapterError::Fixture(_) => GatewayError::Upstream("fixture_failure"),
        AdapterError::Config(_) | AdapterError::Validation(_) => GatewayError::Internal,
    }
}

fn record_event(
    state: &AppState,
    tenant: &TenantId,
    kind: AuditKind,
    session: Option<SessionId>,
    detail: &str,
) -> Result<(), GatewayError> {
    state
        .broker
        .record_event(tenant, kind, session, detail, Timestamp::now_utc())
        .map_err(|_| GatewayError::Internal)
}

fn policy_version_header(state: &AppState) -> Result<HeaderValue, GatewayError> {
    let version = state
        .broker
        .policy_snapshot()
        .map_err(|_| GatewayError::Internal)?
        .version;
    HeaderValue::from_str(&version.to_string()).map_err(|_| GatewayError::Internal)
}

async fn chat_completions(
    State(state): State<Arc<AppState>>,
    auth: Authenticated,
    body: Result<Json<ChatCompletionRequest>, JsonRejection>,
) -> Result<Response, GatewayError> {
    require_scope(&auth, ApiScope::Chat)?;
    let Json(request) = body?;
    let prompt_text = request
        .messages
        .iter()
        .map(|message| message.content.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    let route_id = request.model.clone();
    let adapter = state
        .models
        .get(&route_id)
        .ok_or(GatewayError::NotFound("model"))?;
    let model_request = request.into_model_request(state.config.max_chat_total_chars)?;

    // Off-host destinations are data releases: default deny unless an exact
    // operator grant matches (tenant, adapter, confidentiality ceiling).
    if adapter.destination().is_release()
        && !state
            .config
            .release_allowed(&auth.0.tenant, adapter.id(), Confidentiality::Internal)
    {
        record_event(
            &state,
            &auth.0.tenant,
            AuditKind::ModelCallBlocked,
            None,
            "model release denied by operator policy",
        )?;
        return Err(GatewayError::Forbidden("release_denied"));
    }

    let outcome = tokio::time::timeout(
        state.config.model_call_timeout,
        adapter.complete(model_request),
    )
    .await;
    let response = match outcome {
        Err(_) => {
            record_event(
                &state,
                &auth.0.tenant,
                AuditKind::ModelCallFailed,
                None,
                "model call timed out",
            )?;
            return Err(GatewayError::Upstream("upstream_timeout"));
        }
        Ok(Err(error)) => {
            let code = error.code();
            record_event(
                &state,
                &auth.0.tenant,
                AuditKind::ModelCallFailed,
                None,
                &format!("model call failed: {code}"),
            )?;
            return Err(map_adapter_error(error));
        }
        Ok(Ok(response)) => response,
    };
    record_event(
        &state,
        &auth.0.tenant,
        AuditKind::ModelCall,
        None,
        "model call completed",
    )?;

    // Communication-safety pipeline: deterministic checks + (ASSISTANT) the
    // isolated empirical classifier. Failures fail closed; blocked output is
    // replaced by a trusted template and audited without content.
    let guard_outcome = match guard_response(
        state.config.profile,
        state.guard.clone(),
        &prompt_text,
        response.text.as_str(),
    )
    .await
    {
        Ok(outcome) => outcome,
        Err(error) => {
            if matches!(error, GatewayError::GuardUnavailable) {
                record_event(
                    &state,
                    &auth.0.tenant,
                    AuditKind::GuardFailedClosed,
                    None,
                    "guard unavailable; response withheld",
                )?;
            }
            return Err(error);
        }
    };
    if let Some(reason) = guard_outcome.blocked {
        record_event(
            &state,
            &auth.0.tenant,
            AuditKind::GuardBlocked,
            None,
            &format!("guard withheld model output: {reason}"),
        )?;
        tracing::warn!(reason, "communication guard withheld model output");
    }
    let profile_name = match state.config.profile {
        crate::guard::GuardProfile::Strict => "strict",
        crate::guard::GuardProfile::Assistant => "assistant",
    };
    let policy_header = policy_version_header(&state)?;
    let usage = response.usage.map_or_else(
        || json!({ "prompt_tokens": 0, "completion_tokens": 0, "total_tokens": 0 }),
        |usage| {
            json!({
                "prompt_tokens": usage.prompt_tokens,
                "completion_tokens": usage.completion_tokens,
                "total_tokens": usage.prompt_tokens.saturating_add(usage.completion_tokens),
            })
        },
    );
    let body = json!({
        "id": format!("chatcmpl-{}", random_hex(16)),
        "object": "chat.completion",
        "created": Timestamp::now_utc().unix_seconds(),
        "model": route_id,
        "choices": [{
            "index": 0,
            "message": { "role": "assistant", "content": guard_outcome.released_text },
            "finish_reason": finish_reason_name(response.finish_reason),
        }],
        "usage": usage,
        "axiom": {
            "destination": adapter.destination().as_str(),
            "upstream_model": response.upstream_model,
            "guard": {
                "profile": profile_name,
                "blocked": guard_outcome.blocked,
                "latency_ms": guard_outcome.guard_latency_ms,
                "id": guard_outcome.guard_id,
            },
        },
    });
    let mut http_response = (StatusCode::OK, Json(body)).into_response();
    let headers = http_response.headers_mut();
    headers.insert(
        header::HeaderName::from_static("x-axiom-policy-version"),
        policy_header,
    );
    headers.insert(
        header::HeaderName::from_static("x-axiom-guard-latency-ms"),
        HeaderValue::from_str(&guard_outcome.guard_latency_ms.to_string())
            .unwrap_or_else(|_| HeaderValue::from_static("0")),
    );
    if guard_outcome.blocked.is_some() {
        headers.insert(
            header::HeaderName::from_static("x-axiom-guard-blocked"),
            HeaderValue::from_static("1"),
        );
    }
    Ok(http_response)
}

fn random_hex(bytes: usize) -> String {
    let mut buffer = vec![0u8; bytes];
    if getrandom::fill(&mut buffer).is_err() {
        return "unavailable".to_string();
    }
    hex::encode(buffer)
}

// ---------------------------------------------------------------------------
// Sessions and actions
// ---------------------------------------------------------------------------

fn parse_session_id(raw: &str) -> Result<SessionId, GatewayError> {
    SessionId::new(raw).map_err(|_| GatewayError::BadRequest {
        code: "invalid_session_id",
        message: "session id is invalid",
    })
}

fn parse_operation_id(raw: &str) -> Result<OperationId, GatewayError> {
    OperationId::new(raw).map_err(|_| GatewayError::BadRequest {
        code: "invalid_operation_id",
        message: "operation id is invalid",
    })
}

pub(crate) fn broker_to_http(error: BrokerError) -> GatewayError {
    match error {
        BrokerError::SessionNotFound(_) => GatewayError::NotFound("session"),
        BrokerError::ApprovalRequestNotFound => GatewayError::NotFound("approval"),
        BrokerError::TooManyPendingApprovals(_, _) => GatewayError::RateLimited,
        BrokerError::CommitConflict => GatewayError::Conflict("authority_changed"),
        BrokerError::Validation(_) => GatewayError::BadRequest {
            code: "invalid_action",
            message: "action is invalid",
        },
        BrokerError::NoAdapter(_) => GatewayError::Internal,
        _ => GatewayError::Internal,
    }
}

/// Public receipt view: authority records (capability/approval ids, idempotency
/// keys) are deliberately omitted.
#[derive(Debug, Clone, Serialize)]
pub struct PublicReceipt {
    /// Operation id.
    pub operation_id: OperationId,
    /// Terminal or in-progress status.
    pub status: ReceiptStatus,
    /// Adapter destination.
    pub adapter: DestinationId,
    /// Canonical action digest.
    pub action_digest: Digest,
    /// Outcome digest when available.
    pub outcome_digest: Option<Digest>,
    /// Decision time.
    pub decided_at: Timestamp,
    /// Commit time.
    pub committed_at: Timestamp,
    /// Completion time when finalized.
    pub completed_at: Option<Timestamp>,
}

impl From<&ExecutionReceipt> for PublicReceipt {
    fn from(receipt: &ExecutionReceipt) -> Self {
        Self {
            operation_id: receipt.operation_id.clone(),
            status: receipt.status,
            adapter: receipt.adapter.clone(),
            action_digest: receipt.action_digest,
            outcome_digest: receipt.outcome_digest,
            decided_at: receipt.decided_at,
            committed_at: receipt.committed_at,
            completed_at: receipt.completed_at,
        }
    }
}

/// Pending approval information returned to the API client.
#[derive(Debug, Clone, Serialize)]
pub struct ApprovalRequiredInfo {
    /// Request id the operator approves through the admin plane.
    pub request_id: ApprovalId,
    /// Digest of the exact canonical action.
    pub action_digest: Digest,
    /// Policy version bound to the approval.
    pub policy_version: PolicyVersion,
    /// Policy digest bound to the approval.
    pub policy_digest: Digest,
    /// Request expiry.
    pub expires_at: Timestamp,
    /// Why approval is required.
    pub reason: ApprovalReason,
}

/// Outcome of a typed action proposal.
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum ActionResponse {
    /// Effect committed/executed (or explicitly uncertain).
    Executed {
        /// Public receipt view.
        receipt: PublicReceipt,
    },
    /// Denied; no effect occurred.
    Denied {
        /// Closed denial code.
        code: DenyCode,
    },
    /// Human approval required.
    ApprovalRequired {
        /// Request details.
        request: ApprovalRequiredInfo,
    },
}

async fn create_session(
    State(state): State<Arc<AppState>>,
    auth: Authenticated,
) -> Result<Json<Value>, GatewayError> {
    require_scope(&auth, ApiScope::Actions)?;
    let session = state
        .broker
        .create_session(&auth.0.tenant, &auth.0.principal, Timestamp::now_utc())
        .map_err(broker_to_http)?;
    if let Ok(mut labels) = state.session_labels.lock() {
        labels
            .entry(session.id.clone())
            .or_insert_with(axiom_core::labels::DataLabel::internal_untrusted);
    }
    Ok(Json(json!({
        "id": session.id,
        "tenant": session.principal.tenant,
        "principal": session.principal.id,
        "state": "active",
        "policy_version": session.policy_version,
        "created_at": session.created_at,
    })))
}

async fn get_session(
    State(state): State<Arc<AppState>>,
    auth: Authenticated,
    Path(id): Path<String>,
) -> Result<Json<Value>, GatewayError> {
    let session_id = parse_session_id(&id)?;
    let session = state
        .broker
        .session(&session_id)
        .map_err(broker_to_http)?
        .filter(|session| {
            session.principal.tenant == auth.0.tenant && session.principal.id == auth.0.principal
        })
        .ok_or(GatewayError::NotFound("session"))?;
    Ok(Json(json!({
        "id": session.id,
        "tenant": session.principal.tenant,
        "principal": session.principal.id,
        "state": match session.state {
            axiom_core::session::SessionState::Active => "active",
            axiom_core::session::SessionState::Closed => "closed",
            axiom_core::session::SessionState::Stopped => "stopped",
        },
        "policy_version": session.policy_version,
        "created_at": session.created_at,
    })))
}

async fn propose_action(
    State(state): State<Arc<AppState>>,
    auth: Authenticated,
    Path(id): Path<String>,
    body: Result<Json<Action>, JsonRejection>,
) -> Result<Json<ActionResponse>, GatewayError> {
    require_scope(&auth, ApiScope::Actions)?;
    let session_id = parse_session_id(&id)?;
    let session = state
        .broker
        .session(&session_id)
        .map_err(broker_to_http)?
        .filter(|session| {
            session.principal.tenant == auth.0.tenant && session.principal.id == auth.0.principal
        })
        .ok_or(GatewayError::NotFound("session"))?;
    if !session.is_active() {
        return Err(GatewayError::Conflict("session_inactive"));
    }
    let Json(action) = body?;
    let resource_label = state
        .config
        .resource_label(action.scope_resource())
        .cloned();
    // Actions arriving over the API are treated as untrusted-control input: the
    // gateway cannot attest that a model/client was not influenced by untrusted
    // content. Context labels are the session's provenance join (everything
    // this session has handled through the gateway so far), starting at
    // INTERNAL/UNTRUSTED — so handling CONFIDENTIAL material taints later
    // release decisions in the same session.
    let context_labels = state
        .session_labels
        .lock()
        .map(|labels| {
            labels
                .get(&session_id)
                .cloned()
                .unwrap_or_else(axiom_core::labels::DataLabel::internal_untrusted)
        })
        .unwrap_or_else(|_| axiom_core::labels::DataLabel::internal_untrusted());
    let input = TrustedInput {
        context_labels,
        resource_label: resource_label.clone(),
        control_tainted: !auth.0.trusted_control,
    };
    let result = state
        .broker
        .propose(&session_id, action, input, Timestamp::now_utc())
        .await
        .map_err(broker_to_http)?;
    if matches!(result, ProposalResult::Executed(_))
        && let Some(label) = &resource_label
        && let Ok(mut labels) = state.session_labels.lock()
    {
        let entry = labels
            .entry(session_id.clone())
            .or_insert_with(axiom_core::labels::DataLabel::internal_untrusted);
        *entry = entry.join(label);
    }
    let response = match result {
        ProposalResult::Executed(receipt) => ActionResponse::Executed {
            receipt: PublicReceipt::from(&receipt),
        },
        ProposalResult::Denied { code } => ActionResponse::Denied { code },
        ProposalResult::ApprovalRequired { request } => ActionResponse::ApprovalRequired {
            request: ApprovalRequiredInfo {
                request_id: request.request_id,
                action_digest: request.challenge.action_digest,
                policy_version: request.challenge.policy_version,
                policy_digest: request.challenge.policy_digest,
                expires_at: request.expires_at,
                reason: request.challenge.reason,
            },
        },
    };
    Ok(Json(response))
}

async fn action_status(
    State(state): State<Arc<AppState>>,
    auth: Authenticated,
    Path(operation_id): Path<String>,
) -> Result<Json<PublicReceipt>, GatewayError> {
    let operation = parse_operation_id(&operation_id)?;
    let receipt = state
        .broker
        .receipt(&operation)
        .map_err(broker_to_http)?
        .filter(|receipt| receipt.tenant == auth.0.tenant)
        .ok_or(GatewayError::NotFound("receipt"))?;
    Ok(Json(PublicReceipt::from(&receipt)))
}

// ---------------------------------------------------------------------------
// Audit
// ---------------------------------------------------------------------------

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct AuditQuery {
    #[serde(default)]
    after_seq: Option<u64>,
    #[serde(default)]
    limit: Option<usize>,
}

async fn read_audit(
    State(state): State<Arc<AppState>>,
    auth: Authenticated,
    query: Result<Query<AuditQuery>, axum::extract::rejection::QueryRejection>,
) -> Result<Json<Value>, GatewayError> {
    require_scope(&auth, ApiScope::Audit)?;
    let Query(query) = query?;
    let after_seq = query.after_seq.unwrap_or(0);
    let limit = query.limit.unwrap_or(100).clamp(1, 1000);
    let events = state
        .broker
        .audit_events(&auth.0.tenant, after_seq, limit)
        .map_err(broker_to_http)?;
    let data: Vec<Value> = events
        .iter()
        .map(|event| {
            json!({
                "seq": event.seq,
                "at": event.at,
                "kind": event.kind,
                "session": event.session,
                "decision_code": event.decision_code,
                "action_digest": event.action_digest,
                "operation_id": event.operation_id,
                "labels": event.labels,
                "detail": event.detail.as_str(),
                "prev_hash": event.prev_hash.to_hex(),
                "hash": event.hash.to_hex(),
            })
        })
        .collect();
    Ok(Json(json!({
        "tenant": auth.0.tenant,
        "after_seq": after_seq,
        "events": data,
    })))
}

#[cfg(test)]
mod tests {
    use super::*;
    use axiom_adapters::ModelDestination;

    fn chat_request() -> ChatCompletionRequest {
        ChatCompletionRequest {
            model: "fixture".to_string(),
            messages: vec![ChatMessageWire {
                role: "user".to_string(),
                content: "hello".to_string(),
            }],
            max_tokens: Some(16),
            temperature: None,
            stream: None,
            n: None,
            tools: None,
            tool_choice: None,
            functions: None,
            function_call: None,
            logprobs: None,
            stop: None,
            response_format: None,
            stream_options: None,
        }
    }

    #[test]
    fn chat_request_translates_and_bounds() {
        let request = chat_request().into_model_request(262_144).expect("valid");
        assert_eq!(request.max_tokens, 16);
        assert_eq!(request.messages.len(), 1);

        let mut streaming = chat_request();
        streaming.stream = Some(true);
        assert!(matches!(
            streaming.into_model_request(1024),
            Err(GatewayError::Unsupported("streaming"))
        ));

        let mut tools = chat_request();
        tools.tools = Some(json!([{"type": "function"}]));
        assert!(matches!(
            tools.into_model_request(1024),
            Err(GatewayError::Unsupported("tools"))
        ));

        let mut empty = chat_request();
        empty.messages.clear();
        assert!(matches!(
            empty.into_model_request(1024),
            Err(GatewayError::BadRequest {
                code: "invalid_messages",
                ..
            })
        ));

        let mut too_many = chat_request();
        too_many.messages = (0..33)
            .map(|_| ChatMessageWire {
                role: "user".to_string(),
                content: "x".to_string(),
            })
            .collect();
        assert!(too_many.into_model_request(1024).is_err());

        let mut invalid_temp = chat_request();
        invalid_temp.temperature = Some(f32::NAN);
        assert!(invalid_temp.into_model_request(1024).is_err());
    }

    #[test]
    fn adapter_errors_map_to_safe_public_codes() {
        assert_eq!(
            map_adapter_error(AdapterError::Timeout).status(),
            StatusCode::BAD_GATEWAY
        );
        assert_eq!(
            map_adapter_error(AdapterError::QuotaExceeded).status(),
            StatusCode::TOO_MANY_REQUESTS
        );
        assert_eq!(
            map_adapter_error(AdapterError::InvalidResponse("x")).code(),
            "upstream_invalid"
        );
        assert_eq!(
            map_adapter_error(AdapterError::Config("x".to_string())).status(),
            StatusCode::INTERNAL_SERVER_ERROR
        );
    }

    #[test]
    fn destination_release_flag_is_used() {
        assert!(!ModelDestination::Fixture.is_release());
        assert!(ModelDestination::Remote.is_release());
    }
}
