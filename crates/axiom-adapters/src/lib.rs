//! # axiom-adapters
//!
//! Model adapters with strict, operator-configured destinations: an
//! OpenAI-compatible HTTPS adapter (including DeepSeek-compatible endpoints),
//! an Anthropic Messages adapter, a local llama.cpp adapter (loopback-only,
//! OpenAI-compatible) and a deterministic adversarial fixture adapter used by
//! tests and benchmarks.
//!
//! Security properties (defence in depth; see `../../../docs/THREAT_MODEL.md`):
//! * the client never controls the upstream URL or upstream model id;
//! * remote endpoints must be HTTPS, redirects are disabled, TLS is validated
//!   with rustls (operator-provided private roots supported);
//! * connect/total deadlines, request/response size limits and per-adapter
//!   concurrency/rate quotas are mandatory;
//! * API keys are zeroizing, redacted and never logged; responses are bounded
//!   and schema-checked;
//! * `ModelDestination::Remote` is flagged as a data release to the policy
//!   layer (the gateway enforces release grants).
//!
//! Adapter output is untrusted data; nothing here makes authorization
//! decisions.

#![forbid(unsafe_code)]

pub mod anthropic;
pub mod config;
pub mod fixture;
pub mod openai;
pub mod types;

pub use anthropic::AnthropicAdapter;
pub use config::{AdapterConfig, ApiKey};
pub use fixture::{FixtureAdapter, FixtureStep};
pub use openai::OpenAiCompatibleAdapter;
pub use types::{
    AdapterError, ChatMessage, ChatRole, FinishReason, ModelAdapter, ModelDestination,
    ModelRequest, ModelResponse, TokenUsage, validate_request,
};
