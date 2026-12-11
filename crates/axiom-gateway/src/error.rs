//! Gateway error model and HTTP responses.
//!
//! Error responses use closed machine-readable codes and fixed safe messages:
//! no untrusted payloads, no internal paths, no upstream response bodies and no
//! secrets are ever returned to clients.

use axum::Json;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use serde_json::json;

/// A gateway failure with a stable, safe public representation.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum GatewayError {
    /// Missing/invalid bearer token.
    #[error("unauthorized")]
    Unauthorized,
    /// Authenticated but lacking a required scope or admin capability.
    #[error("forbidden")]
    Forbidden(&'static str),
    /// Resource not found or not visible to this tenant.
    #[error("not found")]
    NotFound(&'static str),
    /// Malformed or unsupported request data.
    #[error("bad request: {code}")]
    BadRequest {
        /// Machine-readable code.
        code: &'static str,
        /// Safe human-readable message.
        message: &'static str,
    },
    /// A recognised but intentionally unsupported API feature was requested.
    #[error("unsupported feature")]
    Unsupported(&'static str),
    /// Request envelope exceeded the configured limit.
    #[error("payload too large")]
    PayloadTooLarge,
    /// Per-token/adapter quota exhausted.
    #[error("rate limited")]
    RateLimited,
    /// Upstream model call failed (sanitized).
    #[error("upstream failure: {0}")]
    Upstream(&'static str),
    /// Mandatory communication guard is unavailable (fail closed).
    #[error("guard unavailable")]
    GuardUnavailable,
    /// Current state prevents the operation (revoked, stopped, exhausted).
    #[error("conflict: {0}")]
    Conflict(&'static str),
    /// Internal failure (no detail exposed).
    #[error("internal error")]
    Internal,
}

impl GatewayError {
    /// HTTP status code.
    #[must_use]
    pub fn status(&self) -> StatusCode {
        match self {
            Self::Unauthorized => StatusCode::UNAUTHORIZED,
            Self::Forbidden(_) => StatusCode::FORBIDDEN,
            Self::NotFound(_) => StatusCode::NOT_FOUND,
            Self::BadRequest { .. } | Self::Unsupported(_) => StatusCode::BAD_REQUEST,
            Self::PayloadTooLarge => StatusCode::PAYLOAD_TOO_LARGE,
            Self::RateLimited => StatusCode::TOO_MANY_REQUESTS,
            Self::Upstream(_) => StatusCode::BAD_GATEWAY,
            Self::GuardUnavailable => StatusCode::SERVICE_UNAVAILABLE,
            Self::Conflict(_) => StatusCode::CONFLICT,
            Self::Internal => StatusCode::INTERNAL_SERVER_ERROR,
        }
    }

    /// Machine-readable error code.
    #[must_use]
    pub fn code(&self) -> &'static str {
        match self {
            Self::Unauthorized => "unauthorized",
            Self::Forbidden(reason) => reason,
            Self::NotFound(kind) => match *kind {
                "session" => "session_not_found",
                "receipt" => "operation_not_found",
                "approval" => "approval_not_found",
                "model" => "model_not_found",
                _ => "not_found",
            },
            Self::BadRequest { code, .. } => code,
            Self::Unsupported(_) => "unsupported_feature",
            Self::PayloadTooLarge => "payload_too_large",
            Self::RateLimited => "rate_limited",
            Self::Upstream(kind) => kind,
            Self::GuardUnavailable => "guard_unavailable",
            Self::Conflict(kind) => kind,
            Self::Internal => "internal_error",
        }
    }

    /// Safe public message.
    #[must_use]
    pub fn message(&self) -> String {
        match self {
            Self::Forbidden(reason) => match *reason {
                "scope_missing" => "the API token lacks the required scope".to_string(),
                "release_denied" => {
                    "data release to this model destination is not authorized".to_string()
                }
                "admin_disabled" => "the administrative plane is disabled".to_string(),
                _ => "forbidden".to_string(),
            },
            Self::NotFound(kind) => format!("{kind} not found"),
            Self::BadRequest { message, .. } => (*message).to_string(),
            Self::Unsupported(feature) => format!("feature is not supported: {feature}"),
            Self::Upstream(kind) => format!("model call failed ({kind})"),
            Self::Conflict(kind) => format!("operation rejected: {kind}"),
            other => other.to_string(),
        }
    }
}

fn request_id() -> String {
    let mut bytes = [0u8; 8];
    if getrandom::fill(&mut bytes).is_err() {
        return "unavailable".to_string();
    }
    hex::encode(bytes)
}

impl IntoResponse for GatewayError {
    fn into_response(self) -> Response {
        let status = self.status();
        let body = Json(json!({
            "error": {
                "code": self.code(),
                "message": self.message(),
                "request_id": request_id(),
            }
        }));
        (status, body).into_response()
    }
}

impl From<axum::extract::rejection::JsonRejection> for GatewayError {
    fn from(rejection: axum::extract::rejection::JsonRejection) -> Self {
        use axum::extract::rejection::JsonRejection as Rejection;
        match rejection {
            Rejection::BytesRejection(_) => Self::PayloadTooLarge,
            Rejection::MissingJsonContentType(_) => Self::BadRequest {
                code: "invalid_content_type",
                message: "content type must be application/json",
            },
            Rejection::JsonDataError(_) | Rejection::JsonSyntaxError(_) => Self::BadRequest {
                code: "invalid_json",
                message: "request body is not valid JSON for this endpoint",
            },
            _ => Self::BadRequest {
                code: "invalid_json",
                message: "request body is not valid JSON for this endpoint",
            },
        }
    }
}

impl From<axum::extract::rejection::QueryRejection> for GatewayError {
    fn from(_: axum::extract::rejection::QueryRejection) -> Self {
        Self::BadRequest {
            code: "invalid_query",
            message: "query parameters are invalid",
        }
    }
}
