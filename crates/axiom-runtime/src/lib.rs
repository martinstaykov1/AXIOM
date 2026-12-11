//! # axiom-runtime
//!
//! Local inference runtime management: builds and verifies a rootless Podman
//! sandbox, starts llama.cpp inside it, supervises the restricted IPC channel,
//! and fails closed when any isolation requirement cannot be established.

#![forbid(unsafe_code)]
