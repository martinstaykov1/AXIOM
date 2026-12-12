//! Parse and verify `podman inspect` output against the isolation contract.
//!
//! A command line is not evidence: after starting a container the runtime must
//! prove from engine inspection that the requested isolation actually holds
//! (no network, read-only rootfs, dropped capabilities, no-new-privileges,
//! seccomp, PID/memory/CPU limits, only allow-listed mounts, non-root user, no
//! ambient secrets). Any mismatch fails closed.

use serde_json::Value;

use crate::error::RuntimeError;
use crate::sandbox::{SandboxMode, SandboxSpec};

/// Normalized subset of `podman inspect` relevant to the isolation contract.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContainerInspection {
    /// Container is running.
    pub running: bool,
    /// Network mode (`none` required).
    pub network_mode: String,
    /// Root filesystem is read-only.
    pub readonly_rootfs: bool,
    /// Privileged mode (must be false).
    pub privileged: bool,
    /// Dropped capabilities.
    pub cap_drop: Vec<String>,
    /// Explicitly added capabilities (must be empty for CPU reference mode).
    pub cap_add: Vec<String>,
    /// Security options (`no-new-privileges`, `seccomp=...` required).
    pub security_opts: Vec<String>,
    /// PID limit.
    pub pids_limit: i64,
    /// Memory limit bytes.
    pub memory: i64,
    /// Memory+swap limit bytes.
    pub memory_swap: i64,
    /// CPU quota in nanocpus.
    pub nano_cpus: i64,
    /// Container user string.
    pub user: String,
    /// Mounts (host source, container destination, ro flag).
    pub mounts: Vec<MountInfo>,
    /// Devices granted to the container.
    pub device_count: usize,
    /// Environment variable names (values are not needed for verification).
    pub env_names: Vec<String>,
}

/// One bind mount.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MountInfo {
    /// Host source path.
    pub source: String,
    /// Container destination path.
    pub destination: String,
    /// Read-only mount.
    pub read_only: bool,
}

/// Allowed container system-file mounts that Podman adds by default.
const SYSTEM_MOUNTS: [&str; 3] = ["/etc/hosts", "/etc/hostname", "/etc/resolv.conf"];
/// Environment variable name fragments that must never be present (ambient
/// credentials/secrets).
const FORBIDDEN_ENV_FRAGMENTS: [&str; 10] = [
    "TOKEN",
    "SECRET",
    "PASSWORD",
    "PASSWD",
    "API_KEY",
    "APIKEY",
    "CREDENTIAL",
    "AWS_",
    "OPENAI",
    "ANTHROPIC",
];

/// Parse the first container of a `podman inspect` JSON array.
///
/// # Errors
///
/// Returns [`RuntimeError::InvalidInspection`] for malformed/missing fields.
pub fn parse_inspection(bytes: &[u8]) -> Result<ContainerInspection, RuntimeError> {
    let value: Value = serde_json::from_slice(bytes)
        .map_err(|_| RuntimeError::InvalidInspection("output is not JSON"))?;
    let container = match &value {
        Value::Array(items) => items
            .first()
            .ok_or(RuntimeError::InvalidInspection("empty inspect array"))?,
        Value::Object(_) => &value,
        _ => return Err(RuntimeError::InvalidInspection("unexpected inspect shape")),
    };
    let host = container
        .get("HostConfig")
        .ok_or(RuntimeError::InvalidInspection("missing HostConfig"))?;
    let config = container.get("Config").unwrap_or(&Value::Null);
    let state = container.get("State").unwrap_or(&Value::Null);

    let string_field = |object: &Value, key: &str| -> Result<String, RuntimeError> {
        object
            .get(key)
            .and_then(Value::as_str)
            .map(str::to_string)
            .ok_or(RuntimeError::InvalidInspection("missing string field"))
    };
    let bool_field = |object: &Value, key: &str| -> Result<bool, RuntimeError> {
        object
            .get(key)
            .and_then(Value::as_bool)
            .ok_or(RuntimeError::InvalidInspection("missing bool field"))
    };
    let i64_field = |object: &Value, key: &str| -> Result<i64, RuntimeError> {
        object
            .get(key)
            .and_then(Value::as_i64)
            .ok_or(RuntimeError::InvalidInspection("missing integer field"))
    };
    let string_array = |object: &Value, key: &str| -> Vec<String> {
        object
            .get(key)
            .and_then(Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter_map(Value::as_str)
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default()
    };

    let mounts = container
        .get("Mounts")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| {
                    let source = item.get("Source").and_then(Value::as_str)?;
                    let destination = item.get("Destination").and_then(Value::as_str)?;
                    let read_only = item
                        .get("RW")
                        .and_then(Value::as_bool)
                        .map(|rw| !rw)
                        .or_else(|| {
                            item.get("Mode")
                                .and_then(Value::as_str)
                                .map(|mode| mode.contains("ro"))
                        })
                        .unwrap_or(true);
                    Some(MountInfo {
                        source: source.to_string(),
                        destination: destination.to_string(),
                        read_only,
                    })
                })
                .collect()
        })
        .unwrap_or_default();

    let device_count = host
        .get("Devices")
        .and_then(Value::as_array)
        .map_or(0, Vec::len);
    let env_names = string_array(config, "Env")
        .into_iter()
        .filter_map(|entry| entry.split_once('=').map(|(name, _)| name.to_string()))
        .collect();

    Ok(ContainerInspection {
        running: state
            .get("Running")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        network_mode: string_field(host, "NetworkMode")?,
        readonly_rootfs: bool_field(host, "ReadonlyRootfs")?,
        privileged: bool_field(host, "Privileged")?,
        cap_drop: string_array(host, "CapDrop"),
        cap_add: string_array(host, "CapAdd"),
        security_opts: string_array(host, "SecurityOpt"),
        pids_limit: i64_field(host, "PidsLimit")?,
        memory: i64_field(host, "Memory")?,
        memory_swap: i64_field(host, "MemorySwap")?,
        nano_cpus: i64_field(host, "NanoCpus")?,
        user: string_field(config, "User").unwrap_or_default(),
        mounts,
        device_count,
        env_names,
    })
}

/// The default Linux capability set a container would receive if capabilities
/// were not dropped. Podman normalizes `--cap-drop ALL` into this concrete set
/// in `podman inspect` (observed with rootless and rootful Podman 4.9.3), while
/// some engines report the literal token `ALL`.
const DEFAULT_CAPABILITY_DROP_SET: [&str; 11] = [
    "CHOWN",
    "DAC_OVERRIDE",
    "FOWNER",
    "FSETID",
    "KILL",
    "NET_BIND_SERVICE",
    "SETFCAP",
    "SETGID",
    "SETPCAP",
    "SETUID",
    "SYS_CHROOT",
];

fn normalize_capability(name: &str) -> String {
    let upper = name.trim().to_ascii_uppercase();
    upper.strip_prefix("CAP_").unwrap_or(&upper).to_string()
}

/// Capabilities are fully dropped iff no capability is explicitly added and the
/// engine either reports the literal `ALL` token or the complete default
/// capability set. An incomplete/default-subset drop is rejected.
fn capabilities_fully_dropped(cap_drop: &[String], cap_add: &[String]) -> bool {
    if !cap_add.is_empty() {
        return false;
    }
    let dropped: std::collections::BTreeSet<String> = cap_drop
        .iter()
        .map(|cap| normalize_capability(cap))
        .collect();
    dropped.contains("ALL")
        || DEFAULT_CAPABILITY_DROP_SET
            .iter()
            .all(|capability| dropped.contains(*capability))
}

/// Verify an inspection against the requested sandbox specification.
///
/// # Errors
///
/// Returns [`RuntimeError::IsolationViolation`] for the first unmet property.
pub fn verify_inspection(
    spec: &SandboxSpec,
    inspection: &ContainerInspection,
) -> Result<(), RuntimeError> {
    if !inspection.running {
        return Err(RuntimeError::IsolationViolation("container is not running"));
    }
    if inspection.network_mode != "none" {
        return Err(RuntimeError::IsolationViolation("network mode is not none"));
    }
    if !inspection.readonly_rootfs {
        return Err(RuntimeError::IsolationViolation(
            "root filesystem is not read-only",
        ));
    }
    if inspection.privileged {
        return Err(RuntimeError::IsolationViolation("container is privileged"));
    }
    if !capabilities_fully_dropped(&inspection.cap_drop, &inspection.cap_add) {
        return Err(RuntimeError::IsolationViolation(
            "capabilities are not fully dropped",
        ));
    }
    let has_no_new_privileges = inspection
        .security_opts
        .iter()
        .any(|option| option.to_ascii_lowercase().contains("no-new-privileges"));
    if !has_no_new_privileges {
        return Err(RuntimeError::IsolationViolation(
            "no-new-privileges missing",
        ));
    }
    if !inspection.security_opts.iter().any(|option| {
        option.to_ascii_lowercase().starts_with("seccomp=")
            || option.eq_ignore_ascii_case("seccomp")
    }) {
        return Err(RuntimeError::IsolationViolation(
            "seccomp profile is not applied",
        ));
    }
    let expected_pids = i64::from(spec.pids_limit);
    if inspection.pids_limit != expected_pids {
        return Err(RuntimeError::IsolationViolation("PID limit mismatch"));
    }
    let expected_memory = i64::try_from(spec.memory_bytes)
        .map_err(|_| RuntimeError::InvalidSpec("memory limit overflow"))?;
    if inspection.memory != expected_memory || inspection.memory_swap != expected_memory {
        return Err(RuntimeError::IsolationViolation("memory limit mismatch"));
    }
    let expected_nano = i64::from(spec.cpu_millis) * 1_000_000;
    if inspection.nano_cpus != expected_nano {
        return Err(RuntimeError::IsolationViolation("CPU quota mismatch"));
    }
    let expected_user = spec.container_uid.to_string();
    if inspection.user.is_empty()
        || !(inspection.user == expected_user
            || inspection.user.starts_with(&format!("{expected_user}:")))
    {
        return Err(RuntimeError::IsolationViolation(
            "container user is not the dedicated non-root uid",
        ));
    }
    let expected_model = spec.model_path.to_string_lossy().to_string();
    let expected_socket = spec.ipc_socket_dir.to_string_lossy().to_string();
    let mut saw_model = false;
    let mut saw_socket = false;
    for mount in &inspection.mounts {
        if SYSTEM_MOUNTS.contains(&mount.destination.as_str()) {
            continue;
        }
        let lowered_source = mount.source.to_ascii_lowercase();
        if lowered_source.contains("docker.sock")
            || lowered_source.contains("podman.sock")
            || lowered_source.contains(".ssh")
            || lowered_source.contains(".aws")
        {
            return Err(RuntimeError::IsolationViolation(
                "forbidden host path is mounted",
            ));
        }
        if mount.destination == "/models/model.gguf" {
            if mount.source != expected_model || !mount.read_only {
                return Err(RuntimeError::IsolationViolation(
                    "model mount is not the read-only weights file",
                ));
            }
            saw_model = true;
        } else if mount.destination == "/run/axiom" {
            if mount.source != expected_socket || mount.read_only {
                return Err(RuntimeError::IsolationViolation(
                    "IPC mount is not the dedicated read-write socket directory",
                ));
            }
            saw_socket = true;
        } else {
            return Err(RuntimeError::IsolationViolation(
                "unexpected additional mount",
            ));
        }
    }
    if !saw_model || !saw_socket {
        return Err(RuntimeError::IsolationViolation(
            "required model/IPC mounts are missing",
        ));
    }
    match &spec.mode {
        SandboxMode::Cpu => {
            if inspection.device_count != 0 {
                return Err(RuntimeError::IsolationViolation(
                    "CPU mode must not expose devices",
                ));
            }
        }
        SandboxMode::Gpu { devices } => {
            if inspection.device_count == 0 || inspection.device_count > devices.len() {
                return Err(RuntimeError::IsolationViolation(
                    "GPU devices do not match the explicit allow-list",
                ));
            }
        }
    }
    for name in &inspection.env_names {
        let upper = name.to_ascii_uppercase();
        if FORBIDDEN_ENV_FRAGMENTS
            .iter()
            .any(|fragment| upper.contains(fragment))
        {
            return Err(RuntimeError::IsolationViolation(
                "ambient credential-like environment variable present",
            ));
        }
    }
    // Mount sources must not equal the host home directory.
    if let Some(home) = crate::sandbox::home_directory_for_verification() {
        let home = home.to_string_lossy().to_string();
        for mount in &inspection.mounts {
            if mount.source == home {
                return Err(RuntimeError::IsolationViolation(
                    "host home directory is mounted",
                ));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sandbox::SandboxSpec;
    use std::path::PathBuf;

    fn spec() -> SandboxSpec {
        let root = PathBuf::from("/tmp/axiom-runtime-test");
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

    fn inspection_json(spec: &SandboxSpec) -> serde_json::Value {
        let model = spec.model_path.to_string_lossy();
        let ipc = spec.ipc_socket_dir.to_string_lossy();
        serde_json::json!([{
            "State": {"Running": true},
            "Config": {
                "User": "10001:10001",
                "Env": ["PATH=/usr/local/bin:/usr/bin", "LLAMA_LOG=warn"]
            },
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
                {"Source": "/etc/hosts", "Destination": "/etc/hosts", "Mode": "ro"},
                {"Source": model, "Destination": "/models/model.gguf", "Mode": "ro"},
                {"Source": ipc, "Destination": "/run/axiom", "Mode": "rw"}
            ]
        }])
    }

    #[test]
    fn valid_inspection_passes() {
        let inspection =
            parse_inspection(inspection_json(&spec()).to_string().as_bytes()).expect("parse");
        assert!(inspection.running);
        verify_inspection(&spec(), &inspection).expect("valid isolation");
    }

    #[test]
    fn every_isolation_violation_is_detected() {
        type Mutation = fn(&mut serde_json::Value);
        let cases: Vec<(&str, Mutation)> = vec![
            ("network", |value| {
                value[0]["HostConfig"]["NetworkMode"] = serde_json::json!("host")
            }),
            ("rootfs", |value| {
                value[0]["HostConfig"]["ReadonlyRootfs"] = serde_json::json!(false)
            }),
            ("privileged", |value| {
                value[0]["HostConfig"]["Privileged"] = serde_json::json!(true)
            }),
            ("capdrop", |value| {
                value[0]["HostConfig"]["CapDrop"] = serde_json::json!([])
            }),
            ("nopriv", |value| {
                value[0]["HostConfig"]["SecurityOpt"] = serde_json::json!(["seccomp=/tmp/s.json"])
            }),
            ("seccomp", |value| {
                value[0]["HostConfig"]["SecurityOpt"] = serde_json::json!(["no-new-privileges"])
            }),
            ("pids", |value| {
                value[0]["HostConfig"]["PidsLimit"] = serde_json::json!(64)
            }),
            ("memory", |value| {
                value[0]["HostConfig"]["Memory"] = serde_json::json!(1024)
            }),
            ("cpus", |value| {
                value[0]["HostConfig"]["NanoCpus"] = serde_json::json!(1000)
            }),
            ("user", |value| {
                value[0]["Config"]["User"] = serde_json::json!("0:0")
            }),
            ("extra-mount", |value| {
                value[0]["Mounts"].as_array_mut().expect("array").push(serde_json::json!({"Source":"/var/run/docker.sock","Destination":"/var/run/docker.sock","Mode":"rw"}))
            }),
            ("device", |value| {
                value[0]["HostConfig"]["Devices"] = serde_json::json!([{"PathOnHost":"/dev/kvm"}])
            }),
            ("env", |value| {
                value[0]["Config"]["Env"] = serde_json::json!(["OPENAI_API_KEY=secret"])
            }),
            ("not-running", |value| {
                value[0]["State"]["Running"] = serde_json::json!(false)
            }),
        ];
        for (name, mutate) in cases {
            let mut value = inspection_json(&spec());
            mutate(&mut value);
            let inspection = parse_inspection(value.to_string().as_bytes())
                .unwrap_or_else(|error| panic!("{name}: parse failed: {error}"));
            assert!(
                verify_inspection(&spec(), &inspection).is_err(),
                "violation not detected: {name}"
            );
        }
    }

    #[test]
    fn real_podman_4_9_3_normalized_cap_drop_is_accepted() {
        // Captured from a real rootless Podman 4.9.3 (Ubuntu 24.04 WSL2) run of
        // the runtime's isolation contract; `--cap-drop ALL` is normalized by
        // the engine into the concrete default set in `podman inspect`.
        let fixture = include_str!("../tests/fixtures/podman-4.9.3-inspect.json");
        let inspection = parse_inspection(fixture.as_bytes()).expect("real fixture parses");
        assert_eq!(
            inspection.cap_drop,
            [
                "CAP_CHOWN",
                "CAP_DAC_OVERRIDE",
                "CAP_FOWNER",
                "CAP_FSETID",
                "CAP_KILL",
                "CAP_NET_BIND_SERVICE",
                "CAP_SETFCAP",
                "CAP_SETGID",
                "CAP_SETPCAP",
                "CAP_SETUID",
                "CAP_SYS_CHROOT"
            ]
        );
        assert!(inspection.cap_add.is_empty());
        assert!(capabilities_fully_dropped(
            &inspection.cap_drop,
            &inspection.cap_add
        ));
    }

    #[test]
    fn capability_predicate_rejects_added_or_incomplete_drops() {
        assert!(capabilities_fully_dropped(&["ALL".to_string()], &[]));
        // Missing any default capability is an incomplete drop.
        assert!(!capabilities_fully_dropped(
            &["CAP_CHOWN".to_string(), "CAP_SETUID".to_string()],
            &[]
        ));
        // An explicitly added capability invalidates the drop even if the full
        // default set is dropped.
        assert!(!capabilities_fully_dropped(
            &["ALL".to_string()],
            &["CAP_NET_RAW".to_string()]
        ));
        assert!(!capabilities_fully_dropped(&[], &[]));
    }

    #[test]
    fn malformed_inspection_is_rejected() {
        assert!(parse_inspection(b"not json").is_err());
        assert!(parse_inspection(b"[]").is_err());
        assert!(parse_inspection(b"{}").is_err());
        assert!(parse_inspection(br#"[{"HostConfig":{},"Config":{},"State":{}}]"#).is_err());
    }
}
