//! OpenAI-compatible adapter (works with OpenAI-style and DeepSeek-compatible
//! `/chat/completions` endpoints).
//!
//! The endpoint and upstream model are operator-configured; the client never
//! supplies a URL or upstream model id. Redirects are disabled, tokens are
//! bounded and the response schema is validated.

use std::sync::Arc;

use serde::{Deserialize, Serialize};
use tokio::sync::Semaphore;

use crate::config::{AdapterConfig, RateLimiter, build_client, read_bounded, sanitize};
use crate::types::{
    AdapterError, FinishReason, ModelAdapter, ModelDestination, ModelRequest, ModelResponse,
    TokenUsage, validate_request,
};
use axiom_core::text::BoundedText;

const RESPONSE_KIND: &str = "OpenAI-compatible chat completion";

/// Adapter for OpenAI-compatible chat-completion APIs.
pub struct OpenAiCompatibleAdapter {
    config: AdapterConfig,
    client: reqwest::Client,
    limiter: RateLimiter,
    semaphore: Arc<Semaphore>,
    destination: ModelDestination,
}

impl std::fmt::Debug for OpenAiCompatibleAdapter {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OpenAiCompatibleAdapter")
            .field("id", &self.config.id)
            .field("destination", &self.destination)
            .finish_non_exhaustive()
    }
}

impl OpenAiCompatibleAdapter {
    /// Construct a remote (HTTPS) OpenAI-compatible adapter.
    ///
    /// # Errors
    ///
    /// Returns [`AdapterError::Config`] if the configuration is invalid.
    pub fn remote(config: AdapterConfig) -> Result<Self, AdapterError> {
        config.validate()?;
        if config.allow_insecure_loopback {
            return Err(AdapterError::Config(
                "remote OpenAI-compatible adapter must not allow insecure endpoints".to_string(),
            ));
        }
        let client = build_client(&config)?;
        Ok(Self {
            semaphore: Arc::new(Semaphore::new(config.max_concurrent_requests)),
            limiter: RateLimiter::new(config.requests_per_minute),
            client,
            destination: ModelDestination::Remote,
            config,
        })
    }

    /// Construct a local llama.cpp-compatible adapter over an opted-in
    /// loopback HTTP endpoint.
    ///
    /// # Errors
    ///
    /// Returns [`AdapterError::Config`] if the endpoint is not loopback or the
    /// insecure opt-in is missing.
    pub fn llama_cpp_local(config: AdapterConfig) -> Result<Self, AdapterError> {
        config.validate()?;
        if !config.allow_insecure_loopback {
            return Err(AdapterError::Config(
                "local adapter requires explicitly opted-in loopback HTTP".to_string(),
            ));
        }
        let client = build_client(&config)?;
        Ok(Self {
            semaphore: Arc::new(Semaphore::new(config.max_concurrent_requests)),
            limiter: RateLimiter::new(config.requests_per_minute),
            client,
            destination: ModelDestination::Local,
            config,
        })
    }

    fn endpoint(&self) -> String {
        format!(
            "{}/chat/completions",
            self.config.base_url.trim_end_matches('/')
        )
    }

    /// Build and size-check the serialized upstream request body.
    ///
    /// # Errors
    ///
    /// Returns [`AdapterError::Validation`] or [`AdapterError::RequestTooLarge`].
    pub fn build_request_body(&self, request: &ModelRequest) -> Result<Vec<u8>, AdapterError> {
        validate_request(request)?;
        let wire = WireRequest {
            model: &self.config.upstream_model,
            messages: request
                .messages
                .iter()
                .map(|message| WireMessage {
                    role: match message.role {
                        crate::types::ChatRole::System => "system",
                        crate::types::ChatRole::User => "user",
                        crate::types::ChatRole::Assistant => "assistant",
                    },
                    content: message.content.as_str(),
                })
                .collect(),
            max_tokens: request.max_tokens,
            temperature: request.temperature,
            stream: false,
        };
        let body = serde_json::to_vec(&wire).map_err(|error| {
            AdapterError::Validation(format!("request serialization failed: {error}"))
        })?;
        if body.len() > self.config.max_request_bytes {
            return Err(AdapterError::RequestTooLarge);
        }
        Ok(body)
    }
}

#[derive(Serialize)]
struct WireRequest<'a> {
    model: &'a str,
    messages: Vec<WireMessage<'a>>,
    max_tokens: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    temperature: Option<f32>,
    stream: bool,
}

#[derive(Serialize)]
struct WireMessage<'a> {
    role: &'a str,
    content: &'a str,
}

#[derive(Deserialize)]
struct WireResponse {
    #[serde(default)]
    model: Option<String>,
    #[serde(default)]
    choices: Vec<WireChoice>,
    #[serde(default)]
    usage: Option<WireUsage>,
}

#[derive(Deserialize)]
struct WireChoice {
    #[serde(default)]
    message: Option<WireChoiceMessage>,
    #[serde(default)]
    finish_reason: Option<String>,
}

#[derive(Deserialize)]
struct WireChoiceMessage {
    #[serde(default)]
    content: Option<String>,
}

#[derive(Deserialize)]
struct WireUsage {
    #[serde(default)]
    prompt_tokens: Option<u32>,
    #[serde(default)]
    completion_tokens: Option<u32>,
}

fn parse_response(
    body: &[u8],
    max_text_chars: usize,
    configured_model: &str,
) -> Result<ModelResponse, AdapterError> {
    let parsed: WireResponse =
        serde_json::from_slice(body).map_err(|_| AdapterError::InvalidResponse(RESPONSE_KIND))?;
    let choice = parsed
        .choices
        .into_iter()
        .next()
        .ok_or(AdapterError::InvalidResponse(RESPONSE_KIND))?;
    let content = choice
        .message
        .and_then(|message| message.content)
        .ok_or(AdapterError::InvalidResponse(RESPONSE_KIND))?;
    if content.chars().count() > max_text_chars {
        return Err(AdapterError::ResponseTooLarge);
    }
    let text =
        BoundedText::new(content).map_err(|_| AdapterError::InvalidResponse(RESPONSE_KIND))?;
    let finish_reason = match choice.finish_reason.as_deref() {
        Some("stop") => FinishReason::Stop,
        Some("length") => FinishReason::Length,
        _ => FinishReason::Other,
    };
    let usage = parsed.usage.map(|usage| TokenUsage {
        prompt_tokens: usage.prompt_tokens.unwrap_or(0),
        completion_tokens: usage.completion_tokens.unwrap_or(0),
    });
    Ok(ModelResponse {
        text,
        finish_reason,
        usage,
        upstream_model: parsed.model.unwrap_or_else(|| configured_model.to_string()),
    })
}

#[async_trait::async_trait]
impl ModelAdapter for OpenAiCompatibleAdapter {
    fn id(&self) -> &str {
        &self.config.id
    }

    fn upstream_model(&self) -> &str {
        &self.config.upstream_model
    }

    fn destination(&self) -> ModelDestination {
        self.destination
    }

    async fn complete(&self, request: ModelRequest) -> Result<ModelResponse, AdapterError> {
        validate_request(&request)?;
        let permit = tokio::time::timeout(
            self.config.request_timeout,
            self.semaphore.clone().acquire_owned(),
        )
        .await
        .map_err(|_| AdapterError::Timeout)?
        .map_err(|_| AdapterError::Config("adapter concurrency limiter closed".to_string()))?;
        self.limiter.try_acquire()?;
        let body = self.build_request_body(&request)?;
        let mut builder = self
            .client
            .post(self.endpoint())
            .header(reqwest::header::CONTENT_TYPE, "application/json")
            .body(body);
        if let Some(key) = &self.config.api_key {
            builder = builder.header(
                reqwest::header::AUTHORIZATION,
                format!("Bearer {}", key.expose()),
            );
        }
        let response = builder.send().await.map_err(|error| {
            if error.is_timeout() {
                AdapterError::Timeout
            } else {
                AdapterError::Transport(sanitize(error.to_string()))
            }
        })?;
        let status = response.status();
        if !status.is_success() {
            return Err(AdapterError::UpstreamStatus(status.as_u16()));
        }
        let bytes = read_bounded(response, self.config.max_response_bytes).await?;
        drop(permit);
        parse_response(&bytes, 262_144, &self.config.upstream_model)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::ApiKey;
    use crate::types::ChatMessage;
    use crate::types::ChatRole;

    fn request() -> ModelRequest {
        ModelRequest {
            messages: vec![ChatMessage::new(ChatRole::User, "hello").expect("valid")],
            max_tokens: 64,
            temperature: Some(0.1),
        }
    }

    #[test]
    fn rejects_insecure_remote_configuration() {
        let mut config = AdapterConfig::remote("openai", "gpt", "https://api.example.com/v1")
            .expect("valid https config");
        config.base_url = "http://api.example.com/v1".to_string();
        assert!(OpenAiCompatibleAdapter::remote(config).is_err());
    }

    #[test]
    fn request_body_shape_is_strict() {
        let config = AdapterConfig::remote("openai", "gpt-4o-mini", "https://api.example.com/v1")
            .expect("valid")
            .with_api_key(ApiKey::from_string("sk-test").expect("key"));
        let adapter = OpenAiCompatibleAdapter::remote(config).expect("adapter");
        let body = adapter.build_request_body(&request()).expect("body");
        let value: serde_json::Value = serde_json::from_slice(&body).expect("json");
        assert_eq!(value["model"], "gpt-4o-mini");
        assert_eq!(value["stream"], false);
        assert_eq!(value["messages"][0]["role"], "user");
        assert_eq!(value["messages"][0]["content"], "hello");
        assert!(value.get("url").is_none());
    }

    #[test]
    fn response_parsing_validates_schema_and_bounds() {
        let ok = br#"{"model":"gpt-x","choices":[{"message":{"content":"hi"},"finish_reason":"stop"}],"usage":{"prompt_tokens":3,"completion_tokens":1}}"#;
        let response = parse_response(ok, 262_144, "configured").expect("parse");
        assert_eq!(response.text.as_str(), "hi");
        assert_eq!(response.finish_reason, FinishReason::Stop);
        assert_eq!(response.usage.expect("usage").prompt_tokens, 3);
        assert_eq!(response.upstream_model, "gpt-x");

        assert!(parse_response(b"{", 262_144, "m").is_err());
        assert!(parse_response(br#"{"choices":[]}"#, 262_144, "m").is_err());
        assert!(
            parse_response(br#"{"choices":[{"message":{"content":""}}]}"#, 262_144, "m").is_ok()
        );
        let huge = format!(
            r#"{{"choices":[{{"message":{{"content":"{}"}}}}]}}"#,
            "x".repeat(10)
        );
        assert!(parse_response(huge.as_bytes(), 5, "m").is_err());
    }
}
