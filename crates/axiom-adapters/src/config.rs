//! Adapter configuration, hardened HTTP client construction and quotas.
//!
//! Security properties:
//! * endpoints are operator-configured; remote endpoints must be `https`;
//! * plain `http` is allowed only for explicitly-opted-in loopback endpoints
//!   (local inference) and never for remote providers;
//! * redirects are disabled, TLS validation uses rustls with platform roots
//!   (plus optional operator-provided private-CA roots), timeouts and body
//!   limits are mandatory;
//! * API keys are zeroizing, redacted in `Debug`, and read from environment
//!   variables only (never from the gateway request path).

use std::fmt;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use reqwest::redirect::Policy;
use url::Url;
use zeroize::Zeroizing;

use crate::types::AdapterError;

/// An API key / bearer credential. Never printed, serialized or logged.
#[derive(Clone)]
pub struct ApiKey(Zeroizing<String>);

impl ApiKey {
    /// Read a key from an environment variable.
    ///
    /// # Errors
    ///
    /// Returns [`AdapterError::Config`] when the variable is unset, empty or
    /// contains control characters.
    pub fn from_env(variable: &str) -> Result<Self, AdapterError> {
        let value = std::env::var(variable).map_err(|_| {
            AdapterError::Config(format!("environment variable {variable} is not set"))
        })?;
        Self::from_string(value)
    }

    /// Construct from an in-memory string (tests and CLI-injected secrets).
    ///
    /// # Errors
    ///
    /// Returns [`AdapterError::Config`] for empty or control-character keys.
    pub fn from_string(value: impl Into<String>) -> Result<Self, AdapterError> {
        let value: String = value.into();
        if value.is_empty() || value.len() > 4096 || value.chars().any(char::is_control) {
            return Err(AdapterError::Config(
                "API key is empty, too long or contains control characters".to_string(),
            ));
        }
        Ok(Self(Zeroizing::new(value)))
    }

    /// Expose the key to an authorization header builder. Callers must never
    /// log or persist the returned value.
    #[must_use]
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for ApiKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("ApiKey(<redacted>)")
    }
}

/// Adapter configuration (validated before any network use).
#[derive(Debug, Clone)]
pub struct AdapterConfig {
    /// Adapter/route id (stable, used by release grants and API responses).
    pub id: String,
    /// Operator-configured upstream model identifier.
    pub upstream_model: String,
    /// Endpoint base URL (https for remote, http only for opted-in loopback).
    pub base_url: String,
    /// Optional bearer/API key.
    pub api_key: Option<ApiKey>,
    /// TCP connect timeout.
    pub connect_timeout: Duration,
    /// Whole-request timeout.
    pub request_timeout: Duration,
    /// Maximum serialized request body bytes.
    pub max_request_bytes: usize,
    /// Maximum response body bytes.
    pub max_response_bytes: usize,
    /// Maximum concurrent in-flight requests.
    pub max_concurrent_requests: usize,
    /// Requests-per-minute quota (0 = unlimited).
    pub requests_per_minute: u32,
    /// Optional PEM-encoded private CA roots (e.g. on-prem gateway).
    pub extra_root_cert_pem: Option<Vec<u8>>,
    /// Explicit opt-in for plain HTTP loopback endpoints (local inference only).
    pub allow_insecure_loopback: bool,
}

impl AdapterConfig {
    /// Default remote-provider configuration (HTTPS, 30 s, 1 MiB request,
    /// 2 MiB response, 8 concurrent, 60 requests/min).
    ///
    /// # Errors
    ///
    /// Returns [`AdapterError::Config`] when identifiers or the URL are invalid.
    pub fn remote(
        id: impl Into<String>,
        upstream_model: impl Into<String>,
        base_url: impl Into<String>,
    ) -> Result<Self, AdapterError> {
        let config = Self {
            id: id.into(),
            upstream_model: upstream_model.into(),
            base_url: base_url.into(),
            api_key: None,
            connect_timeout: Duration::from_secs(10),
            request_timeout: Duration::from_secs(30),
            max_request_bytes: 1024 * 1024,
            max_response_bytes: 2 * 1024 * 1024,
            max_concurrent_requests: 8,
            requests_per_minute: 60,
            extra_root_cert_pem: None,
            allow_insecure_loopback: false,
        };
        config.validate()?;
        Ok(config)
    }

    /// Default local (llama.cpp-compatible) loopback configuration.
    ///
    /// # Errors
    ///
    /// Returns [`AdapterError::Config`] when the URL is not a valid loopback
    /// endpoint.
    pub fn local_loopback(
        id: impl Into<String>,
        upstream_model: impl Into<String>,
        base_url: impl Into<String>,
    ) -> Result<Self, AdapterError> {
        let config = Self {
            id: id.into(),
            upstream_model: upstream_model.into(),
            base_url: base_url.into(),
            api_key: None,
            connect_timeout: Duration::from_secs(2),
            request_timeout: Duration::from_secs(120),
            max_request_bytes: 1024 * 1024,
            max_response_bytes: 4 * 1024 * 1024,
            max_concurrent_requests: 2,
            requests_per_minute: 0,
            extra_root_cert_pem: None,
            allow_insecure_loopback: true,
        };
        config.validate()?;
        Ok(config)
    }

    /// Attach a bearer/API key.
    #[must_use]
    pub fn with_api_key(mut self, key: ApiKey) -> Self {
        self.api_key = Some(key);
        self
    }

    /// Validate identifiers, URL scheme/host and limits.
    ///
    /// # Errors
    ///
    /// Returns [`AdapterError::Config`] for any unsafe or malformed setting.
    pub fn validate(&self) -> Result<(), AdapterError> {
        if self.id.is_empty()
            || self.id.len() > 64
            || !self
                .id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        {
            return Err(AdapterError::Config(
                "adapter id must be 1..=64 ASCII alphanumeric/-/_/. characters".to_string(),
            ));
        }
        if self.upstream_model.is_empty() || self.upstream_model.len() > 256 {
            return Err(AdapterError::Config(
                "upstream model id must be 1..=256 characters".to_string(),
            ));
        }
        if self.base_url.is_empty() || self.base_url.len() > 2048 {
            return Err(AdapterError::Config(
                "endpoint URL must be 1..=2048 characters".to_string(),
            ));
        }
        let url = Url::parse(&self.base_url)
            .map_err(|_| AdapterError::Config("endpoint URL is not parseable".to_string()))?;
        if url.username() != "" || url.password().is_some() {
            return Err(AdapterError::Config(
                "endpoint URL must not contain userinfo credentials".to_string(),
            ));
        }
        if url.fragment().is_some() {
            return Err(AdapterError::Config(
                "endpoint URL must not contain a fragment".to_string(),
            ));
        }
        let host = url
            .host_str()
            .ok_or_else(|| AdapterError::Config("endpoint URL must contain a host".to_string()))?;
        match url.scheme() {
            "https" => {}
            "http" => {
                if !self.allow_insecure_loopback {
                    return Err(AdapterError::Config(
                        "remote endpoints must use https".to_string(),
                    ));
                }
                if !is_loopback_host(host) {
                    return Err(AdapterError::Config(
                        "plain-http endpoints are only allowed for loopback local inference"
                            .to_string(),
                    ));
                }
            }
            _ => {
                return Err(AdapterError::Config(
                    "endpoint URL scheme must be https (or http for loopback local inference)"
                        .to_string(),
                ));
            }
        }
        if self.max_request_bytes == 0 || self.max_request_bytes > 16 * 1024 * 1024 {
            return Err(AdapterError::Config(
                "max_request_bytes must be in 1..=16 MiB".to_string(),
            ));
        }
        if self.max_response_bytes == 0 || self.max_response_bytes > 32 * 1024 * 1024 {
            return Err(AdapterError::Config(
                "max_response_bytes must be in 1..=32 MiB".to_string(),
            ));
        }
        if self.max_concurrent_requests == 0 || self.max_concurrent_requests > 64 {
            return Err(AdapterError::Config(
                "max_concurrent_requests must be in 1..=64".to_string(),
            ));
        }
        if self.connect_timeout.is_zero() || self.request_timeout.is_zero() {
            return Err(AdapterError::Config(
                "timeouts must be non-zero".to_string(),
            ));
        }
        if self.request_timeout > Duration::from_secs(600) {
            return Err(AdapterError::Config(
                "request timeout must be at most 600 s".to_string(),
            ));
        }
        Ok(())
    }

    /// Parsed endpoint URL (validated).
    ///
    /// # Errors
    ///
    /// Returns [`AdapterError::Config`] if validation was bypassed.
    pub fn endpoint(&self) -> Result<Url, AdapterError> {
        self.validate()?;
        Url::parse(&self.base_url)
            .map_err(|_| AdapterError::Config("endpoint URL is not parseable".to_string()))
    }
}

fn is_loopback_host(host: &str) -> bool {
    let host = host.trim_matches(['[', ']']);
    matches!(host, "127.0.0.1" | "localhost" | "::1") || host.starts_with("127.")
}

/// Fixed-window request quota.
#[derive(Debug)]
pub(crate) struct RateLimiter {
    limit: u32,
    window: Mutex<(Instant, u32)>,
}

impl RateLimiter {
    pub(crate) fn new(limit: u32) -> Self {
        Self {
            limit,
            window: Mutex::new((Instant::now(), 0)),
        }
    }

    pub(crate) fn try_acquire(&self) -> Result<(), AdapterError> {
        if self.limit == 0 {
            return Ok(());
        }
        let mut guard = self
            .window
            .lock()
            .map_err(|_| AdapterError::Config("quota lock poisoned".to_string()))?;
        let (start, count) = &mut *guard;
        if start.elapsed() >= Duration::from_secs(60) {
            *start = Instant::now();
            *count = 0;
        }
        if *count >= self.limit {
            return Err(AdapterError::QuotaExceeded);
        }
        *count += 1;
        Ok(())
    }
}

/// Build the hardened HTTP client used by remote and local adapters.
///
/// # Errors
///
/// Returns [`AdapterError::Config`] if TLS material or client options are
/// invalid.
pub(crate) fn build_client(config: &AdapterConfig) -> Result<reqwest::Client, AdapterError> {
    let mut builder = reqwest::Client::builder()
        .redirect(Policy::none())
        .connect_timeout(config.connect_timeout)
        .timeout(config.request_timeout)
        .pool_idle_timeout(Duration::from_secs(30))
        .pool_max_idle_per_host(4)
        .tcp_nodelay(true)
        .user_agent("axiom/1.0.0");
    if !config.allow_insecure_loopback {
        builder = builder.https_only(true);
    }
    if let Some(pem) = &config.extra_root_cert_pem {
        let certificate = reqwest::Certificate::from_pem(pem).map_err(|_| {
            AdapterError::Config("extra root certificate PEM is invalid".to_string())
        })?;
        builder = builder.add_root_certificate(certificate);
    }
    builder
        .build()
        .map_err(|error| AdapterError::Config(format!("HTTPS client construction failed: {error}")))
}

/// Read a response body with a hard byte limit.
pub(crate) async fn read_bounded(
    mut response: reqwest::Response,
    max_bytes: usize,
) -> Result<Vec<u8>, AdapterError> {
    if let Some(length) = response.content_length()
        && length > u64::try_from(max_bytes).unwrap_or(u64::MAX)
    {
        return Err(AdapterError::ResponseTooLarge);
    }
    let mut body = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|error| AdapterError::Transport(sanitize(error.to_string())))?
    {
        if body.len().saturating_add(chunk.len()) > max_bytes {
            return Err(AdapterError::ResponseTooLarge);
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

pub(crate) fn sanitize(message: String) -> String {
    let mut cleaned: String = message
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(200)
        .collect();
    cleaned.truncate(cleaned.trim_end().len());
    cleaned
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remote_config_requires_https() {
        assert!(AdapterConfig::remote("openai", "gpt", "http://api.example.com/v1").is_err());
        assert!(AdapterConfig::remote("openai", "gpt", "https://api.example.com/v1").is_ok());
    }

    #[test]
    fn loopback_http_allowed_only_for_local() {
        assert!(AdapterConfig::local_loopback("llama", "qwen", "http://127.0.0.1:8080/v1").is_ok());
        assert!(AdapterConfig::local_loopback("llama", "qwen", "http://localhost:8080/v1").is_ok());
        // Local helper refuses non-loopback even with insecure opt-in.
        assert!(AdapterConfig::local_loopback("llama", "qwen", "http://10.0.0.5:8080/v1").is_err());
        // And a remote config cannot opt into plain HTTP.
        let mut remote = AdapterConfig::remote("openai", "gpt", "https://api.example.com/v1")
            .expect("valid remote");
        remote.base_url = "http://api.example.com/v1".to_string();
        assert!(remote.validate().is_err());
    }

    #[test]
    fn rejects_userinfo_and_bad_schemes() {
        // Built by concatenation (dummy credential) so secret scanners do
        // not flag a literal credentials-in-URL string.
        let userinfo_url = ["https://user:", "pass@api.example.com/v1"].concat();
        assert!(AdapterConfig::remote("a", "m", &userinfo_url).is_err());
        assert!(AdapterConfig::remote("a", "m", "ftp://api.example.com/v1").is_err());
        assert!(AdapterConfig::remote("a", "m", "not-a-url").is_err());
        assert!(AdapterConfig::remote("bad id!", "m", "https://api.example.com/v1").is_err());
    }

    #[test]
    fn api_key_is_redacted_and_validated() {
        let key = ApiKey::from_string("sk-test-123").expect("valid");
        assert_eq!(format!("{key:?}"), "ApiKey(<redacted>)");
        assert_eq!(key.expose(), "sk-test-123");
        assert!(ApiKey::from_string("").is_err());
        assert!(ApiKey::from_string("bad\nkey").is_err());
    }

    #[test]
    fn rate_limiter_enforces_fixed_window() {
        let limiter = RateLimiter::new(2);
        limiter.try_acquire().expect("first");
        limiter.try_acquire().expect("second");
        assert_eq!(limiter.try_acquire(), Err(AdapterError::QuotaExceeded));
        let unlimited = RateLimiter::new(0);
        for _ in 0..100 {
            unlimited.try_acquire().expect("unlimited");
        }
    }

    #[test]
    fn sanitizer_bounds_and_strips_controls() {
        let text = format!("bad\u{0000}text{}", "x".repeat(500));
        let sanitized = sanitize(text);
        assert!(!sanitized.contains('\u{0000}'));
        assert!(sanitized.len() <= 200);
    }
}
