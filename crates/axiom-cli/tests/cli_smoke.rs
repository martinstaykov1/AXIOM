//! CLI smoke tests: real binary invocations for init/doctor/policy/benchmark.
//! No network or external services are used.

use std::path::{Path, PathBuf};
use std::process::Command;

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("repo root")
}

fn run(arguments: &[&str]) -> (i32, String, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_axiom"))
        .args(arguments)
        .current_dir(repo_root())
        .output()
        .expect("run axiom");
    (
        output.status.code().unwrap_or(1),
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

#[test]
fn version_and_help_work() {
    let (code, stdout, _stderr) = run(&["--version"]);
    assert_eq!(code, 0);
    assert!(stdout.contains("axiom"));
    let (code, stdout, _stderr) = run(&["--help"]);
    assert_eq!(code, 0);
    for command in [
        "init",
        "serve",
        "doctor",
        "policy",
        "status",
        "approve",
        "reject",
        "revoke",
        "stop",
        "token",
        "verify",
        "benchmark",
    ] {
        assert!(stdout.contains(command), "missing command {command}");
    }
}

#[test]
fn policy_validate_reports_version_and_digest() {
    let (code, stdout, stderr) = run(&[
        "--json",
        "policy",
        "validate",
        "--path",
        "policies/lab.toml",
    ]);
    assert_eq!(code, 0, "stderr: {stderr}");
    let value: serde_json::Value = serde_json::from_str(&stdout).expect("json");
    assert_eq!(value["status"], "valid");
    assert!(value["policy_version"].as_str().is_some());
    assert_eq!(value["policy_digest"].as_str().map(str::len), Some(64));
}

#[test]
fn init_creates_doctor_ready_workspace() {
    let temp = tempfile::tempdir().expect("tempdir");
    let config = temp.path().join("axiom.toml");
    let policy = repo_root().join("policies/lab.toml");
    let fixtures = repo_root().join("fixtures/documents");
    let (code, stdout, stderr) = run(&[
        "--json",
        "init",
        "--config",
        config.to_string_lossy().as_ref(),
        "--fixtures-dir",
        fixtures.to_string_lossy().as_ref(),
        "--policy",
        policy.to_string_lossy().as_ref(),
        "--public-bind",
        "127.0.0.1:0",
        "--admin-bind",
        "127.0.0.1:0",
        "--force",
    ]);
    assert_eq!(code, 0, "stderr: {stderr}");
    let value: serde_json::Value = serde_json::from_str(&stdout).expect("json");
    assert_eq!(value["status"], "initialized");
    assert!(!stdout.contains("\"token\""));
    for secret in ["admin.token", "approval.key", "api.token"] {
        assert!(
            temp.path().join(".axiom").join(secret).is_file(),
            "missing {secret}"
        );
    }
    let (code, stdout, stderr) = run(&[
        "--json",
        "doctor",
        "--config",
        config.to_string_lossy().as_ref(),
    ]);
    assert_eq!(code, 0, "stderr: {stderr}");
    let report: serde_json::Value = serde_json::from_str(&stdout).expect("json");
    assert_ne!(report["status"], "FAIL", "{report}");
    assert!(
        report["checks"]
            .as_array()
            .expect("checks")
            .iter()
            .any(|check| check["name"] == "policy" && check["status"] == "PASS")
    );
    // Secrets are not echoed by doctor.
    assert!(!stdout.contains("admin.token\""));
}

#[test]
fn kernel_benchmark_runs_and_writes_json() {
    let temp = tempfile::tempdir().expect("tempdir");
    let output = temp.path().join("kernel.json");
    let (code, stdout, stderr) = run(&[
        "--json",
        "benchmark",
        "--mode",
        "kernel",
        "--iterations",
        "200",
        "--policy",
        "policies/lab.toml",
        "--output",
        output.to_string_lossy().as_ref(),
    ]);
    assert_eq!(code, 0, "stderr: {stderr}");
    let value: serde_json::Value = serde_json::from_str(&stdout).expect("json");
    assert_eq!(value["mode"], "kernel");
    assert_eq!(value["iterations"], 200);
    assert_eq!(value["iterations"], 200);
    assert!(value["latency_ns"]["samples"].as_u64().unwrap_or(0) >= 1);
    assert!(value["latency_ns"]["p50"].as_f64().unwrap_or(0.0) >= 0.0);
    let written: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&output).expect("read")).expect("json");
    assert_eq!(written["mode"], "kernel");
}

#[test]
fn gateway_commands_require_explicit_stop_confirmation() {
    let (code, _stdout, stderr) = run(&["stop"]);
    assert_eq!(code, 2, "must refuse without --yes");
    assert!(stderr.contains("--yes"));
}
