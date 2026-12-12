//! Implementation of the non-serving CLI commands.

use std::io::Write as _;
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{Value, json};

use crate::client::admin_client;
use crate::config::{
    AccountSection, AxiomConfig, BootstrapSection, BrokerSection, DatasetSection, GatewaySection,
    GuardSection, LoadedConfig, MappingSection, ModelRouteSection, ModelsSection,
    ReleaseGrantSection, ResourceLabelSection, SecretsSection, ToolsSection,
};
use crate::error::CliError;

fn random_hex(bytes: usize) -> Result<String, CliError> {
    let mut buffer = vec![0u8; bytes];
    getrandom::fill(&mut buffer)
        .map_err(|_| CliError::Io("OS randomness unavailable".to_string()))?;
    Ok(hex::encode(buffer))
}

fn write_secret(path: &Path, value: &str) -> Result<(), CliError> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|error| {
            CliError::Io(format!("cannot create {}: {error}", parent.display()))
        })?;
    }
    let mut file = std::fs::File::create(path)
        .map_err(|error| CliError::Io(format!("cannot write {}: {error}", path.display())))?;
    file.write_all(value.as_bytes())
        .and_then(|()| file.write_all(b"\n"))
        .and_then(|()| file.sync_all())
        .map_err(|error| CliError::Io(format!("cannot write {}: {error}", path.display())))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))
            .map_err(|error| CliError::Io(format!("cannot set permissions: {error}")))?;
    }
    Ok(())
}

fn read_secret_trimmed(path: &Path) -> Result<String, CliError> {
    let text = std::fs::read_to_string(path)
        .map_err(|error| CliError::Io(format!("cannot read {}: {error}", path.display())))?;
    Ok(text.trim().to_string())
}

fn is_hex64(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

/// Options for `axiom init`.
#[derive(Debug, Clone)]
pub struct InitOptions {
    /// Configuration file to create.
    pub config_path: PathBuf,
    /// Overwrite existing files.
    pub force: bool,
    /// Policy path stored in the config.
    pub policy: Option<String>,
    /// Communication profile.
    pub profile: String,
    /// Optional public bind.
    pub public_bind: Option<String>,
    /// Optional admin bind.
    pub admin_bind: Option<String>,
    /// Bootstrap token tenant.
    pub tenant: String,
    /// Bootstrap token principal.
    pub principal: String,
    /// Synthetic document fixture directory.
    pub fixtures_dir: Option<PathBuf>,
}

/// Generate a complete starter configuration + secret files.
///
/// # Errors
///
/// Returns [`CliError`] if files already exist (without force) or cannot be
/// written.
pub fn init(options: InitOptions) -> Result<Value, CliError> {
    let InitOptions {
        config_path,
        force,
        policy,
        profile,
        public_bind,
        admin_bind,
        tenant,
        principal,
        fixtures_dir,
    } = options;
    let config_path = config_path.as_path();
    let profile = profile.as_str();
    if config_path.exists() && !force {
        return Err(CliError::Config(format!(
            "{} already exists (use --force to overwrite)",
            config_path.display()
        )));
    }
    let base = config_path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .map_or_else(|| PathBuf::from("."), Path::to_path_buf);
    let documents_root = if let Some(fixtures) = fixtures_dir {
        fixtures
            .canonicalize()
            .map_err(|error| CliError::Config(format!("fixtures directory invalid: {error}")))?
    } else {
        let candidate = base.join("fixtures/documents");
        if candidate.is_dir() {
            candidate
        } else {
            return Err(CliError::Config(
                "fixtures/documents not found; pass --fixtures-dir <repo>/fixtures/documents"
                    .to_string(),
            ));
        }
    };
    let policy = policy.unwrap_or_else(|| "policies/lab.toml".to_string());
    let guard = if profile == "assistant" {
        Some(GuardSection {
            endpoint: "http://127.0.0.1:9000".to_string(),
            timeout_secs: 60,
        })
    } else {
        None
    };
    let config = AxiomConfig {
        gateway: GatewaySection {
            public_bind: public_bind.unwrap_or_else(|| "127.0.0.1:8787".to_string()),
            admin_bind: admin_bind.unwrap_or_else(|| "127.0.0.1:8790".to_string()),
            profile: profile.to_string(),
            ..GatewaySection::default()
        },
        broker: BrokerSection {
            policy,
            ..BrokerSection::default()
        },
        secrets: SecretsSection::default(),
        guard,
        models: ModelsSection {
            routes: vec![ModelRouteSection {
                id: "fixture".to_string(),
                kind: "fixture".to_string(),
                upstream_model: "fixture-model".to_string(),
                base_url: None,
                api_key_env: None,
                fixture_reply: Some(r#"{"category":"info","code":"OK_1"}"#.to_string()),
            }],
        },
        tools: ToolsSection {
            documents_root: Some(documents_root.display().to_string()),
            workspace_root: Some(base.join(".axiom/workspace").display().to_string()),
            inbox_root: Some(base.join(".axiom/inbox").display().to_string()),
            documents: vec![
                mapping("doc:quarterly-report", "quarterly-report.txt"),
                mapping("doc:public-notice", "public-notice.txt"),
            ],
            artifacts: vec![mapping("artifact:summary", "summary.md")],
            inboxes: vec![mapping("inbox:team", "team.jsonl")],
            recipients: vec!["bob".to_string(), "carol".to_string()],
            accounts: vec![
                AccountSection {
                    account: "acct-alice-checking".to_string(),
                    balance: 100_000,
                },
                AccountSection {
                    account: "acct-bob-savings".to_string(),
                    balance: 0,
                },
            ],
            allowed_currencies: vec!["USD".to_string()],
            datasets: vec![DatasetSection {
                id: "dataset:sales".to_string(),
                rows: vec![
                    [
                        (
                            "region".to_string(),
                            toml::Value::String("north".to_string()),
                        ),
                        ("amount".to_string(), toml::Value::Integer(100)),
                    ]
                    .into_iter()
                    .collect(),
                    [
                        (
                            "region".to_string(),
                            toml::Value::String("south".to_string()),
                        ),
                        ("amount".to_string(), toml::Value::Integer(250)),
                    ]
                    .into_iter()
                    .collect(),
                ],
            }],
        },
        resources: vec![
            resource("doc:quarterly-report", "internal"),
            resource("doc:public-notice", "public"),
            resource("artifact:summary", "internal"),
            resource("inbox:team", "internal"),
            resource("acct-alice-checking", "internal"),
            resource("dataset:sales", "internal"),
        ],
        release_grants: Vec::<ReleaseGrantSection>::new(),
        bootstrap: Some(BootstrapSection {
            tenant: tenant.to_string(),
            principal: principal.to_string(),
            scopes: vec![
                "chat".to_string(),
                "actions".to_string(),
                "audit".to_string(),
            ],
            api_token_file: ".axiom/api.token".to_string(),
            trusted_control: false,
        }),
    };
    let secrets_dir = base.join(".axiom");
    std::fs::create_dir_all(&secrets_dir)
        .map_err(|error| CliError::Io(format!("cannot create secrets dir: {error}")))?;
    let admin_token_file = base.join(".axiom/admin.token");
    let approval_key_file = base.join(".axiom/approval.key");
    let api_token_file = base.join(".axiom/api.token");
    write_secret(&admin_token_file, &random_hex(32)?)?;
    write_secret(&approval_key_file, &random_hex(32)?)?;
    write_secret(&api_token_file, &random_hex(32)?)?;
    let text = toml::to_string_pretty(&config)
        .map_err(|error| CliError::Config(format!("cannot encode config: {error}")))?;
    if let Some(parent) = config_path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent).map_err(|error| {
            CliError::Io(format!("cannot create {}: {error}", parent.display()))
        })?;
    }
    std::fs::write(config_path, text)
        .map_err(|error| CliError::Io(format!("cannot write config: {error}")))?;
    Ok(json!({
        "status": "initialized",
        "config": config_path.display().to_string(),
        "admin_token_file": admin_token_file.display().to_string(),
        "approval_key_file": approval_key_file.display().to_string(),
        "api_token_file": api_token_file.display().to_string(),
        "profile": profile,
        "next": format!("axiom serve --config {}", config_path.display()),
    }))
}

fn mapping(resource: &str, file: &str) -> MappingSection {
    MappingSection {
        resource: resource.to_string(),
        file: file.to_string(),
    }
}

fn resource(id: &str, confidentiality: &str) -> ResourceLabelSection {
    ResourceLabelSection {
        id: id.to_string(),
        confidentiality: confidentiality.to_string(),
        integrity: "trusted".to_string(),
    }
}

/// Validate a policy file and print its version/digest.
///
/// # Errors
///
/// Returns [`CliError::Policy`] when invalid.
pub fn policy_validate(path: &Path) -> Result<Value, CliError> {
    let policy = axiom_policy::ValidatedPolicy::load_path(path)
        .map_err(|error| CliError::Policy(error.to_string()))?;
    let snapshot = policy.snapshot();
    Ok(json!({
        "status": "valid",
        "path": path.display().to_string(),
        "policy_version": snapshot.version.to_string(),
        "policy_digest": snapshot.digest.to_hex(),
        "grants": policy.grants().len(),
    }))
}

/// Fetch admin status (and optional public health).
///
/// # Errors
///
/// Returns [`CliError`] on connectivity/service failure.
pub async fn status(
    admin_url: Option<String>,
    admin_token_file: Option<PathBuf>,
    public_url: Option<String>,
) -> Result<Value, CliError> {
    let admin = admin_client(admin_url, admin_token_file)?;
    let broker = admin.get("/admin/status").await?;
    let health = if let Some(url) = public_url {
        let client = crate::client::ApiClient::new(&url, None)?;
        Some(client.get("/healthz").await?)
    } else {
        None
    };
    Ok(json!({ "admin": broker, "health": health }))
}

async fn admin_post(
    admin_url: Option<String>,
    admin_token_file: Option<PathBuf>,
    path: &str,
    body: Option<Value>,
) -> Result<Value, CliError> {
    let admin = admin_client(admin_url, admin_token_file)?;
    admin.post(path, body).await
}

/// Approve a pending request.
///
/// # Errors
///
/// Returns [`CliError`] on connectivity/service failure or invalid id.
pub async fn approve(
    admin_url: Option<String>,
    admin_token_file: Option<PathBuf>,
    request_id: &str,
) -> Result<Value, CliError> {
    validate_hex_id(request_id, 64, "approval request id")?;
    admin_post(
        admin_url,
        admin_token_file,
        &format!("/admin/approvals/{request_id}/approve"),
        None,
    )
    .await
}

/// Reject a pending request.
///
/// # Errors
///
/// Returns [`CliError`] on connectivity/service failure or invalid id.
pub async fn reject(
    admin_url: Option<String>,
    admin_token_file: Option<PathBuf>,
    request_id: &str,
) -> Result<Value, CliError> {
    validate_hex_id(request_id, 64, "approval request id")?;
    admin_post(
        admin_url,
        admin_token_file,
        &format!("/admin/approvals/{request_id}/reject"),
        None,
    )
    .await
}

/// Revoke a session.
///
/// # Errors
///
/// Returns [`CliError`] on connectivity/service failure or invalid id.
pub async fn revoke(
    admin_url: Option<String>,
    admin_token_file: Option<PathBuf>,
    session_id: &str,
) -> Result<Value, CliError> {
    validate_hex_id(session_id, 32, "session id")?;
    admin_post(
        admin_url,
        admin_token_file,
        &format!("/admin/sessions/{session_id}/revoke"),
        None,
    )
    .await
}

/// Emergency stop (requires explicit `--yes`).
///
/// # Errors
///
/// Returns [`CliError::Arguments`] without `--yes`; otherwise service errors.
pub async fn stop(
    admin_url: Option<String>,
    admin_token_file: Option<PathBuf>,
    confirmed: bool,
) -> Result<Value, CliError> {
    if !confirmed {
        return Err(CliError::Arguments(
            "emergency stop requires --yes (it durably disables new effects)".to_string(),
        ));
    }
    admin_post(admin_url, admin_token_file, "/admin/stop", None).await
}

/// Issue a scoped API token (raw token is printed exactly once).
///
/// # Errors
///
/// Returns [`CliError`] on connectivity/service failure or invalid scope.
pub async fn issue_token(
    admin_url: Option<String>,
    admin_token_file: Option<PathBuf>,
    tenant: &str,
    principal: &str,
    scopes: &[String],
    trusted_control: bool,
) -> Result<Value, CliError> {
    if scopes.is_empty() {
        return Err(CliError::Arguments(
            "at least one --scope is required".to_string(),
        ));
    }
    for scope in scopes {
        if !matches!(scope.as_str(), "chat" | "actions" | "audit") {
            return Err(CliError::Arguments(format!("unknown scope '{scope}'")));
        }
    }
    admin_post(
        admin_url,
        admin_token_file,
        "/admin/tokens",
        Some(json!({
            "tenant": tenant,
            "principal": principal,
            "scopes": scopes,
            "trusted_control": trusted_control,
        })),
    )
    .await
}

fn validate_hex_id(value: &str, length: usize, kind: &str) -> Result<(), CliError> {
    if value.len() != length
        || !value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    {
        return Err(CliError::Arguments(format!("{kind} is invalid")));
    }
    Ok(())
}

/// Run the repository verification script (trusted local command).
///
/// # Errors
///
/// Returns [`CliError::Verify`] with the script's exit code.
pub fn verify(quick: bool) -> Result<Value, CliError> {
    let script = if cfg!(windows) {
        PathBuf::from("scripts/verify.ps1")
    } else {
        PathBuf::from("scripts/verify.sh")
    };
    if !script.is_file() {
        return Err(CliError::Config(format!(
            "verification script not found: {}",
            script.display()
        )));
    }
    let status = if cfg!(windows) {
        let mut command = std::process::Command::new("powershell.exe");
        command.args([
            "-NoProfile",
            "-ExecutionPolicy",
            "Bypass",
            "-File",
            script.to_string_lossy().as_ref(),
        ]);
        if quick {
            command.arg("-Quick");
        }
        command
            .status()
            .map_err(|error| CliError::Io(format!("cannot start verification: {error}")))?
    } else {
        let mut command = std::process::Command::new("bash");
        command.arg(&script);
        if quick {
            command.arg("--quick");
        }
        command
            .status()
            .map_err(|error| CliError::Io(format!("cannot start verification: {error}")))?
    };
    let code = status.code().unwrap_or(1);
    if code == 0 {
        Ok(json!({ "status": "PASS", "exit_code": 0 }))
    } else {
        Err(CliError::Verify(code))
    }
}

/// Local readiness checks.
///
/// # Errors
///
/// Returns [`CliError::Config`] only when the config itself cannot be parsed
/// (a doctor report is returned for later failures).
pub fn doctor(config_path: &Path) -> Result<Value, CliError> {
    let loaded = match LoadedConfig::load(config_path) {
        Ok(loaded) => loaded,
        Err(error) => {
            return Ok(json!({
                "status": "FAIL",
                "checks": [{ "name": "config", "status": "FAIL", "detail": error.to_string() }],
            }));
        }
    };
    let mut checks: Vec<Value> = Vec::new();
    let mut has_fail = false;
    checks.push(
        json!({ "name": "config", "status": "PASS", "detail": config_path.display().to_string() }),
    );

    let policy_path = loaded.path(&loaded.config.broker.policy);
    match axiom_policy::ValidatedPolicy::load_path(&policy_path) {
        Ok(policy) => {
            let snapshot = policy.snapshot();
            checks.push(json!({
                "name": "policy",
                "status": "PASS",
                "detail": format!("version {} digest {}", snapshot.version, snapshot.digest.to_hex()),
            }));
        }
        Err(error) => {
            has_fail = true;
            checks.push(json!({ "name": "policy", "status": "FAIL", "detail": error.to_string() }));
        }
    }

    let admin_token = read_secret_trimmed(&loaded.path(&loaded.config.secrets.admin_token_file));
    let approval_key = read_secret_trimmed(&loaded.path(&loaded.config.secrets.approval_key_file));
    match (&admin_token, &approval_key) {
        (Ok(token), Ok(key)) if !token.is_empty() && is_hex64(key) => {
            checks.push(json!({ "name": "secrets", "status": "PASS", "detail": "admin token and approval key present" }));
        }
        _ => {
            has_fail = true;
            checks.push(json!({ "name": "secrets", "status": "FAIL", "detail": "missing/invalid admin token or approval key file" }));
        }
    }

    if let Some(bootstrap) = &loaded.config.bootstrap {
        let token = read_secret_trimmed(&loaded.path(&bootstrap.api_token_file));
        let ok = token.map(|token| is_hex64(&token)).unwrap_or(false);
        if !ok {
            has_fail = true;
        }
        checks.push(json!({
            "name": "bootstrap_token",
            "status": if ok { "PASS" } else { "FAIL" },
            "detail": if ok { "bootstrap API token present" } else { "bootstrap API token missing/invalid" },
        }));
    }

    let route_count = loaded.config.models.routes.len();
    checks.push(json!({
        "name": "models",
        "status": if route_count == 0 { "BLOCKED" } else { "PASS" },
        "detail": format!("{route_count} configured model route(s)"),
    }));

    if let Some(guard) = &loaded.config.guard {
        let reachable = guard
            .endpoint
            .strip_prefix("http://")
            .and_then(|rest| rest.split('/').next())
            .and_then(|authority| authority.parse::<SocketAddr>().ok())
            .map(|addr| TcpStream::connect_timeout(&addr, Duration::from_millis(500)).is_ok())
            .unwrap_or(false);
        checks.push(json!({
            "name": "guard",
            "status": if reachable { "PASS" } else { "BLOCKED" },
            "detail": if reachable { "guard endpoint reachable" } else { "guard endpoint not reachable (start guard/server.py)" },
        }));
    } else if loaded.config.gateway.profile == "strict" {
        checks.push(json!({ "name": "guard", "status": "PASS", "detail": "not required in strict profile" }));
    }

    let platform_blocked = !cfg!(target_os = "linux");
    checks.push(json!({
        "name": "os_isolation",
        "status": if platform_blocked { "BLOCKED" } else { "UNVERIFIED" },
        "detail": if platform_blocked { "rootless Podman reference runtime requires Linux" } else { "run scripts/os_isolation_test.sh with pinned image/seccomp profile" },
    }));

    let overall = if has_fail {
        "FAIL"
    } else if checks
        .iter()
        .any(|check| check.get("status").and_then(Value::as_str) == Some("BLOCKED"))
    {
        "BLOCKED"
    } else {
        "PASS"
    };
    Ok(json!({ "status": overall, "config": config_path.display().to_string(), "checks": checks }))
}

/// Print human-readable JSON (pretty) or machine-readable (compact).
///
/// # Errors
///
/// Returns [`CliError`] if serialization fails (should not happen).
pub fn print_json(value: &Value, pretty: bool) -> Result<(), CliError> {
    let text = if pretty {
        serde_json::to_string_pretty(value)
    } else {
        serde_json::to_string(value)
    }
    .map_err(|error| CliError::Config(format!("cannot encode JSON output: {error}")))?;
    println!("{text}");
    Ok(())
}
