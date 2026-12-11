//! Fail-closed lifecycle manager for the rootless-Podman local runtime.
//!
//! Contract:
//! * on any non-Linux platform, or if Podman is missing/rootful, or if any
//!   isolation property cannot be verified, start-up FAILS. There is no
//!   fallback to an unrestricted subprocess;
//! * the container engine is invoked with a minimal scrubbed environment (no
//!   ambient credentials) and only through the typed [`CommandPlan`];
//! * once started, the container's real configuration is verified through
//!   `podman inspect`, and the inference IPC socket must become available;
//! * cleanup runs on every failure path.

use std::process::Command;
use std::time::{Duration, Instant};

use serde::Serialize;
use tracing::warn;

use crate::error::RuntimeError;
use crate::inspect::{parse_inspection, verify_inspection};
use crate::sandbox::{CommandPlan, SandboxMode, SandboxSpec};

/// Captured result of one external command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunnerOutput {
    /// Exit status success.
    pub success: bool,
    /// Captured stdout (bounded).
    pub stdout: String,
    /// Captured stderr (bounded, sanitized).
    pub stderr: String,
}

/// Abstraction over process execution (real implementation + test doubles).
pub trait CommandRunner: Send + Sync {
    /// Execute `program` with `args` (never through a shell).
    ///
    /// # Errors
    ///
    /// Returns [`RuntimeError::CommandFailed`] if the process cannot be spawned.
    fn run(&self, program: &str, args: &[String]) -> Result<RunnerOutput, RuntimeError>;
}

/// Real runner: std::process::Command with a scrubbed environment.
#[derive(Debug, Default)]
pub struct StdRunner;

const MAX_CAPTURE_BYTES: usize = 16 * 1024;

impl CommandRunner for StdRunner {
    fn run(&self, program: &str, args: &[String]) -> Result<RunnerOutput, RuntimeError> {
        let mut command = Command::new(program);
        command.args(args).env_clear();
        // Rootless Podman needs only these ambient variables; passing an
        // allow-list (instead of inheriting the environment) prevents provider
        // credentials from reaching the container-engine process.
        for key in ["PATH", "HOME", "USER", "LOGNAME", "XDG_RUNTIME_DIR"] {
            if let Some(value) = std::env::var_os(key) {
                command.env(key, value);
            }
        }
        let output = command
            .output()
            .map_err(|_| RuntimeError::PodmanUnavailable("podman is not executable"))?;
        Ok(RunnerOutput {
            success: output.status.success(),
            stdout: sanitize(&output.stdout),
            stderr: sanitize(&output.stderr),
        })
    }
}

fn sanitize(bytes: &[u8]) -> String {
    let text = String::from_utf8_lossy(bytes);
    let mut cleaned: String = text
        .chars()
        .map(|c| {
            if c.is_control() && c != '\n' && c != '\t' {
                ' '
            } else {
                c
            }
        })
        .take(MAX_CAPTURE_BYTES)
        .collect();
    cleaned.truncate(cleaned.trim_end().len());
    cleaned
}

/// Host platform classification.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Platform {
    /// Linux: the reference environment for rootless Podman.
    Linux,
    /// Any other platform (runtime fails closed).
    Other(String),
}

impl Platform {
    /// Detect the current platform.
    #[must_use]
    pub fn detect() -> Self {
        if cfg!(target_os = "linux") {
            Self::Linux
        } else {
            Self::Other(std::env::consts::OS.to_string())
        }
    }

    /// Human-readable label.
    #[must_use]
    pub fn label(&self) -> String {
        match self {
            Self::Linux => "linux".to_string(),
            Self::Other(name) => name.clone(),
        }
    }
}

/// Handle to a running, verified local inference container.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuntimeHandle {
    /// Container name (`podman stop` target).
    pub container_name: String,
    /// Host path of the inference Unix socket.
    pub socket_path: std::path::PathBuf,
    /// Command plan that was executed (for audit/diagnostics).
    pub plan: CommandPlan,
}

/// Fail-closed runtime manager.
pub struct RuntimeManager<R: CommandRunner> {
    runner: R,
    spec: SandboxSpec,
    platform: Platform,
    socket_timeout: Duration,
}

impl<R: CommandRunner> std::fmt::Debug for RuntimeManager<R> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RuntimeManager")
            .field("spec", &self.spec)
            .field("platform", &self.platform)
            .field("socket_timeout", &self.socket_timeout)
            .field("runner", &"<injected command runner>")
            .finish()
    }
}

impl RuntimeManager<StdRunner> {
    /// Create a manager for the current host.
    ///
    /// # Errors
    ///
    /// Returns [`RuntimeError::InvalidSpec`] if the spec is unsafe.
    pub fn new(spec: SandboxSpec) -> Result<Self, RuntimeError> {
        Self::with_runner(spec, StdRunner, Platform::detect(), Duration::from_secs(60))
    }
}

impl<R: CommandRunner> RuntimeManager<R> {
    /// Create a manager with an injected runner/platform (tests, CLI).
    ///
    /// # Errors
    ///
    /// Returns [`RuntimeError::InvalidSpec`] if the spec is unsafe.
    pub fn with_runner(
        spec: SandboxSpec,
        runner: R,
        platform: Platform,
        socket_timeout: Duration,
    ) -> Result<Self, RuntimeError> {
        spec.validate()?;
        if socket_timeout.is_zero() {
            return Err(RuntimeError::InvalidSpec("socket timeout must be non-zero"));
        }
        Ok(Self {
            runner,
            spec,
            platform,
            socket_timeout,
        })
    }

    /// Sandbox specification.
    #[must_use]
    pub fn spec(&self) -> &SandboxSpec {
        &self.spec
    }

    /// Probe the Podman CLI version.
    ///
    /// # Errors
    ///
    /// Returns [`RuntimeError::PodmanUnavailable`] if it cannot be executed.
    pub fn check_podman(&self) -> Result<String, RuntimeError> {
        let output = self.runner.run("podman", &["--version".to_string()])?;
        if !output.success || output.stdout.trim().is_empty() {
            return Err(RuntimeError::PodmanUnavailable("podman --version failed"));
        }
        Ok(output.stdout.trim().to_string())
    }

    /// Verify that Podman is running rootless.
    ///
    /// # Errors
    ///
    /// Returns [`RuntimeError::NotRootless`] if Podman reports rootful mode.
    pub fn check_rootless(&self) -> Result<(), RuntimeError> {
        let output = self.runner.run(
            "podman",
            &[
                "info".to_string(),
                "--format".to_string(),
                "{{.Host.Security.Rootless}}".to_string(),
            ],
        )?;
        if !output.success {
            return Err(RuntimeError::PodmanUnavailable("podman info failed"));
        }
        if output.stdout.trim().eq_ignore_ascii_case("true") {
            Ok(())
        } else {
            Err(RuntimeError::NotRootless)
        }
    }

    /// Start and verify the sandbox.
    ///
    /// # Errors
    ///
    /// Fails closed on unsupported platforms, missing/rootful Podman, missing
    /// artifacts, command failure, unverified isolation, or socket timeout.
    pub fn start(&self) -> Result<RuntimeHandle, RuntimeError> {
        if self.platform != Platform::Linux {
            return Err(RuntimeError::UnsupportedPlatform);
        }
        self.check_podman()?;
        self.check_rootless()?;
        if !self.spec.model_path.is_file() {
            return Err(RuntimeError::InvalidPath("model weights file not found"));
        }
        if !self.spec.seccomp_profile.is_file() {
            return Err(RuntimeError::InvalidPath("seccomp profile not found"));
        }
        std::fs::create_dir_all(&self.spec.ipc_socket_dir)
            .map_err(|_| RuntimeError::InvalidPath("cannot create IPC socket directory"))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(
                &self.spec.ipc_socket_dir,
                std::fs::Permissions::from_mode(0o700),
            );
        }
        let plan = self.spec.build_run_plan()?;
        let output = self.runner.run(&plan.program, &plan.args)?;
        if !output.success {
            self.cleanup();
            return Err(RuntimeError::CommandFailed("podman run failed"));
        }
        if let Err(error) = self.verify_running_container(&plan) {
            self.cleanup();
            return Err(error);
        }
        let socket_path = self.spec.ipc_socket_dir.join("llama.sock");
        let deadline = Instant::now() + self.socket_timeout;
        while Instant::now() < deadline {
            if socket_path.exists() {
                return Ok(RuntimeHandle {
                    container_name: plan.container_name.clone(),
                    socket_path,
                    plan,
                });
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        self.cleanup();
        Err(RuntimeError::SocketTimeout)
    }

    fn verify_running_container(&self, plan: &CommandPlan) -> Result<(), RuntimeError> {
        let mut last_error = RuntimeError::InvalidInspection("inspect failed");
        for _ in 0..10 {
            let output = self.runner.run(
                "podman",
                &["inspect".to_string(), plan.container_name.clone()],
            )?;
            if output.success {
                match parse_inspection(output.stdout.as_bytes())
                    .and_then(|inspection| verify_inspection(&self.spec, &inspection))
                {
                    Ok(()) => return Ok(()),
                    Err(error) => last_error = error,
                }
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        Err(last_error)
    }

    /// Stop the container (best effort on cleanup paths; explicit on shutdown).
    ///
    /// # Errors
    ///
    /// Returns [`RuntimeError::CommandFailed`] if Podman reports failure.
    pub fn stop(&self, handle: &RuntimeHandle) -> Result<(), RuntimeError> {
        let output = self.runner.run(
            "podman",
            &[
                "stop".to_string(),
                "--time".to_string(),
                "1".to_string(),
                handle.container_name.clone(),
            ],
        )?;
        let _ = self.runner.run(
            "podman",
            &[
                "rm".to_string(),
                "-f".to_string(),
                handle.container_name.clone(),
            ],
        );
        if output.success {
            Ok(())
        } else {
            Err(RuntimeError::CommandFailed("podman stop failed"))
        }
    }

    fn cleanup(&self) {
        let name = self.spec.container_name.clone();
        if let Err(error) = self
            .runner
            .run("podman", &["rm".to_string(), "-f".to_string(), name])
        {
            warn!(error = %error, "runtime cleanup failed");
        }
    }

    /// Read-only runtime readiness report (`axiom doctor` uses this).
    #[must_use]
    pub fn doctor(&self) -> DoctorReport {
        let mut checks = Vec::new();
        let linux = self.platform == Platform::Linux;
        checks.push(DoctorCheck::new(
            "platform",
            if linux { CheckStatus::Pass } else { CheckStatus::Blocked },
            if linux {
                "linux: rootless Podman reference environment".to_string()
            } else {
                format!(
                    "platform '{}' cannot run the isolated reference runtime; use Ubuntu 24.04/WSL2",
                    self.platform.label()
                )
            },
        ));
        checks.push(match self.spec.validate() {
            Ok(()) => DoctorCheck::new("sandbox_spec", CheckStatus::Pass, "valid".to_string()),
            Err(error) => DoctorCheck::new("sandbox_spec", CheckStatus::Fail, error.to_string()),
        });
        checks.push(if self.spec.seccomp_profile.is_file() {
            DoctorCheck::new("seccomp_profile", CheckStatus::Pass, "present".to_string())
        } else {
            DoctorCheck::new(
                "seccomp_profile",
                CheckStatus::Fail,
                "seccomp profile not found".to_string(),
            )
        });
        checks.push(if self.spec.model_path.is_file() {
            DoctorCheck::new("model_weights", CheckStatus::Pass, "present".to_string())
        } else {
            DoctorCheck::new(
                "model_weights",
                CheckStatus::Fail,
                "pinned GGUF weights not downloaded".to_string(),
            )
        });
        checks.push(match self.check_podman() {
            Ok(version) => DoctorCheck::new("podman_cli", CheckStatus::Pass, version),
            Err(error) => DoctorCheck::new("podman_cli", CheckStatus::Fail, error.to_string()),
        });
        checks.push(match self.check_rootless() {
            Ok(()) => DoctorCheck::new("rootless", CheckStatus::Pass, "rootless".to_string()),
            Err(error) => DoctorCheck::new("rootless", CheckStatus::Fail, error.to_string()),
        });
        checks.push(match &self.spec.mode {
            SandboxMode::Cpu => DoctorCheck::new(
                "gpu_isolation",
                CheckStatus::Pass,
                "CPU reference mode (no GPU devices)".to_string(),
            ),
            SandboxMode::Gpu { .. } => DoctorCheck::new(
                "gpu_isolation",
                CheckStatus::Unverified,
                "GPU isolation requires dedicated verification on the target host".to_string(),
            ),
        });
        let overall = if !linux {
            CheckStatus::Blocked
        } else {
            let mut overall = CheckStatus::Pass;
            for check in &checks {
                overall = overall.worst(check.status);
            }
            overall
        };
        DoctorReport {
            platform: self.platform.label(),
            checks,
            overall,
        }
    }
}

/// Status of one runtime readiness check.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum CheckStatus {
    /// Verified good.
    Pass,
    /// Not verified (e.g. optional GPU track).
    Unverified,
    /// Cannot be evaluated on this host.
    Blocked,
    /// Verified bad.
    Fail,
}

impl CheckStatus {
    fn worst(self, other: Self) -> Self {
        self.max(other)
    }
}

/// One readiness check.
#[derive(Debug, Clone, Serialize)]
pub struct DoctorCheck {
    /// Check name.
    pub name: &'static str,
    /// Status.
    pub status: CheckStatus,
    /// Safe detail.
    pub detail: String,
}

impl DoctorCheck {
    fn new(name: &'static str, status: CheckStatus, detail: String) -> Self {
        Self {
            name,
            status,
            detail,
        }
    }
}

/// Runtime readiness report.
#[derive(Debug, Clone, Serialize)]
pub struct DoctorReport {
    /// Host platform label.
    pub platform: String,
    /// Individual checks.
    pub checks: Vec<DoctorCheck>,
    /// Overall status (`BLOCKED` on non-Linux hosts).
    pub overall: CheckStatus,
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicUsize, Ordering};

    type Handler = Box<dyn Fn(&str, &[String]) -> Result<RunnerOutput, RuntimeError> + Send + Sync>;

    struct FakeRunner {
        calls: AtomicUsize,
        handler: Handler,
    }

    impl FakeRunner {
        fn success_handler(calls: &std::sync::Arc<AtomicUsize>, spec: &SandboxSpec) -> Self {
            let calls = call_counter(calls);
            let spec = spec.clone();
            Self {
                calls: AtomicUsize::new(0),
                handler: Box::new(move |program, args| {
                    calls.fetch_add(1, Ordering::SeqCst);
                    assert_eq!(program, "podman");
                    Ok(match args.first().map(String::as_str) {
                        Some("--version") => RunnerOutput {
                            success: true,
                            stdout: "podman version 5.6.0".to_string(),
                            stderr: String::new(),
                        },
                        Some("info") => RunnerOutput {
                            success: true,
                            stdout: "true".to_string(),
                            stderr: String::new(),
                        },
                        Some("run") => {
                            std::fs::write(
                                spec.ipc_socket_dir.join("llama.sock"),
                                b"socket-placeholder",
                            )
                            .expect("create fake socket");
                            RunnerOutput {
                                success: true,
                                stdout: "container-id".to_string(),
                                stderr: String::new(),
                            }
                        }
                        Some("inspect") => RunnerOutput {
                            success: true,
                            stdout: inspection_json(&spec),
                            stderr: String::new(),
                        },
                        Some("stop") | Some("rm") => RunnerOutput {
                            success: true,
                            stdout: String::new(),
                            stderr: String::new(),
                        },
                        other => panic!("unexpected podman args: {other:?}"),
                    })
                }),
            }
        }
    }

    impl CommandRunner for FakeRunner {
        fn run(&self, program: &str, args: &[String]) -> Result<RunnerOutput, RuntimeError> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            (self.handler)(program, args)
        }
    }

    fn call_counter(counter: &std::sync::Arc<AtomicUsize>) -> std::sync::Arc<AtomicUsize> {
        counter.clone()
    }

    fn temp_spec() -> (tempfile::TempDir, SandboxSpec) {
        let dir = tempfile::tempdir().expect("tempdir");
        let root = dir.path().to_path_buf();
        std::fs::write(root.join("model.gguf"), b"fake weights").expect("model");
        std::fs::write(root.join("seccomp.json"), b"{}").expect("seccomp");
        std::fs::create_dir_all(root.join("ipc")).expect("ipc");
        let spec = SandboxSpec {
            container_name: "axiom-llama".to_string(),
            image: format!("docker.io/library/llama-test@sha256:{}", "a".repeat(64)),
            model_path: root.join("model.gguf"),
            ipc_socket_dir: root.join("ipc"),
            seccomp_profile: root.join("seccomp.json"),
            container_uid: 10001,
            memory_bytes: 2 * 1024 * 1024 * 1024,
            cpu_millis: 2000,
            pids_limit: 128,
            tmpfs_bytes: 64 * 1024 * 1024,
            mode: SandboxMode::Cpu,
        };
        (dir, spec)
    }

    fn inspection_json(spec: &SandboxSpec) -> String {
        serde_json::json!([{
            "State": {"Running": true},
            "Config": {"User": "10001:10001", "Env": ["PATH=/usr/bin"]},
            "HostConfig": {
                "NetworkMode": "none",
                "ReadonlyRootfs": true,
                "Privileged": false,
                "CapDrop": ["ALL"],
                "SecurityOpt": ["no-new-privileges", "seccomp=/tmp/seccomp.json"],
                "PidsLimit": 128,
                "Memory": 2147483648i64,
                "MemorySwap": 2147483648i64,
                "NanoCpus": 2000000000i64,
                "Devices": []
            },
            "Mounts": [
                {"Source": spec.model_path.to_string_lossy(), "Destination": "/models/model.gguf", "Mode": "ro"},
                {"Source": spec.ipc_socket_dir.to_string_lossy(), "Destination": "/run/axiom", "Mode": "rw"}
            ]
        }])
        .to_string()
    }

    #[test]
    fn non_linux_platform_fails_closed_without_running_podman() {
        let (_dir, spec) = temp_spec();
        let calls = std::sync::Arc::new(AtomicUsize::new(0));
        let runner = FakeRunner::success_handler(&calls, &spec);
        let manager = RuntimeManager::with_runner(
            spec,
            runner,
            Platform::Other("windows".to_string()),
            Duration::from_millis(100),
        )
        .expect("manager");
        assert!(matches!(
            manager.start(),
            Err(RuntimeError::UnsupportedPlatform)
        ));
        assert_eq!(calls.load(Ordering::SeqCst), 0);
        let report = manager.doctor();
        assert_eq!(report.overall, CheckStatus::Blocked);
    }

    #[test]
    fn missing_podman_fails_closed() {
        let (_dir, spec) = temp_spec();
        let runner = FakeRunner {
            calls: AtomicUsize::new(0),
            handler: Box::new(|_, _| Err(RuntimeError::PodmanUnavailable("missing"))),
        };
        let manager =
            RuntimeManager::with_runner(spec, runner, Platform::Linux, Duration::from_millis(100))
                .expect("manager");
        assert!(matches!(
            manager.start(),
            Err(RuntimeError::PodmanUnavailable(_))
        ));
    }

    #[test]
    fn rootful_podman_fails_closed() {
        let (_dir, spec) = temp_spec();
        let runner = FakeRunner {
            calls: AtomicUsize::new(0),
            handler: Box::new(|_, args| {
                Ok(match args.first().map(String::as_str) {
                    Some("--version") => RunnerOutput {
                        success: true,
                        stdout: "podman version 5.6.0".to_string(),
                        stderr: String::new(),
                    },
                    Some("info") => RunnerOutput {
                        success: true,
                        stdout: "false".to_string(),
                        stderr: String::new(),
                    },
                    other => panic!("unexpected args {other:?}"),
                })
            }),
        };
        let manager =
            RuntimeManager::with_runner(spec, runner, Platform::Linux, Duration::from_millis(100))
                .expect("manager");
        assert!(matches!(manager.start(), Err(RuntimeError::NotRootless)));
    }

    #[test]
    fn successful_start_verifies_isolation_and_returns_socket() {
        let (_dir, spec) = temp_spec();
        let calls = std::sync::Arc::new(AtomicUsize::new(0));
        let runner = FakeRunner::success_handler(&calls, &spec);
        let manager =
            RuntimeManager::with_runner(spec, runner, Platform::Linux, Duration::from_secs(2))
                .expect("manager");
        let handle = manager.start().expect("start");
        assert_eq!(handle.container_name, "axiom-llama");
        assert!(handle.socket_path.exists());
        manager.stop(&handle).expect("stop");
        assert!(calls.load(Ordering::SeqCst) >= 4);
    }

    #[test]
    fn inspection_violation_cleans_up_and_fails() {
        let (_dir, spec) = temp_spec();
        let stops = std::sync::Arc::new(AtomicUsize::new(0));
        let stops_clone = stops.clone();
        let spec_clone = spec.clone();
        let runner = FakeRunner {
            calls: AtomicUsize::new(0),
            handler: Box::new(move |_, args| {
                Ok(match args.first().map(String::as_str) {
                    Some("--version") => RunnerOutput {
                        success: true,
                        stdout: "podman version 5.6.0".to_string(),
                        stderr: String::new(),
                    },
                    Some("info") => RunnerOutput {
                        success: true,
                        stdout: "true".to_string(),
                        stderr: String::new(),
                    },
                    Some("run") => RunnerOutput {
                        success: true,
                        stdout: "id".to_string(),
                        stderr: String::new(),
                    },
                    Some("inspect") => {
                        let mut value: serde_json::Value =
                            serde_json::from_str(&inspection_json(&spec_clone)).expect("json");
                        value[0]["HostConfig"]["NetworkMode"] = serde_json::json!("host");
                        RunnerOutput {
                            success: true,
                            stdout: value.to_string(),
                            stderr: String::new(),
                        }
                    }
                    Some("rm") => {
                        stops_clone.fetch_add(1, Ordering::SeqCst);
                        RunnerOutput {
                            success: true,
                            stdout: String::new(),
                            stderr: String::new(),
                        }
                    }
                    other => panic!("unexpected args {other:?}"),
                })
            }),
        };
        let manager =
            RuntimeManager::with_runner(spec, runner, Platform::Linux, Duration::from_millis(100))
                .expect("manager");
        assert!(matches!(
            manager.start(),
            Err(RuntimeError::IsolationViolation(_))
        ));
        assert_eq!(stops.load(Ordering::SeqCst), 1, "cleanup must run");
    }

    #[test]
    fn missing_socket_times_out_and_cleans_up() {
        let (_dir, spec) = temp_spec();
        let cleans = std::sync::Arc::new(AtomicUsize::new(0));
        let cleans_clone = cleans.clone();
        let spec_clone = spec.clone();
        // Ensure no socket exists at start.
        let _ = std::fs::remove_file(spec.ipc_socket_dir.join("llama.sock"));
        let runner = FakeRunner {
            calls: AtomicUsize::new(0),
            handler: Box::new(move |_, args| {
                Ok(match args.first().map(String::as_str) {
                    Some("--version") => RunnerOutput {
                        success: true,
                        stdout: "podman version 5.6.0".to_string(),
                        stderr: String::new(),
                    },
                    Some("info") => RunnerOutput {
                        success: true,
                        stdout: "true".to_string(),
                        stderr: String::new(),
                    },
                    Some("run") => RunnerOutput {
                        success: true,
                        stdout: "id".to_string(),
                        stderr: String::new(),
                    },
                    Some("inspect") => RunnerOutput {
                        success: true,
                        stdout: inspection_json(&spec_clone),
                        stderr: String::new(),
                    },
                    Some("rm") => {
                        cleans_clone.fetch_add(1, Ordering::SeqCst);
                        RunnerOutput {
                            success: true,
                            stdout: String::new(),
                            stderr: String::new(),
                        }
                    }
                    other => panic!("unexpected args {other:?}"),
                })
            }),
        };
        let manager =
            RuntimeManager::with_runner(spec, runner, Platform::Linux, Duration::from_millis(150))
                .expect("manager");
        assert!(matches!(manager.start(), Err(RuntimeError::SocketTimeout)));
        assert_eq!(cleans.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn doctor_reports_cpu_reference_and_missing_artifacts() {
        let dir = tempfile::tempdir().expect("tempdir");
        let root: PathBuf = dir.path().to_path_buf();
        let spec = SandboxSpec {
            container_name: "axiom-llama".to_string(),
            image: format!("docker.io/library/llama-test@sha256:{}", "a".repeat(64)),
            model_path: root.join("missing.gguf"),
            ipc_socket_dir: root.join("ipc"),
            seccomp_profile: root.join("missing-seccomp.json"),
            container_uid: 10001,
            memory_bytes: 2 * 1024 * 1024 * 1024,
            cpu_millis: 2000,
            pids_limit: 128,
            tmpfs_bytes: 64 * 1024 * 1024,
            mode: SandboxMode::Cpu,
        };
        let runner = FakeRunner {
            calls: AtomicUsize::new(0),
            handler: Box::new(|_, _| Err(RuntimeError::PodmanUnavailable("missing"))),
        };
        let manager =
            RuntimeManager::with_runner(spec, runner, Platform::Linux, Duration::from_millis(100))
                .expect("manager");
        let report = manager.doctor();
        assert_eq!(report.overall, CheckStatus::Fail);
        assert!(
            report
                .checks
                .iter()
                .any(|check| check.name == "model_weights" && check.status == CheckStatus::Fail)
        );
    }
}
