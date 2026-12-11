//! # axiom-policy
//!
//! Trusted policy layer: parsing and validating versioned TOML policies,
//! compiling immutable policy snapshots, materializing per-session capability
//! records with OS-backed randomness, signing/verifying human approvals with
//! HMAC-SHA256, and verifying the audit hash chain.
//!
//! This crate and [`axiom_core`] form the trusted computing base for security
//! decisions. Networking, UI, inference engines and storage live outside them.
//! `unsafe` is forbidden.

#![forbid(unsafe_code)]

pub mod approval;
pub mod audit_chain;
pub mod error;
pub mod policy;
pub mod random;

pub use approval::AdminKey;
pub use error::PolicyError;
pub use policy::{
    MAX_CAPABILITIES_PER_SESSION, MAX_GRANTS, MAX_POLICY_BYTES, MAX_USES, POLICY_SCHEMA,
    ValidatedPolicy,
};
