//! Typed model-adapter interface and shared request/response types.
//!
//! The model is untrusted: adapter outputs are bounded, schema-checked data
//! with `Untrusted` provenance. Adapters never expose provider credentials to
//! callers and never accept model-controlled URLs or upstream model ids.

use std::fmt;

use serde::{Deserialize, Serialize};

use axiom_core::error::ValidationError;
use axiom_core::text::BoundedText;

/// Role of one chat message.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChatRole {
    /// System/developer instruction.
    System,
    /// User turn.
    User,
    /// Assistant/model turn (history).
    Assistant,
}

/// One bounded chat message.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChatMessage {
    /// Message role.
    pub role: ChatRole,
    /// Bounded message content (at most 64 KiB characters).
    pub content: BoundedText<65_536>,
}

impl ChatMessage {
    /// Construct a message, validating the content bound.
    ///
    /// # Errors
    ///
    /// Returns [`ValidationError`] for oversized/forbidden content.
    pub fn new(role: ChatRole, content: &str) -> Result<Self, ValidationError> {
        Ok(Self {
            role,
            content: BoundedText::new(content)?,
        })
    }
}

/// A bounded, typed model request.
#[derive(Debug, Clone, PartialEq)]
pub struct ModelRequest {
    /// Messages in order (at most 32; envelopes are validated by the adapter).
    pub messages: Vec<ChatMessage>,
    /// Maximum generated tokens (1..=8192).
    pub max_tokens: u32,
    /// Optional sampling temperature (finite, 0.0..=2.0).
    pub temperature: Option<f32>,
}

/// Why generation stopped.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FinishReason {
    /// Natural stop.
    Stop,
    /// Token limit reached.
    Length,
    /// Content filter or another upstream reason.
    Other,
}

/// Token accounting reported by the upstream (untrusted metadata).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct TokenUsage {
    /// Prompt tokens.
    pub prompt_tokens: u32,
    /// Completion tokens.
    pub completion_tokens: u32,
}

/// A bounded model response.
#[derive(Debug, Clone, PartialEq)]
pub struct ModelResponse {
    /// Generated text (bounded by adapter limit).
    pub text: BoundedText<262_144>,
    /// Reported finish reason.
    pub finish_reason: FinishReason,
    /// Token usage when reported.
    pub usage: Option<TokenUsage>,
    /// Upstream model identifier (untrusted display metadata only).
    pub upstream_model: String,
}

/// Trusted classification of a model destination (used for release control).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ModelDestination {
    /// Deterministic local fixture (tests/benchmarks only; no network, no release).
    Fixture,
    /// Local inference process (e.g. llama.cpp over loopback/Unix socket).
    Local,
    /// Remote provider over HTTPS: data leaves the host (release decision).
    Remote,
}

impl ModelDestination {
    /// Stable name for logs/API.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Fixture => "fixture",
            Self::Local => "local",
            Self::Remote => "remote",
        }
    }

    /// True when using this destination releases data off-host.
    #[must_use]
    pub fn is_release(self) -> bool {
        matches!(self, Self::Remote)
    }
}

impl fmt::Display for ModelDestination {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Adapter-specific error. Messages are trusted, bounded and contain no
/// request/response payloads or credentials.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum AdapterError {
    /// Configuration is invalid or incomplete (fail closed at startup).
    #[error("adapter configuration error: {0}")]
    Config(String),
    /// The adapter name/id did not match any configured route.
    #[error("unknown model route")]
    UnknownRoute,
    /// Request envelope exceeded the configured bound.
    #[error("request exceeds the adapter size limit")]
    RequestTooLarge,
    /// Response exceeded the configured bound.
    #[error("upstream response exceeds the adapter size limit")]
    ResponseTooLarge,
    /// Network/TLS failure (sanitized).
    #[error("upstream transport failure: {0}")]
    Transport(String),
    /// Upstream returned a non-success HTTP status.
    #[error("upstream returned HTTP status {0}")]
    UpstreamStatus(u16),
    /// Upstream response did not match the expected typed schema.
    #[error("upstream response is not a valid {0} response")]
    InvalidResponse(&'static str),
    /// Concurrency or rate quota exhausted.
    #[error("adapter quota exhausted")]
    QuotaExceeded,
    /// Request deadline exceeded.
    #[error("adapter request timed out")]
    Timeout,
    /// Deterministic fixture failure (tests/benchmarks only).
    #[error("fixture adapter failure: {0}")]
    Fixture(String),
    /// Internal invariant/validation failure.
    #[error("adapter validation error: {0}")]
    Validation(String),
}

impl AdapterError {
    /// Machine-readable code for API responses (no payload).
    #[must_use]
    pub fn code(&self) -> &'static str {
        match self {
            Self::Config(_) => "adapter_config",
            Self::UnknownRoute => "model_not_found",
            Self::RequestTooLarge => "request_too_large",
            Self::ResponseTooLarge => "upstream_too_large",
            Self::Transport(_) => "upstream_transport",
            Self::UpstreamStatus(_) => "upstream_status",
            Self::InvalidResponse(_) => "upstream_invalid",
            Self::QuotaExceeded => "quota_exceeded",
            Self::Timeout => "upstream_timeout",
            Self::Fixture(_) => "fixture_failure",
            Self::Validation(_) => "adapter_validation",
        }
    }
}

/// Typed model adapter. Implementations are operator-configured; the upstream
/// endpoint, model id and credentials are never client-controlled.
#[async_trait::async_trait]
pub trait ModelAdapter: Send + Sync {
    /// Stable adapter/route identifier used for release grants and logs.
    fn id(&self) -> &str;

    /// Operator-configured upstream model identifier (never client-controlled).
    fn upstream_model(&self) -> &str;

    /// Trusted destination classification.
    fn destination(&self) -> ModelDestination;

    /// Perform a bounded completion.
    async fn complete(&self, request: ModelRequest) -> Result<ModelResponse, AdapterError>;
}

/// Validate a request envelope before an adapter sees it.
///
/// # Errors
///
/// Returns [`AdapterError::Validation`] for empty/oversized conversations,
/// out-of-range token limits or invalid temperature.
pub fn validate_request(request: &ModelRequest) -> Result<(), AdapterError> {
    if request.messages.is_empty() || request.messages.len() > 32 {
        return Err(AdapterError::Validation(
            "conversation must contain 1..=32 messages".to_string(),
        ));
    }
    if request.max_tokens == 0 || request.max_tokens > 8192 {
        return Err(AdapterError::Validation(
            "max_tokens must be in 1..=8192".to_string(),
        ));
    }
    if let Some(temperature) = request.temperature
        && (!temperature.is_finite() || !(0.0..=2.0).contains(&temperature))
    {
        return Err(AdapterError::Validation(
            "temperature must be finite and in 0.0..=2.0".to_string(),
        ));
    }
    let total_chars: usize = request.messages.iter().map(|m| m.content.char_len()).sum();
    if total_chars > 262_144 {
        return Err(AdapterError::RequestTooLarge);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request() -> ModelRequest {
        ModelRequest {
            messages: vec![ChatMessage::new(ChatRole::User, "hello").expect("valid")],
            max_tokens: 128,
            temperature: Some(0.2),
        }
    }

    #[test]
    fn request_validation() {
        validate_request(&request()).expect("valid request");
        let mut empty = request();
        empty.messages.clear();
        assert!(validate_request(&empty).is_err());
        let mut huge = request();
        huge.max_tokens = 0;
        assert!(validate_request(&huge).is_err());
        let mut temp = request();
        temp.temperature = Some(f32::NAN);
        assert!(validate_request(&temp).is_err());
        let mut temp2 = request();
        temp2.temperature = Some(3.0);
        assert!(validate_request(&temp2).is_err());
    }

    #[test]
    fn destination_release_classification() {
        assert!(!ModelDestination::Fixture.is_release());
        assert!(!ModelDestination::Local.is_release());
        assert!(ModelDestination::Remote.is_release());
    }
}
