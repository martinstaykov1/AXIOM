# AXIOM verification gates

Generated: 2026-12-11T20:19:11.7126209Z  
Commit: `da107bbd6c2fc12e166f4d31f7d5ccb1cee6b508` (dirty: True)  
Host: Microsoft Windows 10.0.26300   Rust: rustc 1.99.0 (b940084d7 2026-09-28)  Python: Python 3.12.10  

| Gate | Status | Command | Duration (s) |
|---|---|---|---|
| fmt | **PASS** | `cargo fmt --all -- --check` | 0.14 |
| clippy | **PASS** | `cargo clippy --workspace --all-targets -- -D warnings` | 0.37 |
| tests | **PASS** | `cargo test --workspace --locked` | 0.94 |
| release-build | **PASS** | `cargo build --workspace --release --locked` | 6.35 |
| cargo-audit | **PASS** | `cargo audit` | 2.16 |
| cargo-deny | **PASS** | `cargo deny check` | 1.22 |
| tlc-axiom | **PASS** | `formal/run_axiom.ps1` | 127.16 |
| tlc-smoke | **PASS** | `formal/smoke/run_smoke.ps1` | 9.29 |
| tlc-conformance | **UNVERIFIED** | `cargo test -p axiom-broker --test formal_conformance --locked` |  |
| lab-policy | **PASS** | `cargo test -p axiom-policy --test lab_policy --locked` | 1.86 |
| python-tests | **UNVERIFIED** | `python -m pytest guard sdk/python` |  |
| os-isolation | **BLOCKED** | `sudo scripts/os_isolation_test.sh` |  |
| fuzz-smoke | **BLOCKED** | `cargo fuzz run ...` |  |
| benchmarks | **UNVERIFIED** | `scripts/run_benchmarks.ps1` |  |
| docs | **PASS** | `required-documents check` | 0.01 |

## Non-PASS gates and reasons

### tlc-conformance - UNVERIFIED

Reason: trace-conformance tests not implemented yet (Round 3 task)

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

