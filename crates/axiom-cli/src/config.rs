//! CLI configuration file (`axiom.toml`) with documented, closed sections.
//!
//! Secrets are never inlined: only paths to operator-managed secret files are
//! stored in the configuration.

use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::CliError;

/// Top-level configuration.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AxiomConfig {
    /// Gateway listeners and profiles.
    #[serde(default)]
    pub gateway: GatewaySection,
    /// Broker storage and policy.
    #[serde(default)]
    pub broker: BrokerSection,
    /// Secret file locations.
    #[serde(default)]
    pub secrets: SecretsSection,
    /// Optional guard-service endpoint.
    #[serde(default)]
    pub guard: Option<GuardSection>,
    /// Model routes.
    #[serde(default)]
    pub models: ModelsSection,
    /// Typed tool roots and mappings.
    #[serde(default)]
    pub tools: ToolsSection,
    /// Trusted resource labels.
    #[serde(default)]
    pub resources: Vec<ResourceLabelSection>,
    /// Off-host data-release grants (default deny).
    #[serde(default)]
    pub release_grants: Vec<ReleaseGrantSection>,
    /// Optional bootstrap API token imported at startup.
    #[serde(default)]
    pub bootstrap: Option<BootstrapSection>,
}

/// Gateway section.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GatewaySection {
    /// Public bind address (port 0 = ephemeral, reported via ready file).
    #[serde(default = "default_public_bind")]
    pub public_bind: String,
    /// Admin bind address.
    #[serde(default = "default_admin_bind")]
    pub admin_bind: String,
    /// `strict` or `assistant`.
    #[serde(default = "default_profile")]
    pub profile: String,
    /// Maximum request body bytes.
    #[serde(default = "default_max_request_bytes")]
    pub max_request_bytes: usize,
    /// Model-call deadline in seconds.
    #[serde(default = "default_model_call_timeout")]
    pub model_call_timeout_secs: u64,
    /// Explicit opt-in for non-loopback binds.
    #[serde(default)]
    pub allow_non_loopback_bind: bool,
    /// Principal recorded for admin approvals.
    #[serde(default = "default_admin_principal")]
    pub admin_principal: String,
}

impl Default for GatewaySection {
    fn default() -> Self {
        Self {
            public_bind: default_public_bind(),
            admin_bind: default_admin_bind(),
            profile: default_profile(),
            max_request_bytes: default_max_request_bytes(),
            model_call_timeout_secs: default_model_call_timeout(),
            allow_non_loopback_bind: false,
            admin_principal: default_admin_principal(),
        }
    }
}

fn default_public_bind() -> String {
    "127.0.0.1:8787".to_string()
}
fn default_admin_bind() -> String {
    "127.0.0.1:8790".to_string()
}
fn default_profile() -> String {
    "strict".to_string()
}
fn default_max_request_bytes() -> usize {
    1024 * 1024
}
fn default_model_call_timeout() -> u64 {
    60
}
fn default_admin_principal() -> String {
    "operator".to_string()
}

/// Broker section.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BrokerSection {
    /// SQLite database path.
    #[serde(default = "default_database")]
    pub database: String,
    /// Policy TOML path.
    #[serde(default = "default_policy")]
    pub policy: String,
    /// Approval TTL seconds.
    #[serde(default = "default_approval_ttl")]
    pub approval_ttl_secs: i64,
    /// Adapter execution timeout seconds.
    #[serde(default = "default_adapter_timeout")]
    pub adapter_timeout_secs: u64,
}

impl Default for BrokerSection {
    fn default() -> Self {
        Self {
            database: default_database(),
            policy: default_policy(),
            approval_ttl_secs: default_approval_ttl(),
            adapter_timeout_secs: default_adapter_timeout(),
        }
    }
}

fn default_database() -> String {
    ".axiom/axiom.sqlite3".to_string()
}
fn default_policy() -> String {
    "policies/lab.toml".to_string()
}
fn default_approval_ttl() -> i64 {
    300
}
fn default_adapter_timeout() -> u64 {
    30
}

/// Secret file locations.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SecretsSection {
    /// Admin bearer token file.
    #[serde(default = "default_admin_token_file")]
    pub admin_token_file: String,
    /// Approval HMAC key file (64 lowercase hex).
    #[serde(default = "default_approval_key_file")]
    pub approval_key_file: String,
}

impl Default for SecretsSection {
    fn default() -> Self {
        Self {
            admin_token_file: default_admin_token_file(),
            approval_key_file: default_approval_key_file(),
        }
    }
}

fn default_admin_token_file() -> String {
    ".axiom/admin.token".to_string()
}
fn default_approval_key_file() -> String {
    ".axiom/approval.key".to_string()
}

/// Guard-service endpoint.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GuardSection {
    /// Base URL (`http://loopback`).
    pub endpoint: String,
    /// Timeout seconds.
    #[serde(default = "default_guard_timeout")]
    pub timeout_secs: u64,
}

fn default_guard_timeout() -> u64 {
    60
}

/// Model routes.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModelsSection {
    /// Routes.
    #[serde(default)]
    pub routes: Vec<ModelRouteSection>,
}

/// One model route.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModelRouteSection {
    /// Client-visible route id.
    pub id: String,
    /// `fixture`, `openai`, `anthropic` or `llama_local`.
    pub kind: String,
    /// Upstream model identifier.
    pub upstream_model: String,
    /// Base URL (required for non-fixture).
    #[serde(default)]
    pub base_url: Option<String>,
    /// Environment variable holding the API key (openai/anthropic).
    #[serde(default)]
    pub api_key_env: Option<String>,
    /// Scripted fixture reply (test/demo; default strict JSON).
    #[serde(default)]
    pub fixture_reply: Option<String>,
}

/// Typed tool configuration.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ToolsSection {
    /// Read-only documents root.
    #[serde(default)]
    pub documents_root: Option<String>,
    /// Writable workspace root.
    #[serde(default)]
    pub workspace_root: Option<String>,
    /// Writable inbox root.
    #[serde(default)]
    pub inbox_root: Option<String>,
    /// Document mappings.
    #[serde(default)]
    pub documents: Vec<MappingSection>,
    /// Artifact mappings.
    #[serde(default)]
    pub artifacts: Vec<MappingSection>,
    /// Inbox mappings.
    #[serde(default)]
    pub inboxes: Vec<MappingSection>,
    /// Trusted recipient allow-list.
    #[serde(default)]
    pub recipients: Vec<String>,
    /// Simulated ledger accounts.
    #[serde(default)]
    pub accounts: Vec<AccountSection>,
    /// Allowed currencies.
    #[serde(default)]
    pub allowed_currencies: Vec<String>,
    /// Synthetic record datasets.
    #[serde(default)]
    pub datasets: Vec<DatasetSection>,
}

/// Opaque resource → single-component filename.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MappingSection {
    /// Opaque resource id.
    pub resource: String,
    /// Single filename under the tool root.
    pub file: String,
}

/// One simulated ledger account.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AccountSection {
    /// Account id.
    pub account: String,
    /// Initial minor-unit balance.
    pub balance: i64,
}

/// One synthetic record dataset.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DatasetSection {
    /// Opaque dataset id.
    pub id: String,
    /// Rows as TOML tables (scalar values only).
    #[serde(default)]
    pub rows: Vec<BTreeMap<String, toml::Value>>,
}

/// Trusted resource label.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResourceLabelSection {
    /// Resource id.
    pub id: String,
    /// `public`, `internal`, `confidential` or `restricted`.
    pub confidentiality: String,
    /// `trusted` or `untrusted`.
    #[serde(default = "default_integrity")]
    pub integrity: String,
}

fn default_integrity() -> String {
    "trusted".to_string()
}

/// Off-host release grant.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReleaseGrantSection {
    /// Tenant.
    pub tenant: String,
    /// Exact adapter/route id.
    pub adapter_id: String,
    /// Maximum confidentiality (`public`/`internal`/`confidential`/`restricted`).
    pub max_confidentiality: String,
}

/// Bootstrap API token (trusted local file, imported at startup).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BootstrapSection {
    /// Tenant.
    pub tenant: String,
    /// Principal.
    pub principal: String,
    /// Scopes (`chat`, `actions`, `audit`).
    #[serde(default)]
    pub scopes: Vec<String>,
    /// File containing the 64-hex raw token.
    pub api_token_file: String,
    /// Operator-declared control-trust for the bootstrap token (default false).
    #[serde(default)]
    pub trusted_control: bool,
}

/// A loaded configuration plus its base directory for relative paths.
#[derive(Debug, Clone)]
pub struct LoadedConfig {
    /// Parsed configuration.
    pub config: AxiomConfig,
    /// Directory containing the configuration file.
    pub base_dir: PathBuf,
}

impl LoadedConfig {
    /// Load and parse a configuration file.
    ///
    /// # Errors
    ///
    /// Returns [`CliError::Config`] for I/O or parse errors.
    pub fn load(path: impl AsRef<Path>) -> Result<Self, CliError> {
        let path = path.as_ref();
        let text = std::fs::read_to_string(path).map_err(|error| {
            CliError::Config(format!("cannot read {}: {error}", path.display()))
        })?;
        let config: AxiomConfig = toml::from_str(&text)
            .map_err(|error| CliError::Config(format!("invalid TOML: {error}")))?;
        let base_dir = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .map_or_else(|| PathBuf::from("."), Path::to_path_buf);
        let loaded = Self { config, base_dir };
        loaded.validate()?;
        Ok(loaded)
    }

    /// Resolve a configured path relative to the config directory.
    #[must_use]
    pub fn path(&self, value: &str) -> PathBuf {
        let path = Path::new(value);
        if path.is_absolute() {
            path.to_path_buf()
        } else {
            self.base_dir.join(path)
        }
    }

    /// Validate semantic configuration constraints that do not need the
    /// filesystem.
    ///
    /// # Errors
    ///
    /// Returns [`CliError::Config`] for invalid values.
    pub fn validate(&self) -> Result<(), CliError> {
        let _: SocketAddr =
            self.config.gateway.public_bind.parse().map_err(|_| {
                CliError::Config("gateway.public_bind is not a socket address".into())
            })?;
        let _: SocketAddr =
            self.config.gateway.admin_bind.parse().map_err(|_| {
                CliError::Config("gateway.admin_bind is not a socket address".into())
            })?;
        match self.config.gateway.profile.as_str() {
            "strict" => {}
            "assistant" => {
                if self.config.guard.is_none() {
                    return Err(CliError::Config(
                        "profile assistant requires a [guard] endpoint".into(),
                    ));
                }
            }
            other => {
                return Err(CliError::Config(format!(
                    "unknown gateway.profile '{other}' (use strict or assistant)"
                )));
            }
        }
        if self.config.gateway.model_call_timeout_secs == 0 {
            return Err(CliError::Config(
                "gateway.model_call_timeout_secs must be positive".into(),
            ));
        }
        for route in &self.config.models.routes {
            if route.id.is_empty() || route.id.len() > 64 {
                return Err(CliError::Config("model route id is invalid".into()));
            }
            match route.kind.as_str() {
                "fixture" => {}
                "openai" | "anthropic" | "llama_local" => {
                    if route.base_url.is_none() {
                        return Err(CliError::Config(format!(
                            "model route '{}' requires base_url",
                            route.id
                        )));
                    }
                }
                other => {
                    return Err(CliError::Config(format!(
                        "unknown model route kind '{other}'"
                    )));
                }
            }
        }
        Ok(())
    }
}
