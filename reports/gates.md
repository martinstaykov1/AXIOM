# AXIOM verification gates

Generated: 2026-12-12T01:19:16.9591101Z  
Commit: `f5cd5eff280832f88bc6f2c830d0c4628429941f` (dirty: False)  
Host: Microsoft Windows 10.0.26300   Rust: rustc 1.99.0 (b940084d7 2026-09-28)  Python: Python 3.12.10  

| Gate | Status | Command | Duration (s) |
|---|---|---|---|
| fmt | **PASS** | `cargo fmt --all -- --check` | 0.27 |
| clippy | **PASS** | `cargo clippy --workspace --all-targets -- -D warnings` | 0.35 |
| tests | **PASS** | `cargo test --workspace --locked` | 24.01 |
| release-build | **PASS** | `cargo build --workspace --release --locked` | 0.23 |
| cargo-audit | **PASS** | `cargo audit` | 2.1 |
| cargo-deny | **PASS** | `cargo deny check` | 1.15 |
| tlc-axiom | **PASS** | `formal/run_axiom.ps1` | 127.77 |
| tlc-smoke | **PASS** | `formal/smoke/run_smoke.ps1` | 9.16 |
| tlc-conformance | **PASS** | `cargo test -p axiom-broker --test formal_conformance --locked` | 18.27 |
| lab-policy | **PASS** | `cargo test -p axiom-policy --test lab_policy --locked` | 0.16 |
| python-tests | **PASS** | `python -m pytest guard/tests sdk/python/tests -q` | 27.21 |
| dashboard-browser | **PASS** | `python tests/browser/dashboard_e2e.py` | 2.76 |
| trusted-control-probe | **PASS** | `python benchmarks/evaluation/trusted_control_probe.py` | 0.98 |
| phase9-evaluation | **PASS** | `benchmarks/evaluation/run_evaluation.ps1` | 54.1 |
| guard-response-role | **PASS** | `python guard/smoke_response_role.py` | 15.98 |
| dashboard-static | **PASS** | `python dashboard/tests/static_check.py` | 0.05 |
| guard-real-model | **PASS** | `python guard/smoke_real_model.py` | 20.05 |
| os-isolation | **BLOCKED** | `sudo scripts/os_isolation_test.sh` |  |
| fuzz-smoke | **BLOCKED** | `cargo +nightly fuzz run action_proposal -- -max_total_time=30` |  |
| parser-robustness | **PASS** | `PROPTEST_CASES=5000 cargo test -p axiom-core -p axiom-policy --test properties --locked` | 19.13 |
| gateway-e2e | **PASS** | `scripts/e2e_gateway.ps1` | 0.98 |
| benchmarks | **PASS** | `scripts/run_benchmarks.ps1` | 0.69 |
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

