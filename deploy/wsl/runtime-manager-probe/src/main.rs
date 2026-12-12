//! Real-host probe for the AXIOM runtime manager (`axiom-runtime`).
//!
//! It does NOT modify the library. It executes the committed library code
//! against the real rootless Podman engine on the current Linux host and
//! reports what the library actually does:
//!
//! 1. build a validated `SandboxSpec` command plan and print the exact
//!    `podman run` argument vector;
//! 2. execute that plan manually, then run the committed `podman inspect`
//!    parser/verifier (`parse_inspection` + `verify_inspection`) against the
//!    engine's real output;
//! 3. call `RuntimeManager::start()` (the fail-closed lifecycle) with a short
//!    socket timeout and report the exact terminal error, proving whether the
//!    real engine inspection was accepted before the (absent) llama.cpp socket
//!    is required;
//! 4. dump `doctor()` readiness.
//!
//! A fake GGUF payload is used because this probe verifies the sandbox layer,
//! not inference: real llama.cpp weights are not downloaded here. The absent
//! socket is expected to make `start()` fail closed with `SocketTimeout` when
//! the inspection is accepted; any `IsolationViolation` means the committed
//! verifier rejected the real engine output.

use std::path::PathBuf;
use std::time::Duration;

use axiom_runtime::{
    CheckStatus, DoctorReport, Platform, RuntimeManager, SandboxMode, SandboxSpec, StdRunner,
    parse_inspection, verify_inspection,
};

fn env_path(name: &str) -> PathBuf {
    PathBuf::from(std::env::var(name).unwrap_or_else(|_| panic!("missing env {name}")))
}

fn main() {
    let image = std::env::var("AXIOM_ISOLATION_TEST_IMAGE").expect("AXIOM_ISOLATION_TEST_IMAGE");
    let seccomp = env_path("AXIOM_SECCOMP_PROFILE");
    let work = env_path("AXIOM_PROBE_DIR");
    std::fs::create_dir_all(&work).expect("create probe dir");
    let model = work.join("fake-model.gguf");
    std::fs::write(&model, vec![0u8; 4096]).expect("write fake weights");
    let ipc = work.join("ipc");
    std::fs::create_dir_all(&ipc).expect("create ipc dir");
    let name = format!("axiom-probe-{}", std::process::id());

    let spec = SandboxSpec {
        container_name: name.clone(),
        image: image.clone(),
        model_path: model.clone(),
        ipc_socket_dir: ipc.clone(),
        seccomp_profile: seccomp.clone(),
        container_uid: 65534,
        memory_bytes: 268_435_456,
        cpu_millis: 1_000,
        pids_limit: 63,
        tmpfs_bytes: 16 * 1024 * 1024,
        mode: SandboxMode::Cpu,
    };
    println!("== axiom-runtime real-engine probe ==");
    println!("platform_detect={:?}", Platform::detect());
    println!("container_name={name}");
    println!("image={image}");
    println!("model_path={} (fake 4096-byte payload)", model.display());
    println!("seccomp_profile={}", seccomp.display());
    println!("spec.validate()={:?}", spec.validate());

    let plan = spec.build_run_plan().expect("build_run_plan");
    println!("--- committed command plan ---");
    println!("program={}", plan.program);
    for arg in &plan.args {
        println!("arg={arg}");
    }

    // Phase A: execute the committed plan on the real engine, then apply the
    // committed engine-truth verifier to the real `podman inspect` output.
    let child = std::process::Command::new(&plan.program)
        .args(&plan.args)
        .env("PATH", std::env::var("PATH").unwrap_or_default())
        .env("HOME", std::env::var("HOME").unwrap_or_default())
        .env(
            "XDG_RUNTIME_DIR",
            std::env::var("XDG_RUNTIME_DIR").unwrap_or_default(),
        )
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("spawn podman run");
    let out = child.wait_with_output().expect("wait podman run");
    println!("--- real engine run ---");
    println!("podman_run_success={}", out.status.success());
    println!(
        "podman_run_stdout={}",
        String::from_utf8_lossy(&out.stdout).trim()
    );
    println!(
        "podman_run_stderr={}",
        String::from_utf8_lossy(&out.stderr).trim()
    );
    std::thread::sleep(Duration::from_millis(1200));
    let inspect = std::process::Command::new("podman")
        .args(["inspect", &name])
        .output()
        .expect("podman inspect");
    println!("podman_inspect_success={}", inspect.status.success());
    let inspect_text = String::from_utf8_lossy(&inspect.stdout).to_string();
    if !inspect_text.is_empty() {
        std::fs::write(work.join("real-inspect.json"), &inspect_text).expect("save inspect json");
        println!(
            "inspect_json_saved={}",
            work.join("real-inspect.json").display()
        );
        match parse_inspection(inspect_text.as_bytes()) {
            Ok(parsed) => {
                println!("parse_inspection=OK");
                println!("parse_inspection.cap_drop={:?}", parsed.cap_drop);
                println!("parse_inspection.security_opts={:?}", parsed.security_opts);
                println!("parse_inspection.network_mode={:?}", parsed.network_mode);
                println!("parse_inspection.readonly_rootfs={:?}", parsed.readonly_rootfs);
                println!("parse_inspection.privileged={:?}", parsed.privileged);
                println!("parse_inspection.pids_limit={:?}", parsed.pids_limit);
                println!("parse_inspection.memory={:?}", parsed.memory);
                println!("parse_inspection.memory_swap={:?}", parsed.memory_swap);
                println!("parse_inspection.nano_cpus={:?}", parsed.nano_cpus);
                println!("parse_inspection.user={:?}", parsed.user);
                println!("parse_inspection.device_count={:?}", parsed.device_count);
                println!("parse_inspection.mounts={:?}", parsed.mounts);
                println!("parse_inspection.env_names={:?}", parsed.env_names);
                match verify_inspection(&spec, &parsed) {
                    Ok(()) => println!("verify_inspection=OK"),
                    Err(error) => println!("verify_inspection=ERR {error:?} ({error})"),
                }
                // Diagnostic only: the alpine probe image has no llama-server
                // binary, so the container exits and the real verifier stops at
                // its first check ("container is not running"). On a real
                // llama.cpp image State.Running would be true; re-run the same
                // committed verifier over the SAME real engine JSON with only
                // that flag overridden to expose the next property the
                // committed parser/verifier would evaluate.
                let mut live_case = parsed.clone();
                live_case.running = true;
                println!(
                    "verify_inspection_diagnostic_live={:?}",
                    verify_inspection(&spec, &live_case)
                );
            }
            Err(error) => println!("parse_inspection=ERR {error:?} ({error})"),
        }
    }
    let _ = std::process::Command::new("podman")
        .args(["rm", "-f", &name])
        .output();
    println!("cleanup_manual_container=done");

    // Phase B: committed fail-closed lifecycle on the real engine.
    let manager = RuntimeManager::with_runner(
        spec,
        StdRunner,
        Platform::Linux,
        Duration::from_secs(3),
    )
    .expect("RuntimeManager::with_runner");
    let report: DoctorReport = manager.doctor();
    println!("--- doctor() on real host ---");
    println!(
        "doctor_overall={:?}",
        report
            .checks
            .iter()
            .fold(CheckStatus::Pass, |acc, c| acc.max(c.status))
    );
    for check in &report.checks {
        println!(
            "doctor_check name={} status={:?} detail={}",
            check.name, check.status, check.detail
        );
    }
    println!("--- start() (short socket timeout) ---");
    match manager.start() {
        Ok(handle) => {
            println!(
                "start=UNEXPECTED_SUCCESS container={} socket={}",
                handle.container_name,
                handle.socket_path.display()
            );
            let _ = manager.stop(&handle);
        }
        Err(error) => println!("start=FAILED_CLOSED {error:?} ({error})"),
    }
    println!("--- leftover containers ---");
    let ps = std::process::Command::new("podman")
        .args(["ps", "-a", "--format", "{{.Names}}"])
        .output()
        .expect("podman ps");
    println!("{}", String::from_utf8_lossy(&ps.stdout).trim());
    println!("== probe done ==");
}
