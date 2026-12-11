//! Anthropic Messages adapter.
//!
//! Uses the official Messages API shape (`POST /v1/messages`, `x-api-key`,
//! `anthropic-version`). System messages are extracted into the top-level
//! `system` field (bounded), and the response content blocks are validated and
//! bounded.

use std::sync::Arc;

use serde::{Deserialize, Serialize};
use tokio::sync::Semaphore;

use crate::config::{AdapterConfig, RateLimiter, build_client, read_bounded, sanitize};
use crate::types::{
    AdapterError, ChatRole, FinishReason, ModelAdapter, ModelDestination, ModelRequest,
    ModelResponse, TokenUsage, validate_request,
};
use axiom_core::text::BoundedText;

const RESPONSE_KIND: &str = "Anthropic Messages";
const ANTHROPIC_VERSION: &str = "2023-06-01";
const MAX_SYSTEM_CHARS: usize = 32_768;

/// Adapter for the Anthropic Messages API.
pub struct AnthropicAdapter {
    config: AdapterConfig,
    client: reqwest::Client,
    limiter: RateLimiter,
    semaphore: Arc<Semaphore>,
}

impl std::fmt::Debug for AnthropicAdapter {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AnthropicAdapter")
            .field("id", &self.config.id)
            .finish_non_exhaustive()
    }
}

impl AnthropicAdapter {
    /// Construct a remote Anthropic adapter (HTTPS only).
    ///
    /// # Errors
    ///
    /// Returns [`AdapterError::Config`] if the configuration is invalid.
    pub fn remote(config: AdapterConfig) -> Result<Self, AdapterError> {
        config.validate()?;
        if config.allow_insecure_loopback {
            return Err(AdapterError::Config(
                "remote Anthropic adapter must not allow insecure endpoints".to_string(),
            ));
        }
        let client = build_client(&config)?;
        Ok(Self {
            semaphore: Arc::new(Semaphore::new(config.max_concurrent_requests)),
            limiter: RateLimiter::new(config.requests_per_minute),
            client,
            config,
        })
    }

    fn endpoint(&self) -> String {
        format!("{}/v1/messages", self.config.base_url.trim_end_matches('/'))
    }

    /// Build and size-check the upstream request body.
    ///
    /// # Errors
    ///
    /// Returns [`AdapterError::Validation`] when the conversation has no
    /// user/assistant turn or the system prompt is oversized.
    pub fn build_request_body(&self, request: &ModelRequest) -> Result<Vec<u8>, AdapterError> {
        validate_request(request)?;
        let mut system = String::new();
        let mut messages = Vec::new();
        for message in &request.messages {
            match message.role {
                ChatRole::System => {
                    if !system.is_empty() {
                        system.push_str("\n\n");
                    }
                    system.push_str(message.content.as_str());
                }
                ChatRole::User => messages.push(WireMessage {
                    role: "user",
                    content: message.content.as_str(),
                }),
                ChatRole::Assistant => messages.push(WireMessage {
                    role: "assistant",
                    content: message.content.as_str(),
                }),
            }
        }
        if messages.is_empty() {
            return Err(AdapterError::Validation(
                "Anthropic request needs at least one user/assistant message".to_string(),
            ));
        }
        if system.chars().count() > MAX_SYSTEM_CHARS {
            return Err(AdapterError::RequestTooLarge);
        }
        let wire = WireRequest {
            model: &self.config.upstream_model,
            max_tokens: request.max_tokens,
            messages,
            system: if system.is_empty() {
                None
            } else {
                Some(&system)
            },
            temperature: request.temperature,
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
    max_tokens: u32,
    messages: Vec<WireMessage<'a>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    system: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    temperature: Option<f32>,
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
    content: Vec<WireBlock>,
    #[serde(default)]
    stop_reason: Option<String>,
    #[serde(default)]
    usage: Option<WireUsage>,
}

#[derive(Deserialize)]
struct WireBlock {
    #[serde(rename = "type", default)]
    block_type: Option<String>,
    #[serde(default)]
    text: Option<String>,
}

#[derive(Deserialize)]
struct WireUsage {
    #[serde(default)]
    input_tokens: Option<u32>,
    #[serde(default)]
    output_tokens: Option<u32>,
}

fn parse_response(
    body: &[u8],
    max_text_chars: usize,
    configured_model: &str,
) -> Result<ModelResponse, AdapterError> {
    let parsed: WireResponse =
        serde_json::from_slice(body).map_err(|_| AdapterError::InvalidResponse(RESPONSE_KIND))?;
    let mut text = String::new();
    for block in parsed.content {
        if block.block_type.as_deref() == Some("text")
            && let Some(block_text) = block.text
        {
            if !text.is_empty() {
                text.push('\n');
            }
            text.push_str(&block_text);
        }
    }
    if text.is_empty() {
        return Err(AdapterError::InvalidResponse(RESPONSE_KIND));
    }
    if text.chars().count() > max_text_chars {
        return Err(AdapterError::ResponseTooLarge);
    }
    let text = BoundedText::new(text).map_err(|_| AdapterError::InvalidResponse(RESPONSE_KIND))?;
    let finish_reason = match parsed.stop_reason.as_deref() {
        Some("end_turn" | "stop_sequence") => FinishReason::Stop,
        Some("max_tokens") => FinishReason::Length,
        _ => FinishReason::Other,
    };
    let usage = parsed.usage.map(|usage| TokenUsage {
        prompt_tokens: usage.input_tokens.unwrap_or(0),
        completion_tokens: usage.output_tokens.unwrap_or(0),
    });
    Ok(ModelResponse {
        text,
        finish_reason,
        usage,
        upstream_model: parsed.model.unwrap_or_else(|| configured_model.to_string()),
    })
}

#[async_trait::async_trait]
impl ModelAdapter for AnthropicAdapter {
    fn id(&self) -> &str {
        &self.config.id
    }

    fn upstream_model(&self) -> &str {
        &self.config.upstream_model
    }

    fn destination(&self) -> ModelDestination {
        ModelDestination::Remote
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
            .header("anthropic-version", ANTHROPIC_VERSION)
            .body(body);
        if let Some(key) = &self.config.api_key {
            builder = builder.header("x-api-key", key.expose());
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

    fn request() -> ModelRequest {
        ModelRequest {
            messages: vec![
                ChatMessage::new(ChatRole::System, "be brief").expect("valid"),
                ChatMessage::new(ChatRole::User, "hello").expect("valid"),
            ],
            max_tokens: 32,
            temperature: None,
        }
    }

    #[test]
    fn request_body_extracts_system() {
        let config = AdapterConfig::remote("anthropic", "claude-test", "https://api.anthropic.com")
            .expect("valid")
            .with_api_key(ApiKey::from_string("sk-ant").expect("key"));
        let adapter = AnthropicAdapter::remote(config).expect("adapter");
        let body = adapter.build_request_body(&request()).expect("body");
        let value: serde_json::Value = serde_json::from_slice(&body).expect("json");
        assert_eq!(value["system"], "be brief");
        assert_eq!(value["messages"][0]["role"], "user");
        assert!(value["stream"].is_null());
    }

    #[test]
    fn response_parsing_joins_text_blocks() {
        let body = br#"{"model":"claude-x","content":[{"type":"text","text":"one"},{"type":"tool_use"},{"type":"text","text":"two"}],"stop_reason":"end_turn","usage":{"input_tokens":4,"output_tokens":2}}"#;
        let response = parse_response(body, 262_144, "m").expect("parse");
        assert_eq!(response.text.as_str(), "one\ntwo");
        assert_eq!(response.finish_reason, FinishReason::Stop);
        assert_eq!(response.usage.expect("usage").completion_tokens, 2);
        assert!(parse_response(br#"{"content":[]}"#, 262_144, "m").is_err());
        assert!(parse_response(br#"{"content":[{"type":"text","text":"x"}]}"#, 0, "m").is_err());
    }

    #[test]
    fn rejects_http_remote_endpoint() {
        let mut config = AdapterConfig::remote("anthropic", "claude", "https://api.anthropic.com")
            .expect("valid https config");
        config.base_url = "http://api.anthropic.com".to_string();
        assert!(AnthropicAdapter::remote(config).is_err());
    }
}
