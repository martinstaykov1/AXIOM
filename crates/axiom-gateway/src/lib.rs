//! # axiom-gateway
//!
//! HTTP surface: scoped hashed-token authentication, a deliberately small
//! OpenAI-compatible subset, AXIOM session/action/audit routes wired to the
//! execution broker, and a separate protected administrative plane.
//!
//! Security properties:
//! * default bind is loopback; non-loopback binds require explicit opt-in;
//! * every route except `/healthz` requires a scoped 256-bit bearer token whose
//!   hash is stored, never the token itself;
//! * tenants and sessions are separated and authority records (capability ids,
//!   approval ids, idempotency keys) are stripped from public responses;
//! * unsupported OpenAI features are rejected explicitly instead of being
//!   silently ignored;
//! * remote model calls are default-deny data releases unless an exact operator
//!   release grant matches;
//! * the admin plane is a separate listener with an independent 256-bit
//!   credential.
//!
//! This crate contains no authorization decisions: every protected effect is
//! decided by the broker's deterministic kernel. `unsafe` is forbidden.

#![forbid(unsafe_code)]

pub mod admin;
pub mod auth;
pub mod config;
pub mod dashboard;
pub mod error;
pub mod guard;
pub mod routes;
pub mod server;
pub mod state;

pub use auth::{AdminToken, ApiScope, ApiTokenRecord, IssuedToken, TokenStore};
pub use config::{AdminCredential, GatewayConfig, ReleaseGrant};
pub use error::GatewayError;
pub use guard::{
    ContentGuard, GuardClient, GuardDecision, GuardEndpointConfig, GuardError, GuardOutcome,
    GuardProfile, GuardRole, GuardVerdict,
};
pub use routes::{ActionResponse, ApprovalRequiredInfo, Authenticated, PublicReceipt};
pub use server::{Gateway, GatewayAddrs};
pub use state::{AppState, ModelRouteInfo, ModelRouter};
