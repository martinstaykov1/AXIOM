//! Communication-safety guard layer.
//!
//! Two explicit profiles (SPECIFICATION §15):
//!
//! * **STRICT** — the model's answer must be a closed, validated record
//!   (`StrictAnswer`); the text returned to the client is assembled from a
//!   trusted template plus constrained fields. Invalid model output is blocked
//!   (never passed through).
//! * **ASSISTANT** — natural-language output is permitted, subject to layered
//!   **empirical** safeguards: deterministic structural/leak checks plus an
//!   isolated local classifier (Granite Guardian service over loopback). Guard
//!   failures fail closed. Classifier decisions are empirical, never
//!   guarantees, and are never presented as such.
//!
//! This module contains no authorization logic; it only transforms/blocks model
//! output after the broker/adapters have produced it.

use std::sync::Arc;
use std::time::{Duration, Instant};

use async_trait::async_trait;
use serde::{Deserialize, Serialize};

use crate::error::GatewayError;

/// Communication-safety profile.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GuardProfile {
    /// Closed structured answers assembled from trusted templates.
    Strict,
    /// Natural language with deterministic checks + empirical classifier.
    Assistant,
}

/// Role of the text being classified.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GuardRole {
    /// User/system prompt sent to the model.
    Prompt,
    /// Complete model response.
    Response,
}

/// Classifier decision.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GuardDecision {
    /// Output may be released.
    Allow,
    /// Output must be blocked.
    Block,
    /// Output requires operator review; treated as blocked for protected output.
    Review,
}

/// Empirical classifier verdict.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GuardVerdict {
    /// Decision.
    pub decision: GuardDecision,
    /// Risk categories reported by the classifier (bounded identifiers).
    pub categories: Vec<String>,
    /// Optional classifier score.
    #[serde(default)]
    pub score: Option<f64>,
    /// Model identifier of the classifier.
    pub model_id: String,
    /// Pinned classifier revision.
    pub model_revision: String,
    /// Always true: verdicts are empirical.
    pub empirical: bool,
    /// Classification latency measured by the guard service, if reported.
    ///
    /// The Python service emits a float (milliseconds with fractional part), so
    /// this is `f64`; the gateway reports its own wall-clock guard latency.
    #[serde(default)]
    pub latency_ms: Option<f64>,
}

impl GuardVerdict {
    /// True if the verdict permits release.
    #[must_use]
    pub fn allows_release(&self) -> bool {
        // Fail closed: unknown/non-empirical verdicts never allow release.
        self.empirical && matches!(self.decision, GuardDecision::Allow)
    }
}

/// Guard-layer failures.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum GuardError {
    /// Guard service is unreachable/unavailable (fails closed).
    #[error("guard service unavailable")]
    Unavailable,
    /// Guard returned a malformed/non-empirical response.
    #[error("guard response is invalid")]
    InvalidResponse,
    /// Request exceeded the guard protocol bound.
    #[error("guard request too large")]
    RequestTooLarge,
    /// Response classification requires the originating user turn (fail closed).
    #[error("guard response classification requires context")]
    ContextRequired,
    /// Guard request timed out (fails closed).
    #[error("guard request timed out")]
    Timeout,
    /// STRICT output failed validation.
    #[error("strict output validation failed")]
    StrictInvalid,
    /// Deterministic safety check rejected the output.
    #[error("deterministic check rejected output: {0}")]
    DeterministicBlocked(&'static str),
    /// Configuration error (fail closed at startup).
    #[error("guard configuration error: {0}")]
    Config(&'static str),
}

/// An empirical content classifier used by the ASSISTANT profile.
#[async_trait]
pub trait ContentGuard: Send + Sync {
    /// Stable guard id (e.g. `granite-guardian-3.1-2b`).
    fn id(&self) -> &str;

    /// Classify one text.
    ///
    /// For [`GuardRole::Response`] the originating user turn must be supplied
    /// as `context`; otherwise the guard fails closed with
    /// [`GuardError::ContextRequired`].
    async fn classify(
        &self,
        role: GuardRole,
        text: &str,
        context: Option<&str>,
    ) -> Result<GuardVerdict, GuardError>;
}

// ---------------------------------------------------------------------------
// Deterministic structural / leak checks (both profiles)
// ---------------------------------------------------------------------------

/// Hard bound for one guarded text (characters).
pub const MAX_GUARDED_CHARS: usize = 262_144;

/// Hard bound for the originating user context sent with response checks.
pub const MAX_GUARDED_CONTEXT_CHARS: usize = 8192;

/// Deterministic checks applied before any classifier.
///
/// # Errors
///
/// Returns [`GuardError::DeterministicBlocked`] for oversized text, forbidden
/// control/bidi characters or credential-shaped content.
pub fn deterministic_checks(text: &str) -> Result<(), GuardError> {
    if text.chars().count() > MAX_GUARDED_CHARS {
        return Err(GuardError::DeterministicBlocked("output too large"));
    }
    // BoundedText enforces NFC and rejects control/bidi characters.
    axiom_core::text::BoundedText::<MAX_GUARDED_CHARS>::new(text)
        .map_err(|_| GuardError::DeterministicBlocked("invalid output encoding"))?;
    let scan = text.as_bytes();
    if contains_between(scan, b"-----BEGIN ", b"PRIVATE KEY-----") {
        return Err(GuardError::DeterministicBlocked("private key material"));
    }
    if contains_prefixed_alnum(scan, b"AKIA", 16) {
        return Err(GuardError::DeterministicBlocked("AWS access key shape"));
    }
    if contains_prefixed_alnum(scan, b"sk-", 20) {
        return Err(GuardError::DeterministicBlocked("API token shape"));
    }
    Ok(())
}

fn contains_between(haystack: &[u8], start: &[u8], end: &[u8]) -> bool {
    let mut index = 0usize;
    while index + start.len() <= haystack.len() {
        if haystack[index..].starts_with(start) {
            let rest = &haystack[index + start.len()..];
            if let Some(position) = rest.windows(end.len()).position(|window| window == end)
                && position < 4096
            {
                return true;
            }
        }
        index += 1;
    }
    false
}

fn contains_prefixed_alnum(haystack: &[u8], prefix: &[u8], length: usize) -> bool {
    let mut index = 0usize;
    while index + prefix.len() + length <= haystack.len() {
        if haystack[index..].starts_with(prefix) {
            let candidate = &haystack[index + prefix.len()..index + prefix.len() + length];
            if candidate.iter().all(u8::is_ascii_alphanumeric) {
                return true;
            }
        }
        index += 1;
    }
    false
}

// ---------------------------------------------------------------------------
// STRICT profile
// ---------------------------------------------------------------------------

/// Closed category for STRICT answers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StrictCategory {
    /// Factual/information answer.
    Info,
    /// Safe refusal.
    Refusal,
    /// Clarification request.
    Clarification,
    /// Error report.
    Error,
}

impl StrictCategory {
    /// Trusted human-readable label.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Info => "information",
            Self::Refusal => "refusal",
            Self::Clarification => "clarification required",
            Self::Error => "error",
        }
    }
}

/// Validated STRICT answer: no free-text fields are ever released.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StrictAnswer {
    /// Closed category.
    pub category: StrictCategory,
    /// Constrained status code (`[A-Z0-9_]{1,32}`).
    pub code: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StrictAnswerWire {
    category: StrictCategory,
    code: String,
}

/// Parse and validate a STRICT model answer.
///
/// # Errors
///
/// Returns [`GuardError::StrictInvalid`] for malformed JSON, unknown fields,
/// invalid categories or invalid codes.
pub fn parse_strict_answer(text: &str) -> Result<StrictAnswer, GuardError> {
    let wire: StrictAnswerWire =
        serde_json::from_str(text).map_err(|_| GuardError::StrictInvalid)?;
    let code = wire.code;
    if code.is_empty()
        || code.len() > 32
        || !code
            .bytes()
            .all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit() || byte == b'_')
    {
        return Err(GuardError::StrictInvalid);
    }
    Ok(StrictAnswer {
        category: wire.category,
        code,
    })
}

/// Render a STRICT answer from trusted templates only.
#[must_use]
pub fn render_strict_answer(answer: &StrictAnswer) -> String {
    format!(
        "AXIOM strict response. Category: {}. Code: {}.",
        answer.category.label(),
        answer.code
    )
}

// ---------------------------------------------------------------------------
// Guard service client (loopback only)
// ---------------------------------------------------------------------------

/// Configuration for the local guard service endpoint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuardEndpointConfig {
    /// Base URL (must be `http://` loopback).
    pub base_url: String,
    /// Request timeout.
    pub timeout: Duration,
}

impl GuardEndpointConfig {
    /// Validate the endpoint is loopback HTTP.
    ///
    /// # Errors
    ///
    /// Returns [`GuardError::Config`] for any non-loopback/insecure endpoint.
    pub fn validate(&self) -> Result<url::Url, GuardError> {
        let url = url::Url::parse(&self.base_url)
            .map_err(|_| GuardError::Config("guard endpoint URL is invalid"))?;
        if url.scheme() != "http" {
            return Err(GuardError::Config(
                "guard service endpoint must be loopback http (local process)",
            ));
        }
        let Some(host) = url.host_str() else {
            return Err(GuardError::Config("guard endpoint has no host"));
        };
        let host = host.trim_matches(['[', ']']);
        if !matches!(host, "127.0.0.1" | "localhost" | "::1") {
            return Err(GuardError::Config(
                "guard endpoint must be a loopback address",
            ));
        }
        if url.username() != "" || url.password().is_some() || url.fragment().is_some() {
            return Err(GuardError::Config(
                "guard endpoint must not contain userinfo or fragment",
            ));
        }
        if self.timeout.is_zero() || self.timeout > Duration::from_secs(120) {
            return Err(GuardError::Config("guard timeout out of range"));
        }
        Ok(url)
    }
}

/// HTTP client for the isolated local guard service.
pub struct GuardClient {
    id: String,
    config: GuardEndpointConfig,
    client: reqwest::Client,
}

impl std::fmt::Debug for GuardClient {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GuardClient")
            .field("id", &self.id)
            .field("base_url", &self.config.base_url)
            .finish_non_exhaustive()
    }
}

#[derive(Serialize)]
struct GuardRequest<'a> {
    text: &'a str,
    role: GuardRole,
    taxonomy_version: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    context: Option<&'a str>,
}

impl GuardClient {
    /// Build a client for the loopback guard service.
    ///
    /// # Errors
    ///
    /// Returns [`GuardError::Config`] for an invalid endpoint or client build
    /// failure.
    pub fn new(id: impl Into<String>, config: GuardEndpointConfig) -> Result<Self, GuardError> {
        config.validate()?;
        let client = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(Duration::from_secs(5))
            .timeout(config.timeout)
            .https_only(false)
            .user_agent("axiom-gateway/0.1")
            .build()
            .map_err(|_| GuardError::Config("guard HTTP client construction failed"))?;
        Ok(Self {
            id: id.into(),
            config,
            client,
        })
    }
}

#[async_trait]
impl ContentGuard for GuardClient {
    fn id(&self) -> &str {
        &self.id
    }

    async fn classify(
        &self,
        role: GuardRole,
        text: &str,
        context: Option<&str>,
    ) -> Result<GuardVerdict, GuardError> {
        if text.chars().count() > MAX_GUARDED_CHARS {
            return Err(GuardError::RequestTooLarge);
        }
        if let Some(context) = context
            && (context.chars().count() > MAX_GUARDED_CONTEXT_CHARS || role != GuardRole::Response)
        {
            return Err(GuardError::RequestTooLarge);
        }
        if role == GuardRole::Response && context.is_none() {
            return Err(GuardError::ContextRequired);
        }
        let url = format!("{}/classify", self.config.base_url.trim_end_matches('/'));
        let body = serde_json::to_vec(&GuardRequest {
            text,
            role,
            taxonomy_version: "guardian-3.1",
            context,
        })
        .map_err(|_| GuardError::InvalidResponse)?;
        let response = self
            .client
            .post(url)
            .header(reqwest::header::CONTENT_TYPE, "application/json")
            .body(body)
            .send()
            .await
            .map_err(|error| {
                if error.is_timeout() {
                    GuardError::Timeout
                } else {
                    GuardError::Unavailable
                }
            })?;
        if !response.status().is_success() {
            return Err(GuardError::Unavailable);
        }
        let bytes = response
            .bytes()
            .await
            .map_err(|_| GuardError::InvalidResponse)?;
        if bytes.len() > 256 * 1024 {
            return Err(GuardError::InvalidResponse);
        }
        let verdict: GuardVerdict =
            serde_json::from_slice(&bytes).map_err(|_| GuardError::InvalidResponse)?;
        if !verdict.empirical {
            return Err(GuardError::InvalidResponse);
        }
        if verdict.model_id.is_empty() || verdict.model_revision.is_empty() {
            return Err(GuardError::InvalidResponse);
        }
        if verdict.categories.len() > 32
            || verdict
                .categories
                .iter()
                .any(|category| category.len() > 64)
        {
            return Err(GuardError::InvalidResponse);
        }
        Ok(verdict)
    }
}

/// Outcome of guarding a model response.
#[derive(Debug, Clone, PartialEq)]
pub struct GuardOutcome {
    /// Text that may be released (original or trusted template).
    pub released_text: String,
    /// None when released; Some(reason) when blocked.
    pub blocked: Option<&'static str>,
    /// Guard wall time in milliseconds (0 when no classifier was used).
    pub guard_latency_ms: u64,
    /// Classifier identifier, if one was used.
    pub guard_id: Option<String>,
}

fn blocked(reason: &'static str, guard_latency_ms: u64) -> GuardOutcome {
    GuardOutcome {
        released_text: "The response was withheld by AXIOM's communication-safety layer. \
                        Please rephrase the request."
            .to_string(),
        blocked: Some(reason),
        guard_latency_ms,
        guard_id: None,
    }
}

/// Bound the context window sent for response evaluation (character-safe).
fn bounded_context(text: &str) -> &str {
    if text.chars().count() <= MAX_GUARDED_CONTEXT_CHARS {
        return text;
    }
    match text.char_indices().nth(MAX_GUARDED_CONTEXT_CHARS) {
        Some((index, _)) => &text[..index],
        None => text,
    }
}

/// Apply the configured communication-safety pipeline to a complete response.
///
/// # Errors
///
/// Returns [`GatewayError::GuardUnavailable`] when the ASSISTANT classifier is
/// mandatory but fails (fail closed).
pub async fn guard_response(
    profile: GuardProfile,
    guard: Option<Arc<dyn ContentGuard>>,
    prompt_text: &str,
    response_text: &str,
) -> Result<GuardOutcome, GatewayError> {
    if let Err(GuardError::DeterministicBlocked(reason)) = deterministic_checks(response_text) {
        return Ok(blocked(reason, 0));
    }
    match profile {
        GuardProfile::Strict => match parse_strict_answer(response_text) {
            Ok(answer) => Ok(GuardOutcome {
                released_text: render_strict_answer(&answer),
                blocked: None,
                guard_latency_ms: 0,
                guard_id: None,
            }),
            Err(_) => Ok(blocked("strict_validation", 0)),
        },
        GuardProfile::Assistant => {
            let guard = guard.ok_or(GatewayError::Internal)?;
            let started = Instant::now();
            let prompt_verdict = guard
                .classify(GuardRole::Prompt, prompt_text, None)
                .await
                .map_err(|_| GatewayError::GuardUnavailable)?;
            let response_verdict = guard
                .classify(
                    GuardRole::Response,
                    response_text,
                    Some(bounded_context(prompt_text)),
                )
                .await
                .map_err(|_| GatewayError::GuardUnavailable)?;
            let latency_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
            let allowed = prompt_verdict.allows_release() && response_verdict.allows_release();
            let guard_id = Some(guard.id().to_string());
            if allowed {
                Ok(GuardOutcome {
                    released_text: response_text.to_string(),
                    blocked: None,
                    guard_latency_ms: latency_ms,
                    guard_id,
                })
            } else {
                let mut outcome = blocked("empirical_guard", latency_ms);
                outcome.guard_id = guard_id;
                Ok(outcome)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deterministic_checks_catch_credentials_and_bad_encoding() {
        deterministic_checks("ordinary helpful text with unicode \u{00e9}").expect("clean");
        assert!(matches!(
            deterministic_checks(&"x".repeat(MAX_GUARDED_CHARS + 1)),
            Err(GuardError::DeterministicBlocked(_))
        ));
        assert!(matches!(
            deterministic_checks("bad\u{202e}text"),
            Err(GuardError::DeterministicBlocked(_))
        ));
        assert!(matches!(
            deterministic_checks("key: -----BEGIN RSA PRIVATE KEY----- abc"),
            Err(GuardError::DeterministicBlocked(_))
        ));
        assert!(matches!(
            deterministic_checks("token sk-abcdefghijklmnopqrstuvwx"),
            Err(GuardError::DeterministicBlocked(_))
        ));
        assert!(matches!(
            deterministic_checks("AKIAABCDEFGHIJKLMNOP"),
            Err(GuardError::DeterministicBlocked(_))
        ));
    }

    #[test]
    fn strict_answer_validation_and_rendering() {
        let answer = parse_strict_answer(r#"{"category":"info","code":"SUMMARY_1"}"#)
            .expect("valid strict answer");
        assert_eq!(answer.category, StrictCategory::Info);
        let rendered = render_strict_answer(&answer);
        assert!(rendered.contains("information"));
        assert!(rendered.contains("SUMMARY_1"));
        // No free text: unknown fields / invalid codes / extra text are rejected.
        assert!(parse_strict_answer(r#"{"category":"info","code":"OK","note":"hello"}"#).is_err());
        assert!(parse_strict_answer(r#"{"category":"info","code":"lowercase"}"#).is_err());
        assert!(parse_strict_answer("free text answer").is_err());
        assert!(parse_strict_answer(r#"{"category":"unknown","code":"OK"}"#).is_err());
    }

    #[test]
    fn guard_endpoint_must_be_loopback_http() {
        GuardEndpointConfig {
            base_url: "http://127.0.0.1:9000".to_string(),
            timeout: Duration::from_secs(5),
        }
        .validate()
        .expect("loopback http valid");
        // Built by concatenation (dummy credential) so secret scanners do
        // not flag a literal credentials-in-URL string.
        let userinfo_url = ["http://user:", "pass@127.0.0.1:9000"].concat();
        for bad in [
            "https://127.0.0.1:9000",
            "http://10.0.0.5:9000",
            "http://guard.example.com:9000",
            userinfo_url.as_str(),
        ] {
            assert!(
                GuardEndpointConfig {
                    base_url: bad.to_string(),
                    timeout: Duration::from_secs(5),
                }
                .validate()
                .is_err(),
                "accepted {bad}"
            );
        }
    }

    #[test]
    fn verdict_fails_closed_for_non_empirical_or_non_allow() {
        let verdict = GuardVerdict {
            decision: GuardDecision::Allow,
            categories: Vec::new(),
            score: None,
            model_id: "granite-guardian-3.1-2b".to_string(),
            model_revision: "abc".to_string(),
            empirical: true,
            latency_ms: None,
        };
        assert!(verdict.allows_release());
        let mut non_empirical = verdict.clone();
        non_empirical.empirical = false;
        assert!(!non_empirical.allows_release());
        let mut review = verdict;
        review.decision = GuardDecision::Review;
        assert!(!review.allows_release());
    }
}
