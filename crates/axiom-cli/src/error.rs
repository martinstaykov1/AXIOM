//! CLI error model. Errors are bounded, trusted and never contain secrets.

use thiserror::Error;

/// CLI failure.
#[derive(Debug, Error)]
pub enum CliError {
    /// Invalid or missing command arguments.
    #[error("invalid arguments: {0}")]
    Arguments(String),
    /// Configuration file problem.
    #[error("configuration error: {0}")]
    Config(String),
    /// Policy validation failure.
    #[error("policy error: {0}")]
    Policy(String),
    /// Local I/O problem.
    #[error("I/O error: {0}")]
    Io(String),
    /// Broker/storage initialization failure.
    #[error("broker initialization failed: {0}")]
    Broker(String),
    /// Gateway construction failure.
    #[error("gateway initialization failed: {0}")]
    Gateway(String),
    /// Adapter/model configuration failure.
    #[error("adapter configuration failed: {0}")]
    Adapter(String),
    /// HTTP call failure.
    #[error("HTTP request failed: {0}")]
    Http(String),
    /// Remote service returned an error.
    #[error("AXIOM service error {status} ({code}): {message}")]
    Service {
        /// HTTP status.
        status: u16,
        /// Machine-readable code.
        code: String,
        /// Safe message.
        message: String,
    },
    /// Verification command failed.
    #[error("verification failed with exit code {0}")]
    Verify(i32),
}

impl CliError {
    /// Process exit code for this failure.
    #[must_use]
    pub fn exit_code(&self) -> i32 {
        match self {
            Self::Arguments(_) | Self::Config(_) => 2,
            Self::Policy(_) | Self::Broker(_) | Self::Gateway(_) | Self::Adapter(_) => 1,
            Self::Io(_) | Self::Http(_) | Self::Service { .. } => 1,
            Self::Verify(code) => {
                if *code == 0 {
                    1
                } else {
                    *code
                }
            }
        }
    }
}

impl From<std::io::Error> for CliError {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error.to_string())
    }
}
