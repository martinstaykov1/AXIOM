//! Runtime errors. All variants are trusted, bounded and contain no secrets.

use thiserror::Error;

/// Local runtime failure.
#[derive(Debug, Error)]
pub enum RuntimeError {
    /// Operating system is not supported for the isolated reference runtime.
    #[error("platform unsupported: rootless Podman reference runtime requires Linux")]
    UnsupportedPlatform,
    /// Podman tooling is missing or unusable.
    #[error("podman unavailable: {0}")]
    PodmanUnavailable(&'static str),
    /// Podman is running rootful (isolation requirement violated).
    #[error("podman is not rootless")]
    NotRootless,
    /// Sandbox specification is invalid.
    #[error("invalid sandbox specification: {0}")]
    InvalidSpec(&'static str),
    /// Failed to execute a podman command.
    #[error("podman command failed: {0}")]
    CommandFailed(&'static str),
    /// Container inspection output is malformed.
    #[error("container inspection output is invalid: {0}")]
    InvalidInspection(&'static str),
    /// A required isolation property is not present in the running container.
    #[error("isolation verification failed: {0}")]
    IsolationViolation(&'static str),
    /// IPC socket did not become ready before the deadline.
    #[error("runtime IPC socket did not become ready")]
    SocketTimeout,
    /// Filesystem/path validation failure.
    #[error("invalid runtime path: {0}")]
    InvalidPath(&'static str),
    /// Internal invariant failure.
    #[error("runtime internal error: {0}")]
    Internal(&'static str),
}
