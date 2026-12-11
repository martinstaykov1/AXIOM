# AXIOM verification gates

Generated: 2026-12-11T21:50:43.3635435Z  
Commit: `628fbb18e0e23583b8a71c697532eb1f0a0dd331` (dirty: True)  
Host: Microsoft Windows 10.0.26300   Rust: rustc 1.99.0 (b940084d7 2026-09-28)  Python: Python 3.12.10  

| Gate | Status | Command | Duration (s) |
|---|---|---|---|
| fmt | **PASS** | `cargo fmt --all -- --check` | 0.24 |
| clippy | **PASS** | `cargo clippy --workspace --all-targets -- -D warnings` | 0.32 |
| tests | **PASS** | `cargo test --workspace --locked` | 22.16 |
| release-build | **PASS** | `cargo build --workspace --release --locked` | 0.2 |
| cargo-audit | **PASS** | `cargo audit` | 2.1 |
| cargo-deny | **PASS** | `cargo deny check` | 1.33 |
| tlc-axiom | **PASS** | `formal/run_axiom.ps1` | 125.89 |
| tlc-smoke | **PASS** | `formal/smoke/run_smoke.ps1` | 8.95 |
| tlc-conformance | **PASS** | `cargo test -p axiom-broker --test formal_conformance --locked` | 16.67 |
| lab-policy | **PASS** | `cargo test -p axiom-policy --test lab_policy --locked` | 0.13 |
| python-tests | **PASS** | `python -m pytest guard/tests sdk/python/tests -q` | 24.66 |
| dashboard-static | **PASS** | `python dashboard/tests/static_check.py` | 0.05 |
| guard-real-model | **PASS** | `python guard/smoke_real_model.py` | 18.04 |
| os-isolation | **BLOCKED** | `sudo scripts/os_isolation_test.sh` |  |
| fuzz-smoke | **BLOCKED** | `cargo +nightly fuzz run action_proposal -- -max_total_time=30` |  |
| parser-robustness | **PASS** | `PROPTEST_CASES=5000 cargo test -p axiom-core -p axiom-policy --test properties --locked` | 17.09 |
| gateway-e2e | **PASS** | `scripts/e2e_gateway.ps1` | 0.83 |
| benchmarks | **PASS** | `scripts/run_benchmarks.ps1` | 0.67 |
| docs | **PASS** | `required-documents check` | 0.02 |

## Non-PASS gates and reasons

### os-isolation - BLOCKED

Reason: rootless Podman + Linux namespaces are unavailable on this Windows host; run on Ubuntu 24.04/WSL2

### fuzz-smoke - BLOCKED

Reason: cargo-fuzz runtime unavailable on this host: libfuzzer-sys requires MSVC on Windows and ASan is unsupported for x86_64-pc-windows-gnu (no MSVC linker installed); targets committed and runnable on Linux/MSVC (fuzz/README.md)

## Reproduce

```powershell
pwsh -File scripts/verify.ps1
```

