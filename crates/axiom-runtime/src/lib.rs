//! # axiom-runtime
//!
//! Local inference runtime management: pure construction of the rootless
//! Podman sandbox command, verification of the running container through
//! `podman inspect`, restriction of the IPC channel, and fail-closed lifecycle
//! supervision.
//!
//! Security properties:
//! * all isolation parameters live in a validated [`SandboxSpec`] (pinned image
//!   digest, read-only rootfs, no network, dropped capabilities,
//!   no-new-privileges, seccomp, PID/memory/CPU limits, read-only weights, one
//!   dedicated IPC directory, non-root UID, no ambient credentials);
//! * image references MUST be pinned by `sha256` digest;
//! * container-engine invocations use a scrubbed environment and a fixed typed
//!   argument vector (no shell);
//! * after start, the real container configuration is verified from engine
//!   inspection and the inference socket must appear, otherwise the runtime
//!   fails closed and cleans up;
//! * there is **no fallback** to an unrestricted subprocess. Non-Linux hosts
//!   (including the current development host) report `BLOCKED`.
//!
//! Real OS-isolation enforcement can only be verified on Linux with rootless
//! Podman; those gates remain `BLOCKED`/`UNVERIFIED` on other hosts and are
//! never reported as passing. `unsafe` is forbidden.

#![forbid(unsafe_code)]

pub mod error;
pub mod inspect;
pub mod manager;
pub mod sandbox;

pub use error::RuntimeError;
pub use inspect::{ContainerInspection, MountInfo, parse_inspection, verify_inspection};
pub use manager::{
    CheckStatus, CommandRunner, DoctorCheck, DoctorReport, Platform, RunnerOutput, RuntimeHandle,
    RuntimeManager, StdRunner,
};
pub use sandbox::{CommandPlan, SandboxMode, SandboxSpec};
