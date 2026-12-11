//! Rootless Podman sandbox specification and **pure** command construction.
//!
//! The command builder is deterministic and unit-tested: it emits the exact
//! `podman run` argument vector required by the AXIOM isolation contract and
//! refuses unsafe specifications (unpinned images, privileged mode, host
//! network, home-directory mounts, container-engine sockets, devices, ambient
//! credentials, root container user).
//!
//! Verification of the *running* container is separate (`inspect.rs`), because
//! a command line is not evidence that the container actually started with the
//! requested properties.

use std::path::{Component, Path, PathBuf};

use crate::error::RuntimeError;

/// Container execution mode.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SandboxMode {
    /// Portable CPU reference mode.
    Cpu,
    /// GPU mode with an explicit, minimal device allow-list.
    Gpu {
        /// Device requests of the form `nvidia.com/gpu=<index>`.
        devices: Vec<String>,
    },
}

/// Isolation parameters for one local llama.cpp inference sandbox.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SandboxSpec {
    /// Container name (`[a-z0-9][a-z0-9-]{0,62}`).
    pub container_name: String,
    /// Image reference pinned by digest (`repo@sha256:<64 hex>`).
    pub image: String,
    /// GGUF model weights on the host (mounted read-only).
    pub model_path: PathBuf,
    /// Host directory holding the inference Unix socket (mounted read-write).
    pub ipc_socket_dir: PathBuf,
    /// Host path of the verified seccomp profile.
    pub seccomp_profile: PathBuf,
    /// Non-root UID inside the container.
    pub container_uid: u32,
    /// Memory limit in bytes.
    pub memory_bytes: u64,
    /// CPU quota in millicores (1000 = one CPU).
    pub cpu_millis: u32,
    /// PID limit.
    pub pids_limit: u32,
    /// `/tmp` tmpfs size in bytes.
    pub tmpfs_bytes: u64,
    /// CPU or explicitly enumerated GPU devices.
    pub mode: SandboxMode,
}

/// Result of pure command construction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandPlan {
    /// Executable (always `podman`).
    pub program: String,
    /// Argument vector (no shell involved).
    pub args: Vec<String>,
    /// Container name for later inspect/stop.
    pub container_name: String,
}

const MAX_CONTAINER_NAME: usize = 63;
const MIN_MEMORY_BYTES: u64 = 256 * 1024 * 1024;
const MAX_MEMORY_BYTES: u64 = 64 * 1024 * 1024 * 1024;
const MIN_PIDS: u32 = 16;
const MAX_PIDS: u32 = 4096;
const MIN_TMPFS_BYTES: u64 = 16 * 1024 * 1024;
const MAX_TMPFS_BYTES: u64 = 1024 * 1024 * 1024;
const MIN_CPU_MILLIS: u32 = 100;
const MAX_CPU_MILLIS: u32 = 16_000;

impl SandboxSpec {
    /// Validate every isolation-relevant parameter.
    ///
    /// # Errors
    ///
    /// Returns [`RuntimeError::InvalidSpec`] for any unsafe value.
    pub fn validate(&self) -> Result<(), RuntimeError> {
        if self.container_name.is_empty()
            || self.container_name.len() > MAX_CONTAINER_NAME
            || !self
                .container_name
                .bytes()
                .enumerate()
                .all(|(index, byte)| {
                    (byte.is_ascii_lowercase() || byte.is_ascii_digit())
                        || (index > 0 && (byte == b'-' || byte == b'_'))
                })
        {
            return Err(RuntimeError::InvalidSpec("invalid container name"));
        }
        validate_pinned_image(&self.image)?;
        validate_mount_source(&self.model_path, "model path")?;
        validate_mount_source(&self.ipc_socket_dir, "IPC socket directory")?;
        validate_mount_source(&self.seccomp_profile, "seccomp profile")?;
        if self.container_uid == 0 {
            return Err(RuntimeError::InvalidSpec("container user must be non-root"));
        }
        if !(MIN_MEMORY_BYTES..=MAX_MEMORY_BYTES).contains(&self.memory_bytes) {
            return Err(RuntimeError::InvalidSpec("memory limit out of range"));
        }
        if !(MIN_PIDS..=MAX_PIDS).contains(&self.pids_limit) {
            return Err(RuntimeError::InvalidSpec("pids limit out of range"));
        }
        if !(MIN_TMPFS_BYTES..=MAX_TMPFS_BYTES).contains(&self.tmpfs_bytes) {
            return Err(RuntimeError::InvalidSpec("tmpfs size out of range"));
        }
        if !(MIN_CPU_MILLIS..=MAX_CPU_MILLIS).contains(&self.cpu_millis) {
            return Err(RuntimeError::InvalidSpec("cpu quota out of range"));
        }
        match &self.mode {
            SandboxMode::Cpu => Ok(()),
            SandboxMode::Gpu { devices } => {
                if devices.is_empty() || devices.len() > 4 {
                    return Err(RuntimeError::InvalidSpec(
                        "GPU mode requires 1..=4 explicitly enumerated devices",
                    ));
                }
                for device in devices {
                    let Some(index) = device.strip_prefix("nvidia.com/gpu=") else {
                        return Err(RuntimeError::InvalidSpec("unsupported GPU device request"));
                    };
                    if index.is_empty()
                        || index.len() > 2
                        || !index.bytes().all(|byte| byte.is_ascii_digit())
                    {
                        return Err(RuntimeError::InvalidSpec(
                            "GPU device index must be an explicit integer",
                        ));
                    }
                }
                Ok(())
            }
        }
    }

    /// Pure construction of the `podman run` command required by the isolation
    /// contract. The returned plan is safe to execute only after
    /// [`SandboxSpec::validate`] succeeded (this method validates internally).
    ///
    /// # Errors
    ///
    /// Returns [`RuntimeError::InvalidSpec`] if the specification is unsafe.
    pub fn build_run_plan(&self) -> Result<CommandPlan, RuntimeError> {
        self.validate()?;
        let mut args: Vec<String> = vec![
            "run".to_string(),
            "--detach".to_string(),
            "--name".to_string(),
            self.container_name.clone(),
            "--read-only".to_string(),
            "--network".to_string(),
            "none".to_string(),
            "--cap-drop".to_string(),
            "ALL".to_string(),
            "--security-opt".to_string(),
            "no-new-privileges".to_string(),
            "--security-opt".to_string(),
            format!("seccomp={}", self.seccomp_profile.display()),
            "--pids-limit".to_string(),
            self.pids_limit.to_string(),
            "--memory".to_string(),
            self.memory_bytes.to_string(),
            "--memory-swap".to_string(),
            self.memory_bytes.to_string(),
            "--cpus".to_string(),
            format_cpu_millis(self.cpu_millis),
            "--user".to_string(),
            format!("{}:{}", self.container_uid, self.container_uid),
            "--tmpfs".to_string(),
            format!("/tmp:rw,noexec,nosuid,nodev,size={}", self.tmpfs_bytes),
            "--mount".to_string(),
            format!(
                "type=bind,src={},dst=/models/model.gguf,ro=true",
                self.model_path.display()
            ),
            "--mount".to_string(),
            format!(
                "type=bind,src={},dst=/run/axiom,rw=true",
                self.ipc_socket_dir.display()
            ),
            "--init".to_string(),
        ];
        if let SandboxMode::Gpu { devices } = &self.mode {
            for device in devices {
                args.push("--device".to_string());
                args.push(device.clone());
            }
        }
        args.push(self.image.clone());
        args.push("llama-server".to_string());
        args.push("--model".to_string());
        args.push("/models/model.gguf".to_string());
        args.push("--unix-socket".to_string());
        args.push("/run/axiom/llama.sock".to_string());
        args.push("--ctx-size".to_string());
        args.push("4096".to_string());
        args.push("--threads".to_string());
        args.push("4".to_string());
        args.push("--no-webui".to_string());
        Ok(CommandPlan {
            program: "podman".to_string(),
            args,
            container_name: self.container_name.clone(),
        })
    }
}

fn validate_pinned_image(image: &str) -> Result<(), RuntimeError> {
    let Some((repository, digest)) = image.split_once("@sha256:") else {
        return Err(RuntimeError::InvalidSpec(
            "image must be pinned by sha256 digest",
        ));
    };
    if repository.is_empty() || repository.len() > 512 {
        return Err(RuntimeError::InvalidSpec("invalid image repository"));
    }
    if digest.len() != 64
        || !digest
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
    {
        return Err(RuntimeError::InvalidSpec("invalid image digest"));
    }
    if image.contains(char::is_whitespace) || image.contains("..") {
        return Err(RuntimeError::InvalidSpec(
            "image reference contains unsafe characters",
        ));
    }
    Ok(())
}

/// Validate a host path used as a bind-mount source.
fn validate_mount_source(path: &Path, kind: &'static str) -> Result<(), RuntimeError> {
    if !path.is_absolute() {
        return Err(RuntimeError::InvalidPath(kind));
    }
    let mut normal_components = 0usize;
    for component in path.components() {
        match component {
            Component::Normal(_) => normal_components += 1,
            Component::RootDir | Component::Prefix(_) => {}
            Component::CurDir | Component::ParentDir => {
                return Err(RuntimeError::InvalidPath(kind));
            }
        }
    }
    if normal_components == 0 {
        return Err(RuntimeError::InvalidPath(kind));
    }
    // Never mount a whole home directory.
    if let Some(home) = home_directory() {
        let home = home.canonicalize().unwrap_or(home);
        let candidate = path.to_path_buf();
        let candidate = candidate.canonicalize().unwrap_or(candidate);
        if candidate == home {
            return Err(RuntimeError::InvalidPath(
                "home directory mount is forbidden",
            ));
        }
    }
    // Never mount container-engine control sockets or credential files.
    let lowered = path.to_string_lossy().to_ascii_lowercase();
    for forbidden in [
        "docker.sock",
        "podman.sock",
        ".ssh",
        ".aws",
        ".config/gcloud",
    ] {
        if lowered.contains(forbidden) {
            return Err(RuntimeError::InvalidPath(
                "container-engine socket or credential path mount is forbidden",
            ));
        }
    }
    Ok(())
}

/// Home directory accessor for isolation verification (mount checks).
pub(crate) fn home_directory_for_verification() -> Option<PathBuf> {
    home_directory()
}

fn home_directory() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .filter(|value| !value.is_empty())
        .or_else(|| std::env::var_os("USERPROFILE").filter(|value| !value.is_empty()))
        .map(PathBuf::from)
}

fn format_cpu_millis(millis: u32) -> String {
    let whole = millis / 1000;
    let fraction = millis % 1000;
    if fraction == 0 {
        format!("{whole}.0")
    } else {
        format!("{whole}.{:03}", fraction)
            .trim_end_matches('0')
            .to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec() -> SandboxSpec {
        let root = std::env::temp_dir().join("axiom-runtime-test");
        SandboxSpec {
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
        }
    }

    #[test]
    fn run_plan_contains_required_isolation_flags() {
        let plan = spec().build_run_plan().expect("valid spec");
        assert_eq!(plan.program, "podman");
        let joined = plan.args.join(" ");
        assert!(
            plan.args
                .starts_with(&["run".to_string(), "--detach".to_string()])
        );
        assert!(joined.contains("--read-only"));
        assert!(joined.contains("--network none"));
        assert!(joined.contains("--cap-drop ALL"));
        assert!(joined.contains("no-new-privileges"));
        assert!(joined.contains("seccomp="));
        assert!(joined.contains("--pids-limit 128"));
        assert!(joined.contains("--memory 2147483648"));
        assert!(joined.contains("--memory-swap 2147483648"));
        assert!(joined.contains("--cpus 2.0"));
        assert!(joined.contains("--user 10001:10001"));
        assert!(joined.contains("dst=/models/model.gguf,ro=true"));
        assert!(joined.contains("dst=/run/axiom,rw=true"));
        assert!(joined.contains("--init"));
        assert!(joined.contains("--unix-socket /run/axiom/llama.sock"));
        // No ambient environment, no privileged mode, no home mount.
        assert!(!joined.contains("--privileged"));
        assert!(!joined.contains("--env"));
        assert!(!joined.contains("--network host"));
        assert!(!joined.contains("docker.sock"));
    }

    #[test]
    fn rejects_unpinned_image() {
        let mut bad = spec();
        bad.image = "docker.io/library/llama-test:latest".to_string();
        assert!(bad.validate().is_err());
        bad.image = format!("docker.io/library/llama-test@sha256:{}", "A".repeat(64));
        assert!(bad.validate().is_err());
        bad.image = format!("docker.io/library/llama-test@sha256:{}", "a".repeat(63));
        assert!(bad.validate().is_err());
    }

    #[test]
    fn rejects_unsafe_specifications() {
        let mut bad = spec();
        bad.container_uid = 0;
        assert!(bad.validate().is_err());

        let mut bad = spec();
        bad.memory_bytes = 1024;
        assert!(bad.validate().is_err());

        let mut bad = spec();
        bad.pids_limit = 0;
        assert!(bad.validate().is_err());

        let mut bad = spec();
        bad.container_name = "Bad Name!".to_string();
        assert!(bad.validate().is_err());

        let mut bad = spec();
        bad.model_path = PathBuf::from("relative/model.gguf");
        assert!(bad.validate().is_err());

        let mut bad = spec();
        bad.seccomp_profile = PathBuf::from("/safe/../seccomp.json");
        assert!(bad.validate().is_err());

        let mut bad = spec();
        bad.ipc_socket_dir = PathBuf::from("/var/run/docker.sock");
        assert!(bad.validate().is_err());

        let mut bad = spec();
        bad.mode = SandboxMode::Gpu {
            devices: vec!["nvidia.com/gpu=all".to_string()],
        };
        assert!(bad.validate().is_err());

        let mut bad = spec();
        bad.mode = SandboxMode::Gpu {
            devices: Vec::new(),
        };
        assert!(bad.validate().is_err());
    }

    #[test]
    fn gpu_mode_adds_only_explicit_devices() {
        let mut spec = spec();
        spec.mode = SandboxMode::Gpu {
            devices: vec!["nvidia.com/gpu=0".to_string()],
        };
        let plan = spec.build_run_plan().expect("valid gpu spec");
        let joined = plan.args.join(" ");
        assert!(joined.contains("--device nvidia.com/gpu=0"));
        assert!(!joined.contains("nvidia.com/gpu=all"));
    }

    #[test]
    fn rejects_home_directory_mount() {
        let Some(home) = home_directory() else {
            return;
        };
        let mut spec = spec();
        spec.model_path = home;
        assert!(matches!(spec.validate(), Err(RuntimeError::InvalidPath(_))));
    }

    #[test]
    fn cpu_formatting_is_deterministic() {
        assert_eq!(format_cpu_millis(1000), "1.0");
        assert_eq!(format_cpu_millis(1500), "1.5");
        assert_eq!(format_cpu_millis(1250), "1.25");
        assert_eq!(format_cpu_millis(100), "0.1");
    }
}
