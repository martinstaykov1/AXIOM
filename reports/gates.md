# AXIOM verification gates

Generated: 2026-12-11T21:30:00.6592830Z  
Commit: `baee7cfc39dfd249f727c8d4f4d5c2d39add0deb` (dirty: True)  
Host: Microsoft Windows 10.0.26300   Rust: rustc 1.99.0 (b940084d7 2026-09-28)  Python: Python 3.12.10  

| Gate | Status | Command | Duration (s) |
|---|---|---|---|
| fmt | **PASS** | `cargo fmt --all -- --check` | 0.22 |
| clippy | **PASS** | `cargo clippy --workspace --all-targets -- -D warnings` | 0.27 |
| tests | **PASS** | `cargo test --workspace --locked` | 28.47 |
| release-build | **PASS** | `cargo build --workspace --release --locked` | 8.82 |
| cargo-audit | **PASS** | `cargo audit` | 2.25 |
| cargo-deny | **PASS** | `cargo deny check` | 1.03 |
| tlc-axiom | **PASS** | `formal/run_axiom.ps1` | 125.78 |
| tlc-smoke | **PASS** | `formal/smoke/run_smoke.ps1` | 8.93 |
| tlc-conformance | **PASS** | `cargo test -p axiom-broker --test formal_conformance --locked` | 17.78 |
| lab-policy | **PASS** | `cargo test -p axiom-policy --test lab_policy --locked` | 0.14 |
| python-tests | **PASS** | `python -m pytest guard/tests sdk/python/tests -q` | 24.75 |
| dashboard-static | **PASS** | `python dashboard/tests/static_check.py` | 0.05 |
| guard-real-model | **PASS** | `python guard/smoke_real_model.py` | 18.15 |
| os-isolation | **BLOCKED** | `sudo scripts/os_isolation_test.sh` |  |
| fuzz-smoke | **BLOCKED** | `cargo +nightly fuzz run action_proposal -- -max_total_time=30` |  |
| parser-robustness | **PASS** | `PROPTEST_CASES=5000 cargo test -p axiom-core -p axiom-policy --test properties --locked` | 17.87 |
| benchmarks | **UNVERIFIED** | `scripts/run_benchmarks.ps1` |  |
| docs | **PASS** | `required-documents check` | 0.01 |

## Non-PASS gates and reasons

### os-isolation - BLOCKED

Reason: rootless Podman + Linux namespaces are unavailable on this Windows host; run on Ubuntu 24.04/WSL2

### fuzz-smoke - BLOCKED

Reason: cargo-fuzz runtime unavailable on this host: libfuzzer-sys requires MSVC on Windows and ASan is unsupported for x86_64-pc-windows-gnu (no MSVC linker installed); targets committed and runnable on Linux/MSVC (fuzz/README.md)

### benchmarks - UNVERIFIED

Reason: benchmark harness not implemented yet (Phase 9)

## Reproduce

```powershell
pwsh -File scripts/verify.ps1
```

