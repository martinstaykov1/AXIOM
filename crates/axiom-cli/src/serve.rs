//! `axiom serve`: build the whole AXIOM runtime from configuration and run the
//! public + administrative planes.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

use axiom_adapters::{
    AdapterConfig, AnthropicAdapter, ApiKey, FixtureAdapter, ModelAdapter, OpenAiCompatibleAdapter,
};
use axiom_broker::adapter::EffectAdapter;
use axiom_broker::broker::{Broker, BrokerConfig};
use axiom_broker::store::Store;
use axiom_broker::tools::{
    DocumentAdapter, InboxAdapter, Record, RecordsAdapter, TransferAdapter, WorkspaceAdapter,
};
use axiom_core::action::QueryValue;
use axiom_core::ids::{PrincipalId, ResourceId, TenantId};
use axiom_core::labels::{Confidentiality, DataLabel, Integrity};
use axiom_core::text::BoundedText;
use axiom_core::time::Timestamp;
use axiom_gateway::{
    AdminToken, ApiScope, ContentGuard, Gateway, GatewayConfig, GuardClient, GuardEndpointConfig,
    GuardProfile, ModelRouter, ReleaseGrant, TokenStore,
};
use axiom_policy::{AdminKey, ValidatedPolicy};

use crate::config::{DatasetSection, LoadedConfig, MappingSection, ModelRouteSection};
use crate::error::CliError;

/// Ready report written to the optional `--ready-file` and printed to stdout.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReadyReport {
    /// Public base URL.
    pub public_url: String,
    /// Admin base URL.
    pub admin_url: String,
    /// Active policy version.
    pub policy_version: String,
    /// Active policy digest.
    pub policy_digest: String,
    /// Communication-safety profile.
    pub profile: String,
    /// Process id.
    pub pid: u32,
}

/// Read a secret file, trimming trailing whitespace.
fn read_secret(path: &Path, kind: &str) -> Result<String, CliError> {
    let text = std::fs::read_to_string(path).map_err(|error| {
        CliError::Config(format!(
            "cannot read {kind} file {}: {error}",
            path.display()
        ))
    })?;
    Ok(text.trim().to_string())
}

fn parse_confidentiality(value: &str) -> Result<Confidentiality, CliError> {
    match value {
        "public" => Ok(Confidentiality::Public),
        "internal" => Ok(Confidentiality::Internal),
        "confidential" => Ok(Confidentiality::Confidential),
        "restricted" => Ok(Confidentiality::Restricted),
        other => Err(CliError::Config(format!(
            "unknown confidentiality '{other}'"
        ))),
    }
}

fn parse_integrity(value: &str) -> Result<Integrity, CliError> {
    match value {
        "trusted" => Ok(Integrity::Trusted),
        "untrusted" => Ok(Integrity::Untrusted),
        other => Err(CliError::Config(format!("unknown integrity '{other}'"))),
    }
}

fn scope(value: &str) -> Result<ApiScope, CliError> {
    ApiScope::parse(value).ok_or_else(|| CliError::Config(format!("unknown API scope '{value}'")))
}

fn mapping_entries(mappings: &[MappingSection]) -> Result<Vec<(ResourceId, String)>, CliError> {
    let mut entries = Vec::with_capacity(mappings.len());
    for mapping in mappings {
        let resource = ResourceId::new(&mapping.resource)
            .map_err(|error| CliError::Config(format!("invalid resource id: {error}")))?;
        entries.push((resource, mapping.file.clone()));
    }
    Ok(entries)
}

fn ensure_dir(path: &Path, what: &str) -> Result<(), CliError> {
    std::fs::create_dir_all(path).map_err(|error| {
        CliError::Adapter(format!("cannot create {what} {}: {error}", path.display()))
    })
}

fn record_value(value: &toml::Value) -> Result<QueryValue, CliError> {
    match value {
        toml::Value::String(text) => BoundedText::<128>::new(text.clone())
            .map(QueryValue::Text)
            .map_err(|_| CliError::Config("dataset string value exceeds 128 chars".into())),
        toml::Value::Integer(integer) => Ok(QueryValue::Integer(*integer)),
        toml::Value::Boolean(boolean) => Ok(QueryValue::Boolean(*boolean)),
        _ => Err(CliError::Config(
            "dataset values must be strings, integers or booleans".into(),
        )),
    }
}

fn build_records(datasets: &[DatasetSection]) -> Result<RecordsAdapter, CliError> {
    let mut adapter = RecordsAdapter::new();
    for dataset in datasets {
        let id = ResourceId::new(&dataset.id)
            .map_err(|error| CliError::Config(format!("invalid dataset id: {error}")))?;
        let mut records = Vec::with_capacity(dataset.rows.len());
        for row in &dataset.rows {
            let mut record = Record::new();
            for (field, value) in row {
                record.insert(field.clone(), record_value(value)?);
            }
            records.push(record);
        }
        adapter = adapter
            .with_dataset(id, records)
            .map_err(|error| CliError::Config(error.to_string()))?;
    }
    Ok(adapter)
}

fn build_adapters(loaded: &LoadedConfig) -> Result<Vec<Arc<dyn EffectAdapter>>, CliError> {
    let tools = &loaded.config.tools;
    let mut adapters: Vec<Arc<dyn EffectAdapter>> = Vec::new();
    if !tools.documents.is_empty() {
        let root = tools
            .documents_root
            .as_deref()
            .ok_or_else(|| CliError::Config("tools.documents_root is required".into()))?;
        let adapter = DocumentAdapter::new(loaded.path(root), mapping_entries(&tools.documents)?)
            .map_err(|error| CliError::Adapter(format!("documents adapter: {error}")))?;
        adapters.push(Arc::new(adapter));
    }
    if !tools.artifacts.is_empty() {
        let root = tools
            .workspace_root
            .as_deref()
            .ok_or_else(|| CliError::Config("tools.workspace_root is required".into()))?;
        let root = loaded.path(root);
        ensure_dir(&root, "workspace root")?;
        let adapter = WorkspaceAdapter::new(root, mapping_entries(&tools.artifacts)?)
            .map_err(|error| CliError::Adapter(format!("workspace adapter: {error}")))?;
        adapters.push(Arc::new(adapter));
    }
    if !tools.inboxes.is_empty() {
        let root = tools
            .inbox_root
            .as_deref()
            .ok_or_else(|| CliError::Config("tools.inbox_root is required".into()))?;
        let root = loaded.path(root);
        ensure_dir(&root, "inbox root")?;
        let adapter = InboxAdapter::new(
            root,
            mapping_entries(&tools.inboxes)?,
            tools.recipients.iter().cloned(),
        )
        .map_err(|error| CliError::Adapter(format!("inbox adapter: {error}")))?;
        adapters.push(Arc::new(adapter));
    }
    if !tools.datasets.is_empty() {
        let adapter = build_records(&tools.datasets)?;
        adapters.push(Arc::new(adapter));
    }
    if !tools.accounts.is_empty() {
        let adapter = TransferAdapter::new(
            tools
                .accounts
                .iter()
                .map(|account| (account.account.clone(), account.balance)),
            tools.allowed_currencies.iter().cloned(),
        )
        .map_err(|error| CliError::Adapter(format!("ledger adapter: {error}")))?;
        adapters.push(Arc::new(adapter));
    }
    Ok(adapters)
}

fn build_model(route: &ModelRouteSection) -> Result<Arc<dyn ModelAdapter>, CliError> {
    match route.kind.as_str() {
        "fixture" => {
            if let Some(reply) = &route.fixture_reply {
                // Repeat the scripted reply: a single-step script would be
                // consumed after the first request and fall back to a neutral
                // reply, which is surprising for a deterministic demo/eval
                // model.
                Ok(Arc::new(FixtureAdapter::with_fixed_reply(
                    route.id.clone(),
                    route.upstream_model.clone(),
                    reply.clone(),
                )))
            } else {
                Ok(Arc::new(FixtureAdapter::new(
                    route.id.clone(),
                    route.upstream_model.clone(),
                )))
            }
        }
        "openai" => {
            let base_url = route
                .base_url
                .as_deref()
                .ok_or_else(|| CliError::Config("openai route requires base_url".into()))?;
            let mut config =
                AdapterConfig::remote(route.id.clone(), route.upstream_model.clone(), base_url)
                    .map_err(|error| CliError::Adapter(error.to_string()))?;
            if let Some(env) = &route.api_key_env {
                let key =
                    ApiKey::from_env(env).map_err(|error| CliError::Adapter(error.to_string()))?;
                config = config.with_api_key(key);
            }
            Ok(Arc::new(
                OpenAiCompatibleAdapter::remote(config)
                    .map_err(|error| CliError::Adapter(error.to_string()))?,
            ))
        }
        "anthropic" => {
            let base_url = route
                .base_url
                .as_deref()
                .ok_or_else(|| CliError::Config("anthropic route requires base_url".into()))?;
            let mut config =
                AdapterConfig::remote(route.id.clone(), route.upstream_model.clone(), base_url)
                    .map_err(|error| CliError::Adapter(error.to_string()))?;
            if let Some(env) = &route.api_key_env {
                let key =
                    ApiKey::from_env(env).map_err(|error| CliError::Adapter(error.to_string()))?;
                config = config.with_api_key(key);
            }
            Ok(Arc::new(
                AnthropicAdapter::remote(config)
                    .map_err(|error| CliError::Adapter(error.to_string()))?,
            ))
        }
        "llama_local" => {
            let base_url = route
                .base_url
                .as_deref()
                .ok_or_else(|| CliError::Config("llama_local route requires base_url".into()))?;
            let config = AdapterConfig::local_loopback(
                route.id.clone(),
                route.upstream_model.clone(),
                base_url,
            )
            .map_err(|error| CliError::Adapter(error.to_string()))?;
            Ok(Arc::new(
                OpenAiCompatibleAdapter::llama_cpp_local(config)
                    .map_err(|error| CliError::Adapter(error.to_string()))?,
            ))
        }
        other => Err(CliError::Config(format!(
            "unknown model route kind '{other}'"
        ))),
    }
}

fn build_gateway_config(
    loaded: &LoadedConfig,
) -> Result<(GatewayConfig, Option<Arc<dyn ContentGuard>>), CliError> {
    let gateway = &loaded.config.gateway;
    let profile = match gateway.profile.as_str() {
        "strict" => GuardProfile::Strict,
        "assistant" => GuardProfile::Assistant,
        other => return Err(CliError::Config(format!("unknown profile '{other}'"))),
    };
    let admin_token = AdminToken::from_string(read_secret(
        &loaded.path(&loaded.config.secrets.admin_token_file),
        "admin token",
    )?)
    .map_err(|error| CliError::Config(format!("invalid admin token: {error}")))?;
    let admin_principal = PrincipalId::new(&gateway.admin_principal)
        .map_err(|error| CliError::Config(format!("invalid admin principal: {error}")))?;
    let mut config = GatewayConfig {
        public_bind: gateway
            .public_bind
            .parse()
            .map_err(|_| CliError::Config("invalid public bind".into()))?,
        admin_bind: gateway
            .admin_bind
            .parse()
            .map_err(|_| CliError::Config("invalid admin bind".into()))?,
        max_request_bytes: gateway.max_request_bytes,
        model_call_timeout: Duration::from_secs(gateway.model_call_timeout_secs),
        allow_non_loopback_bind: gateway.allow_non_loopback_bind,
        profile,
        ..GatewayConfig::default()
    }
    .with_admin(admin_token, admin_principal);
    for label in &loaded.config.resources {
        let resource = ResourceId::new(&label.id)
            .map_err(|error| CliError::Config(format!("invalid resource id: {error}")))?;
        let data_label = DataLabel::new(
            parse_confidentiality(&label.confidentiality)?,
            parse_integrity(&label.integrity)?,
        );
        config = config.with_resource_label(resource, data_label);
    }
    for grant in &loaded.config.release_grants {
        let tenant = TenantId::new(&grant.tenant)
            .map_err(|error| CliError::Config(format!("invalid grant tenant: {error}")))?;
        config = config.with_release_grant(ReleaseGrant {
            tenant,
            adapter_id: grant.adapter_id.clone(),
            max_confidentiality: parse_confidentiality(&grant.max_confidentiality)?,
        });
    }
    let guard: Option<Arc<dyn ContentGuard>> = if profile == GuardProfile::Assistant {
        let section = loaded.config.guard.as_ref().ok_or_else(|| {
            CliError::Config("profile assistant requires [guard] endpoint".into())
        })?;
        if section.timeout_secs == 0 {
            return Err(CliError::Config(
                "guard.timeout_secs must be positive".into(),
            ));
        }
        let client = GuardClient::new(
            "granite-guardian-3.1-2b",
            GuardEndpointConfig {
                base_url: section.endpoint.clone(),
                timeout: Duration::from_secs(section.timeout_secs),
            },
        )
        .map_err(|error| CliError::Config(format!("guard configuration: {error}")))?;
        Some(Arc::new(client))
    } else {
        None
    };
    Ok((config, guard))
}

fn build_broker(loaded: &LoadedConfig) -> Result<(Broker, TokenStore), CliError> {
    let policy = ValidatedPolicy::load_path(loaded.path(&loaded.config.broker.policy))
        .map_err(|error| CliError::Policy(error.to_string()))?;
    let database = loaded.path(&loaded.config.broker.database);
    if let Some(parent) = database.parent() {
        ensure_dir(parent, "database directory")?;
    }
    let store =
        Arc::new(Store::open(&database).map_err(|error| CliError::Broker(error.to_string()))?);
    let approval_key = AdminKey::from_hex(&read_secret(
        &loaded.path(&loaded.config.secrets.approval_key_file),
        "approval key",
    )?)
    .map_err(|_| {
        CliError::Config("approval key file must contain 64 lowercase hex chars".into())
    })?;
    let adapters = build_adapters(loaded)?;
    let broker_config = BrokerConfig {
        approval_ttl_secs: loaded.config.broker.approval_ttl_secs,
        adapter_timeout: Duration::from_secs(loaded.config.broker.adapter_timeout_secs),
        ..BrokerConfig::default()
    };
    let broker = Broker::new(store, policy, approval_key, adapters, broker_config)
        .map_err(|error| CliError::Broker(error.to_string()))?;

    let tokens = TokenStore::new();
    if let Some(bootstrap) = &loaded.config.bootstrap {
        let tenant = TenantId::new(&bootstrap.tenant)
            .map_err(|error| CliError::Config(format!("invalid bootstrap tenant: {error}")))?;
        let principal = PrincipalId::new(&bootstrap.principal)
            .map_err(|error| CliError::Config(format!("invalid bootstrap principal: {error}")))?;
        let raw = read_secret(
            &loaded.path(&bootstrap.api_token_file),
            "bootstrap API token",
        )?;
        let scopes = bootstrap
            .scopes
            .iter()
            .map(|value| scope(value))
            .collect::<Result<Vec<_>, _>>()?;
        if scopes.is_empty() {
            return Err(CliError::Config(
                "bootstrap.scopes must contain at least one scope".into(),
            ));
        }
        tokens
            .import_with_trust(&raw, tenant, principal, scopes, bootstrap.trusted_control)
            .map_err(|_| CliError::Config("bootstrap API token is invalid".into()))?;
    }
    Ok((broker, tokens))
}

/// Run `axiom serve`.
///
/// # Errors
///
/// Returns [`CliError`] if configuration, policy, storage, adapters or the
/// gateway cannot be initialized; start-up is fail-closed.
pub async fn run(config_path: PathBuf, ready_file: Option<PathBuf>) -> Result<(), CliError> {
    let loaded = LoadedConfig::load(&config_path)?;
    let (broker, tokens) = build_broker(&loaded)?;
    let policy_snapshot = broker
        .policy_snapshot()
        .map_err(|error| CliError::Broker(error.to_string()))?;
    let mut models = Vec::new();
    for route in &loaded.config.models.routes {
        models.push(build_model(route)?);
    }
    let router =
        ModelRouter::new(models).map_err(|_| CliError::Gateway("model router invalid".into()))?;
    let (gateway_config, guard) = build_gateway_config(&loaded)?;
    let profile = match gateway_config.profile {
        GuardProfile::Strict => "strict",
        GuardProfile::Assistant => "assistant",
    };
    let gateway = Gateway::new(broker.clone(), router, tokens, gateway_config, guard)
        .map_err(|error| CliError::Gateway(error.to_string()))?;
    let (public_listener, admin_listener, addrs) = gateway
        .bind()
        .await
        .map_err(|error| CliError::Gateway(error.to_string()))?;
    let report = ReadyReport {
        public_url: format!("http://{}", addrs.public),
        admin_url: format!("http://{}", addrs.admin),
        policy_version: policy_snapshot.version.to_string(),
        policy_digest: policy_snapshot.digest.to_hex(),
        profile: profile.to_string(),
        pid: std::process::id(),
    };
    let ready_json = serde_json::to_string(&report)
        .map_err(|error| CliError::Gateway(format!("cannot encode ready report: {error}")))?;
    if let Some(path) = &ready_file {
        if let Some(parent) = path.parent() {
            ensure_dir(parent, "ready-file directory")?;
        }
        std::fs::write(path, format!("{ready_json}\n"))
            .map_err(|error| CliError::Io(format!("cannot write ready file: {error}")))?;
    }
    println!("{ready_json}");
    tracing::info!(
        public = %report.public_url,
        admin = %report.admin_url,
        policy_version = %report.policy_version,
        profile = %report.profile,
        "axiom gateway ready"
    );

    let shutdown_broker = broker.clone();
    let result = tokio::select! {
        result = gateway.serve_on(public_listener, admin_listener) => {
            result.map_err(|error| CliError::Gateway(error.to_string()))
        }
        _ = tokio::signal::ctrl_c() => {
            tracing::info!("shutdown requested; acknowledging emergency stop");
            let _ = shutdown_broker.emergency_stop(Timestamp::now_utc());
            Ok(())
        }
    };
    if let Some(path) = &ready_file {
        let _ = std::fs::remove_file(path);
    }
    result
}

/// Format a timestamp for logs (UTC RFC3339).
#[must_use]
pub fn now_rfc3339() -> String {
    OffsetDateTime::now_utc().to_string()
}
