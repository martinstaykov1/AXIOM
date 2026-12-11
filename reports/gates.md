# AXIOM verification gates

Generated: 2026-12-11T19:41:54.1434891Z  
Commit: `e5b8450280004a03c4ddbd893a570ee4c65506ef` (dirty: True)  
Host: Microsoft Windows 10.0.26300   Rust: rustc 1.99.0 (b940084d7 2026-09-28)  Python: Python 3.12.10  

| Gate | Status | Command | Duration (s) |
|---|---|---|---|
| fmt | **PASS** | `cargo fmt --all -- --check` | 0.14 |
| clippy | **PASS** | `cargo clippy --workspace --all-targets -- -D warnings` | 0.46 |
| tests | **PASS** | `cargo test --workspace --locked` | 1.94 |
| release-build | **PASS** | `cargo build --workspace --release --locked` | 0.23 |
| cargo-audit | **PASS** | `cargo audit` | 2.26 |
| cargo-deny | **PASS** | `cargo deny check` | 1.28 |
| tlc-axiom | **UNVERIFIED** | `formal/run_axiom.ps1` |  |
| tlc-smoke | **PASS** | `formal/smoke/run_smoke.ps1` | 9.63 |
| lab-policy | **PASS** | `cargo test -p axiom-policy --test lab_policy --locked` | 0.15 |
| python-tests | **UNVERIFIED** | `python -m pytest guard sdk/python` |  |
| os-isolation | **BLOCKED** | `sudo scripts/os_isolation_test.sh` |  |
| fuzz-smoke | **BLOCKED** | `cargo fuzz run ...` |  |
| benchmarks | **UNVERIFIED** | `scripts/run_benchmarks.ps1` |  |
| docs | **PASS** | `required-documents check` | 0.01 |

## Non-PASS gates and reasons

### tlc-axiom - UNVERIFIED

Reason: formal/Axiom.tla not implemented yet (Phase 1/2 work in progress)

### python-tests - UNVERIFIED

Reason: no Python tests implemented yet (Phases 6-7)

### os-isolation - BLOCKED

Reason: rootless Podman + Linux namespaces are unavailable on this Windows host; run on Ubuntu 24.04/WSL2

### fuzz-smoke - BLOCKED

Reason: fuzz targets not implemented yet (Phase 2 follow-up)

### benchmarks - UNVERIFIED

Reason: benchmark harness not implemented yet (Phase 9)

## Reproduce

```powershell
pwsh -File scripts/verify.ps1
```

