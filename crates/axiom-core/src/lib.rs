//! # axiom-core
//!
//! Pure, deterministic core of the AXIOM authority kernel.
//!
//! This crate contains the typed data model (identifiers, information-flow
//! labels, the closed [`action::Action`] enum, capability/approval/receipt/audit
//! records), deterministic canonical encoding, and the pure authorization
//! function [`authz::authorize`].
//!
//! # Trust boundary
//!
//! Everything in this crate is trusted code. It performs no I/O, no clock
//! reads, no networking and no storage; callers pass explicit trusted
//! context, including the current time. Model output never enters as anything
//! other than validated, bounded, closed-schema input.
//!
//! # Security caveat
//!
//! The authorization function implements the policy semantics documented in
//! `SPECIFICATION.md` §6. It is not a proof of the Rust implementation; the
//! TLA+ model and trace-conformance tests are separate evidence artifacts.

#![forbid(unsafe_code)]
#![deny(missing_debug_implementations)]

pub mod action;
pub mod approval;
pub mod audit;
pub mod authz;
pub mod canonical;
pub mod capability;
pub mod decision;
pub mod digest;
pub mod error;
pub mod ids;
pub mod labels;
pub mod policy;
pub mod receipt;
pub mod session;
pub mod text;
pub mod time;

pub use error::ValidationError;
