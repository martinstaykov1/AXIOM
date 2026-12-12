//! AXIOM command-line interface.
//!
//! Trusted local administrative tooling: configuration bootstrap, gateway
//! serving, readiness checks, policy validation, admin operations over the
//! protected admin plane, verification and benchmarks. It never prints provider
//! credentials, capability ids or API tokens except for the explicit
//! `token issue` output (shown once to the operator).

#![forbid(unsafe_code)]
// All modules are internal to the binary; `pub` only expresses crate-wide
// visibility for readability.
#![allow(unreachable_pub)]

mod benchmark;
mod client;
mod commands;
mod config;
mod error;
mod serve;

use std::path::PathBuf;

use clap::{Args, Parser, Subcommand};
use serde_json::{Value, json};
use tracing_subscriber::EnvFilter;

use crate::error::CliError;

/// AXIOM safety runtime CLI.
#[derive(Debug, Parser)]
#[command(
    name = "axiom",
    version,
    about = "AXIOM model-independent AI safety runtime"
)]
struct Cli {
    /// Emit one compact JSON line instead of pretty JSON.
    #[arg(long, global = true)]
    json: bool,
    /// Subcommand.
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Create a starter configuration and local secret files.
    Init(InitArgs),
    /// Serve the public and administrative gateway planes.
    Serve(ServeArgs),
    /// Run local readiness checks.
    Doctor(DoctorArgs),
    /// Validate a versioned policy document.
    Policy(PolicyArgs),
    /// Show gateway/broker status.
    Status(StatusArgs),
    /// Approve a pending action request.
    Approve(IdArgs),
    /// Reject a pending action request.
    Reject(IdArgs),
    /// Revoke an active session.
    Revoke(SessionIdArgs),
    /// Acknowledge an emergency stop (durably disables new effects).
    Stop(StopArgs),
    /// Issue scoped API tokens (admin plane).
    Token(TokenArgs),
    /// Run the repository verification suite.
    Verify(VerifyArgs),
    /// Run deterministic kernel or gateway benchmarks.
    Benchmark(BenchmarkArgs),
}

#[derive(Debug, Args)]
struct InitArgs {
    /// Configuration file to create.
    #[arg(long, default_value = "axiom.toml")]
    config: PathBuf,
    /// Overwrite an existing configuration.
    #[arg(long)]
    force: bool,
    /// Policy path stored in the config.
    #[arg(long)]
    policy: Option<String>,
    /// Communication profile (`strict` or `assistant`).
    #[arg(long, default_value = "strict")]
    profile: String,
    /// Public bind address.
    #[arg(long)]
    public_bind: Option<String>,
    /// Admin bind address.
    #[arg(long)]
    admin_bind: Option<String>,
    /// Tenant for the bootstrap API token.
    #[arg(long, default_value = "acme")]
    tenant: String,
    /// Principal for the bootstrap API token.
    #[arg(long, default_value = "alice")]
    principal: String,
    /// Directory containing the synthetic document fixtures.
    #[arg(long)]
    fixtures_dir: Option<PathBuf>,
}

#[derive(Debug, Args)]
struct ServeArgs {
    /// Configuration file.
    #[arg(long, default_value = "axiom.toml")]
    config: PathBuf,
    /// Write a JSON ready report (actual URLs/pid) to this path.
    #[arg(long)]
    ready_file: Option<PathBuf>,
}

#[derive(Debug, Args)]
struct DoctorArgs {
    /// Configuration file.
    #[arg(long, default_value = "axiom.toml")]
    config: PathBuf,
}

#[derive(Debug, Args)]
struct PolicyArgs {
    /// `validate` subcommand.
    #[command(subcommand)]
    command: PolicyCommand,
}

#[derive(Debug, Subcommand)]
enum PolicyCommand {
    /// Validate a policy document and print version/digest.
    Validate {
        /// Policy file.
        #[arg(long, default_value = "policies/lab.toml")]
        path: PathBuf,
    },
}

#[derive(Debug, Args)]
struct StatusArgs {
    /// Admin base URL (default http://127.0.0.1:8790).
    #[arg(long)]
    admin_url: Option<String>,
    /// Admin token file (default .axiom/admin.token).
    #[arg(long)]
    admin_token_file: Option<PathBuf>,
    /// Also probe this public base URL's `/healthz`.
    #[arg(long)]
    public_url: Option<String>,
}

#[derive(Debug, Args)]
struct IdArgs {
    /// Approval request id (64 hex chars).
    request_id: String,
    /// Admin base URL.
    #[arg(long)]
    admin_url: Option<String>,
    /// Admin token file.
    #[arg(long)]
    admin_token_file: Option<PathBuf>,
}

#[derive(Debug, Args)]
struct SessionIdArgs {
    /// Session id (32 hex chars).
    session_id: String,
    /// Admin base URL.
    #[arg(long)]
    admin_url: Option<String>,
    /// Admin token file.
    #[arg(long)]
    admin_token_file: Option<PathBuf>,
}

#[derive(Debug, Args)]
struct StopArgs {
    /// Confirm the emergency stop.
    #[arg(long)]
    yes: bool,
    /// Admin base URL.
    #[arg(long)]
    admin_url: Option<String>,
    /// Admin token file.
    #[arg(long)]
    admin_token_file: Option<PathBuf>,
}

#[derive(Debug, Args)]
struct TokenArgs {
    /// `issue` subcommand.
    #[command(subcommand)]
    command: TokenCommand,
}

#[derive(Debug, Subcommand)]
enum TokenCommand {
    /// Issue a scoped API token; the raw token is printed exactly once.
    Issue {
        /// Tenant.
        #[arg(long, default_value = "acme")]
        tenant: String,
        /// Principal.
        #[arg(long, default_value = "alice")]
        principal: String,
        /// Scope (`chat`, `actions`, `audit`); repeatable.
        #[arg(long = "scope")]
        scopes: Vec<String>,
        /// Explicitly treat proposals from this token as a trusted-control
        /// channel (default false = untrusted model-originated control).
        /// Only enable when the platform guarantees the channel is not
        /// influenced by untrusted model/tool content; the decision is audited.
        #[arg(long)]
        trusted_control: bool,
        /// Admin base URL.
        #[arg(long)]
        admin_url: Option<String>,
        /// Admin token file.
        #[arg(long)]
        admin_token_file: Option<PathBuf>,
    },
}

#[derive(Debug, Args)]
struct VerifyArgs {
    /// Fast loop (fmt, clippy, tests only).
    #[arg(long)]
    quick: bool,
}

#[derive(Debug, Args)]
struct BenchmarkArgs {
    /// `kernel` or `gateway`.
    #[arg(long, default_value = "kernel")]
    mode: String,
    /// Iterations (kernel 1..=10M, gateway 1..=1000).
    #[arg(long, default_value_t = 2000)]
    iterations: u64,
    /// Policy used for kernel mode.
    #[arg(long, default_value = "policies/lab.toml")]
    policy: PathBuf,
    /// Public base URL for gateway mode.
    #[arg(long)]
    public_url: Option<String>,
    /// API token file for gateway mode.
    #[arg(long)]
    api_token_file: Option<PathBuf>,
    /// Model route for gateway chat measurement.
    #[arg(long, default_value = "fixture")]
    model: String,
    /// Write the JSON report to this path.
    #[arg(long)]
    output: Option<PathBuf>,
}

struct Outcome {
    value: Value,
    exit_code: i32,
}

fn init_tracing() {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("warn"));
    let _ = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_target(false)
        .with_writer(std::io::stderr)
        .try_init();
}

#[tokio::main]
async fn main() {
    init_tracing();
    let cli = Cli::parse();
    let pretty = !cli.json;
    match run(cli.command).await {
        Ok(outcome) => {
            if !outcome.value.is_null()
                && let Err(error) = commands::print_json(&outcome.value, pretty)
            {
                eprintln!("axiom: {error}");
                std::process::exit(error.exit_code());
            }
            std::process::exit(outcome.exit_code);
        }
        Err(error) => {
            eprintln!("axiom: {error}");
            std::process::exit(error.exit_code());
        }
    }
}

async fn run(command: Command) -> Result<Outcome, CliError> {
    match command {
        Command::Init(args) => Ok(Outcome {
            value: commands::init(commands::InitOptions {
                config_path: args.config,
                force: args.force,
                policy: args.policy,
                profile: args.profile,
                public_bind: args.public_bind,
                admin_bind: args.admin_bind,
                tenant: args.tenant,
                principal: args.principal,
                fixtures_dir: args.fixtures_dir,
            })?,
            exit_code: 0,
        }),
        Command::Serve(args) => {
            serve::run(args.config, args.ready_file).await?;
            Ok(Outcome {
                value: json!({ "status": "stopped" }),
                exit_code: 0,
            })
        }
        Command::Doctor(args) => {
            let report = commands::doctor(&args.config)?;
            let exit_code = if report.get("status").and_then(Value::as_str) == Some("FAIL") {
                1
            } else {
                0
            };
            Ok(Outcome {
                value: report,
                exit_code,
            })
        }
        Command::Policy(args) => match args.command {
            PolicyCommand::Validate { path } => Ok(Outcome {
                value: commands::policy_validate(&path)?,
                exit_code: 0,
            }),
        },
        Command::Status(args) => Ok(Outcome {
            value: commands::status(args.admin_url, args.admin_token_file, args.public_url).await?,
            exit_code: 0,
        }),
        Command::Approve(args) => Ok(Outcome {
            value: commands::approve(args.admin_url, args.admin_token_file, &args.request_id)
                .await?,
            exit_code: 0,
        }),
        Command::Reject(args) => Ok(Outcome {
            value: commands::reject(args.admin_url, args.admin_token_file, &args.request_id)
                .await?,
            exit_code: 0,
        }),
        Command::Revoke(args) => Ok(Outcome {
            value: commands::revoke(args.admin_url, args.admin_token_file, &args.session_id)
                .await?,
            exit_code: 0,
        }),
        Command::Stop(args) => Ok(Outcome {
            value: commands::stop(args.admin_url, args.admin_token_file, args.yes).await?,
            exit_code: 0,
        }),
        Command::Token(args) => match args.command {
            TokenCommand::Issue {
                tenant,
                principal,
                scopes,
                trusted_control,
                admin_url,
                admin_token_file,
            } => Ok(Outcome {
                value: commands::issue_token(
                    admin_url,
                    admin_token_file,
                    &tenant,
                    &principal,
                    &scopes,
                    trusted_control,
                )
                .await?,
                exit_code: 0,
            }),
        },
        Command::Verify(args) => Ok(Outcome {
            value: commands::verify(args.quick)?,
            exit_code: 0,
        }),
        Command::Benchmark(args) => {
            let value = match args.mode.as_str() {
                "kernel" => serde_json::to_value(benchmark::kernel(&args.policy, args.iterations)?)
                    .map_err(|error| {
                        CliError::Config(format!("cannot encode benchmark: {error}"))
                    })?,
                "gateway" => {
                    let public_url = args.public_url.as_deref().ok_or_else(|| {
                        CliError::Arguments("--public-url is required for gateway mode".to_string())
                    })?;
                    let token_file = args.api_token_file.as_deref().ok_or_else(|| {
                        CliError::Arguments(
                            "--api-token-file is required for gateway mode".to_string(),
                        )
                    })?;
                    serde_json::to_value(
                        benchmark::gateway(public_url, token_file, &args.model, args.iterations)
                            .await?,
                    )
                    .map_err(|error| {
                        CliError::Config(format!("cannot encode benchmark: {error}"))
                    })?
                }
                other => {
                    return Err(CliError::Arguments(format!(
                        "unknown benchmark mode '{other}' (use kernel or gateway)"
                    )));
                }
            };
            if let Some(path) = &args.output {
                let text = serde_json::to_string_pretty(&value).map_err(|error| {
                    CliError::Config(format!("cannot encode benchmark output: {error}"))
                })?;
                if let Some(parent) = path.parent()
                    && !parent.as_os_str().is_empty()
                {
                    std::fs::create_dir_all(parent).map_err(|error| {
                        CliError::Io(format!("cannot create {}: {error}", parent.display()))
                    })?;
                }
                std::fs::write(path, format!("{text}\n")).map_err(|error| {
                    CliError::Io(format!("cannot write {}: {error}", path.display()))
                })?;
            }
            Ok(Outcome {
                value,
                exit_code: 0,
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cli_definition_is_valid() {
        use clap::CommandFactory;
        Cli::command().debug_assert();
    }
}
