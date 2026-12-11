# AXIOM verification gates

Generated: 2026-12-11T19:36:27.8795565Z  
Commit: `UNBORN` (dirty: True)  
Host: Microsoft Windows 10.0.26300   Rust: rustc 1.99.0 (b940084d7 2026-09-28)  Python: Python 3.12.10  

| Gate | Status | Command | Duration (s) |
|---|---|---|---|
| fmt | **PASS** | `cargo fmt --all -- --check` | 0.15 |
| clippy | **PASS** | `cargo clippy --workspace --all-targets -- -D warnings` | 0.39 |
| tests | **PASS** | `cargo test --workspace --locked` | 0.79 |
| release-build | **UNVERIFIED** | `cargo build --workspace --release --locked` |  |
| cargo-audit | **PASS** | `cargo audit` | 3.27 |
| cargo-deny | **BLOCKED** | `cargo deny check` |  |
| tlc-axiom | **UNVERIFIED** | `formal/run_axiom.ps1` |  |
| tlc-smoke | **PASS** | `formal/smoke/run_smoke.ps1` | 9.61 |
| lab-policy | **PASS** | `cargo test -p axiom-policy --test lab_policy --locked` | 3.33 |
| python-tests | **UNVERIFIED** | `python -m pytest guard sdk/python` |  |
| os-isolation | **BLOCKED** | `sudo scripts/os_isolation_test.sh` |  |
| fuzz-smoke | **BLOCKED** | `cargo fuzz run ...` |  |
| benchmarks | **UNVERIFIED** | `scripts/run_benchmarks.ps1` |  |
| docs | **PASS** | `required-documents check` | 0.03 |

## Non-PASS gates and reasons

### release-build - UNVERIFIED

Reason: skipped in -Quick mode; run full verification

### cargo-deny - BLOCKED

Reason: cargo-deny not installed (cargo install cargo-deny --locked)

### tlc-axiom - UNVERIFIED

Reason: formal/Axiom.tla not implemented yet (Phase 1/2 work in progress)

### python-tests - UNVERIFIED

Reason: no Python tests implemented yet (Phases 6-7)

### os-isolation - BLOCKED

Reason: rootless Podman + Linux namespaces are unavailable on this Windows host; run on Ubuntu 24.04/WSL2

### fuzz-smoke - BLOCKED

Reason: cargo-fuzz not installed

### benchmarks - UNVERIFIED

Reason: benchmark harness not implemented yet (Phase 9)

## Reproduce

```powershell
pwsh -File scripts/verify.ps1
```

