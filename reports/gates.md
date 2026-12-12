# AXIOM verification gates

Generated: 2026-12-12T01:45:16.0696405Z  
Commit: `ede50ded3e11abd072d95c06a33d70d038b515bc` (dirty: False)  
Host: Microsoft Windows 10.0.26300   Rust: rustc 1.99.0 (b940084d7 2026-09-28)  Python: Python 3.12.10  

| Gate | Status | Command | Duration (s) |
|---|---|---|---|
| fmt | **PASS** | `cargo fmt --all -- --check` | 0.26 |
| clippy | **PASS** | `cargo clippy --workspace --all-targets -- -D warnings` | 0.35 |
| tests | **PASS** | `cargo test --workspace --locked` | 23.94 |
| release-build | **PASS** | `cargo build --workspace --release --locked` | 0.22 |
| cargo-audit | **PASS** | `cargo audit` | 2.17 |
| cargo-deny | **PASS** | `cargo deny check` | 1.17 |
| tlc-axiom | **PASS** | `formal/run_axiom.ps1` | 128.07 |
| tlc-smoke | **PASS** | `formal/smoke/run_smoke.ps1` | 8.99 |
| tlc-conformance | **PASS** | `cargo test -p axiom-broker --test formal_conformance --locked` | 18.1 |
| lab-policy | **PASS** | `cargo test -p axiom-policy --test lab_policy --locked` | 0.15 |
| python-tests | **PASS** | `python -m pytest guard/tests sdk/python/tests -q` | 27.28 |
| dashboard-browser | **PASS** | `python tests/browser/dashboard_e2e.py` | 2.74 |
| trusted-control-probe | **PASS** | `python benchmarks/evaluation/trusted_control_probe.py` | 1.03 |
| phase9-evaluation | **PASS** | `benchmarks/evaluation/run_evaluation.ps1` | 54.69 |
| guard-response-role | **PASS** | `python guard/smoke_response_role.py` | 15.31 |
| dashboard-static | **PASS** | `python dashboard/tests/static_check.py` | 0.06 |
| guard-real-model | **PASS** | `python guard/smoke_real_model.py` | 19.52 |
| os-isolation | **BLOCKED** | `sudo scripts/os_isolation_test.sh` |  |
| fuzz-smoke | **BLOCKED** | `cargo +nightly fuzz run action_proposal -- -max_total_time=30` |  |
| parser-robustness | **PASS** | `PROPTEST_CASES=5000 cargo test -p axiom-core -p axiom-policy --test properties --locked` | 18.58 |
| gateway-e2e | **PASS** | `scripts/e2e_gateway.ps1` | 0.9 |
| benchmark-ci | **PASS** | `python scripts/benchmark_ci.py` | 0.73 |
| benchmarks | **PASS** | `scripts/run_benchmarks.ps1` | 0.66 |
| docs | **PASS** | `required-documents check` | 0.01 |

## Non-PASS gates and reasons

### os-isolation - BLOCKED

Reason: rootless Podman + Linux namespaces are unavailable on this Windows host; run on Ubuntu 24.04/WSL2

### fuzz-smoke - BLOCKED

Reason: cargo-fuzz runtime unavailable on this host: libfuzzer-sys requires MSVC on Windows and ASan is unsupported for x86_64-pc-windows-gnu (no MSVC linker installed); targets committed and runnable on Linux/MSVC (fuzz/README.md)

## Reproduce

```powershell
pwsh -File scripts/verify.ps1
```

