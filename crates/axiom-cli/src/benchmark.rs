//! `axiom benchmark`: deterministic kernel microbenchmark and end-to-end
//! gateway latency measurement.
//!
//! Scope is explicit in the output:
//! * **kernel** measures the pure `authorize` deny path (empty capability set)
//!   and reports per-decision latency — no I/O, no model, no clock.
//! * **gateway** measures HTTP round-trip latency against a running gateway
//!   (health, models, typed action proposals, fixture/chat where configured).
//!   It never contacts an external provider and uses the operator's loopback
//!   gateway only.
//!
//! Output is machine-readable JSON; no tokens or payload content are included.

use std::collections::BTreeMap;
use std::time::Instant;

use serde::Serialize;
use serde_json::{Value, json};

use axiom_core::action::{Action, ActionProposal, ReadDocumentAction};
use axiom_core::authz::{AuthState, TrustedContext, authorize};
use axiom_core::ids::{PrincipalId, ResourceId, SessionId, TenantId};
use axiom_core::labels::DataLabel;
use axiom_core::session::{Principal, Session};
use axiom_core::time::Timestamp;
use axiom_policy::ValidatedPolicy;

use crate::client::{ApiClient, normalize_base_url};
use crate::error::CliError;

/// Latency summary (milliseconds for gateway mode, nanoseconds for kernel mode).
#[derive(Debug, Clone, Serialize)]
pub struct LatencySummary {
    /// Measured samples.
    pub samples: usize,
    /// Failed/other outcomes.
    pub errors: usize,
    /// p50.
    pub p50: f64,
    /// p95.
    pub p95: f64,
    /// p99.
    pub p99: f64,
    /// Arithmetic mean.
    pub mean: f64,
}

fn percentile(sorted: &[f64], fraction: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let index = ((sorted.len() as f64 - 1.0) * fraction).round() as usize;
    sorted[index.min(sorted.len() - 1)]
}

fn summarize(mut samples: Vec<f64>, errors: usize) -> LatencySummary {
    samples.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let mean = if samples.is_empty() {
        0.0
    } else {
        samples.iter().sum::<f64>() / samples.len() as f64
    };
    LatencySummary {
        samples: samples.len(),
        errors,
        p50: percentile(&samples, 0.50),
        p95: percentile(&samples, 0.95),
        p99: percentile(&samples, 0.99),
        mean,
    }
}

fn environment() -> Value {
    json!({
        "os": std::env::consts::OS,
        "arch": std::env::consts::ARCH,
        "host": hostname(),
        "timestamp_utc": crate::serve::now_rfc3339(),
    })
}

fn hostname() -> String {
    std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .unwrap_or_else(|_| "unknown".to_string())
}

/// Kernel benchmark report.
#[derive(Debug, Serialize)]
pub struct KernelReport {
    /// Mode name.
    pub mode: &'static str,
    /// Honest scope statement.
    pub scope: &'static str,
    /// Policy path.
    pub policy: String,
    /// Policy version.
    pub policy_version: String,
    /// Total authorization operations measured.
    pub iterations: u64,
    /// Operations per timing batch.
    pub batch_size: u64,
    /// Per-decision latency in nanoseconds (batch-timed).
    pub latency_ns: LatencySummary,
    /// Decision code distribution.
    pub decisions: BTreeMap<String, u64>,
    /// Environment.
    pub environment: Value,
}

/// Run the in-process kernel benchmark.
///
/// # Errors
///
/// Returns [`CliError::Policy`] for an unreadable/invalid policy or
/// [`CliError::Config`] for invalid benchmark parameters.
pub fn kernel(policy_path: &std::path::Path, iterations: u64) -> Result<KernelReport, CliError> {
    if iterations == 0 || iterations > 10_000_000 {
        return Err(CliError::Config(
            "iterations must be in 1..=10000000".to_string(),
        ));
    }
    let policy = ValidatedPolicy::load_path(policy_path)
        .map_err(|error| CliError::Policy(error.to_string()))?;
    let snapshot = policy.snapshot().clone();
    let tenant = TenantId::new("acme").map_err(|_| CliError::Config("tenant invalid".into()))?;
    let principal =
        PrincipalId::new("alice").map_err(|_| CliError::Config("principal invalid".into()))?;
    let now = Timestamp::now_utc();
    let session_id =
        SessionId::random().map_err(|_| CliError::Config("session id unavailable".into()))?;
    let session = Session::new(
        session_id.clone(),
        Principal::new(principal.clone(), tenant.clone()),
        now,
        snapshot.version,
    );
    let document = ResourceId::new("doc:quarterly-report")
        .map_err(|_| CliError::Config("fixture resource id invalid".into()))?;
    let ctx = TrustedContext {
        tenant,
        principal,
        session,
        policy_version: snapshot.version,
        policy_digest: snapshot.digest,
        labels: DataLabel::internal_untrusted(),
        resource_label: Some(DataLabel::new(
            axiom_core::labels::Confidentiality::Internal,
            axiom_core::labels::Integrity::Trusted,
        )),
        control_tainted: true,
        now,
    };
    let proposal = ActionProposal {
        session: session_id,
        action: Action::ReadDocument(ReadDocumentAction { document }),
    };
    let state = AuthState::default();
    // Warm-up.
    for _ in 0..100 {
        std::hint::black_box(authorize(&ctx, &snapshot, &proposal, &state));
    }
    // `Instant` resolution on this host is coarse (about 100 ns), while a single
    // authorization decision is often faster than one tick. Measure batches and
    // divide to obtain a meaningful per-decision latency.
    let batch = iterations.clamp(1, 1000);
    let rounds = (iterations / batch).max(1);
    let mut samples = Vec::with_capacity(usize::try_from(rounds).unwrap_or(0));
    let mut decisions: BTreeMap<String, u64> = BTreeMap::new();
    for _ in 0..rounds {
        let start = Instant::now();
        for _ in 0..batch {
            let decision = authorize(&ctx, &snapshot, &proposal, &state);
            std::hint::black_box(&decision);
            let name = match decision {
                axiom_core::decision::Decision::Allow { .. } => "allow",
                axiom_core::decision::Decision::Deny { code } => code.as_str(),
                axiom_core::decision::Decision::RequireApproval { .. } => "require_approval",
            };
            *decisions.entry(name.to_string()).or_insert(0) += 1;
        }
        let elapsed = start.elapsed().as_secs_f64() * 1_000_000_000.0;
        samples.push(elapsed / batch as f64);
    }
    Ok(KernelReport {
        mode: "kernel",
        scope: "pure authorize() deny path with an empty capability set; no I/O, model, clock or randomness",
        policy: policy_path.display().to_string(),
        policy_version: snapshot.version.to_string(),
        iterations,
        batch_size: batch,
        latency_ns: summarize(samples, 0),
        decisions,
        environment: environment(),
    })
}

/// Gateway end-to-end benchmark.
#[derive(Debug, Serialize)]
pub struct GatewayReport {
    /// Mode name.
    pub mode: &'static str,
    /// Honest scope statement.
    pub scope: &'static str,
    /// Public base URL.
    pub public_url: String,
    /// Iterations per measurement.
    pub iterations: u64,
    /// `GET /healthz` latency in ms.
    pub health_ms: LatencySummary,
    /// `GET /v1/models` latency in ms.
    pub models_ms: LatencySummary,
    /// Typed action proposal latency in ms.
    pub action_ms: LatencySummary,
    /// Chat completion latency in ms (fixture model where configured).
    pub chat_ms: LatencySummary,
    /// Action outcome distribution.
    pub action_outcomes: BTreeMap<String, u64>,
    /// Chat status distribution.
    pub chat_statuses: BTreeMap<String, u64>,
    /// Environment.
    pub environment: Value,
}

async fn timed<F, Fut, T>(iterations: u64, mut call: F) -> (Vec<f64>, usize, Vec<T>)
where
    F: FnMut() -> Fut,
    Fut: std::future::Future<Output = Result<T, CliError>>,
{
    let mut samples = Vec::with_capacity(usize::try_from(iterations).unwrap_or(0));
    let mut errors = 0usize;
    let mut values = Vec::new();
    for _ in 0..iterations {
        let start = Instant::now();
        match call().await {
            Ok(value) => {
                samples.push(start.elapsed().as_secs_f64() * 1000.0);
                values.push(value);
            }
            Err(_) => errors += 1,
        }
    }
    (samples, errors, values)
}

/// Run the gateway benchmark against a running loopback gateway.
///
/// # Errors
///
/// Returns [`CliError`] for invalid parameters or unrecoverable client setup
/// failure. Per-request failures are counted, not hidden.
pub async fn gateway(
    public_url: &str,
    api_token_file: &std::path::Path,
    model: &str,
    iterations: u64,
) -> Result<GatewayReport, CliError> {
    if iterations == 0 || iterations > 1000 {
        return Err(CliError::Config(
            "iterations must be in 1..=1000 for gateway mode".to_string(),
        ));
    }
    let public_url = normalize_base_url(public_url)?;
    let token = std::fs::read_to_string(api_token_file).map_err(|error| {
        CliError::Io(format!(
            "cannot read API token file {}: {error}",
            api_token_file.display()
        ))
    })?;
    let token = token.trim().to_string();
    let authed = ApiClient::new(&public_url, Some(token.clone()))?;
    let anonymous = ApiClient::new(&public_url, None)?;

    let (health_samples, health_errors, _) = timed(iterations, || anonymous.get("/healthz")).await;
    let (models_samples, models_errors, _) = timed(iterations, || authed.get("/v1/models")).await;

    // Create a dedicated session for typed action proposals.
    let session = authed.post("/v1/sessions", None).await?;
    let session_id = session
        .get("id")
        .and_then(Value::as_str)
        .ok_or_else(|| CliError::Gateway("session response missing id".into()))?
        .to_string();
    let action_path = format!("/v1/sessions/{session_id}/actions");
    let action_body = json!({
        "operation": "read_document",
        "document": "doc:quarterly-report"
    });
    let (action_samples, action_errors, action_values) = timed(iterations, || {
        let path = action_path.clone();
        let body = action_body.clone();
        let client = &authed;
        async move { client.post(&path, Some(body)).await }
    })
    .await;
    let mut action_outcomes: BTreeMap<String, u64> = BTreeMap::new();
    for value in &action_values {
        let outcome = value
            .get("outcome")
            .and_then(Value::as_str)
            .unwrap_or("unknown");
        *action_outcomes.entry(outcome.to_string()).or_insert(0) += 1;
    }

    let chat_body = json!({
        "model": model,
        "messages": [{"role": "user", "content": "benchmark ping"}],
        "max_tokens": 8,
    });
    let (chat_samples, chat_errors, chat_values) = timed(iterations, || {
        let body = chat_body.clone();
        let client = &authed;
        async move { client.post("/v1/chat/completions", Some(body)).await }
    })
    .await;
    let mut chat_statuses: BTreeMap<String, u64> = BTreeMap::new();
    for value in &chat_values {
        let blocked = value
            .get("axiom")
            .and_then(|axiom| axiom.get("guard"))
            .and_then(|guard| guard.get("blocked"))
            .and_then(Value::as_str)
            .unwrap_or("released");
        *chat_statuses.entry(blocked.to_string()).or_insert(0) += 1;
    }

    Ok(GatewayReport {
        mode: "gateway",
        scope: "loopback HTTP round-trip latency against the operator's gateway with the configured local/fixture model; no external providers",
        public_url,
        iterations,
        health_ms: summarize(health_samples, health_errors),
        models_ms: summarize(models_samples, models_errors),
        action_ms: summarize(action_samples, action_errors),
        chat_ms: summarize(chat_samples, chat_errors),
        action_outcomes,
        chat_statuses,
        environment: environment(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percentile_and_summary_are_deterministic() {
        let summary = summarize(vec![1.0, 2.0, 3.0, 4.0, 5.0], 0);
        assert_eq!(summary.samples, 5);
        assert_eq!(summary.p50, 3.0);
        assert_eq!(summary.p95, 5.0);
        assert_eq!(summary.mean, 3.0);
        let empty = summarize(Vec::new(), 2);
        assert_eq!(empty.p50, 0.0);
        assert_eq!(empty.errors, 2);
    }
}
