# AXIOM verification gates

Generated: 2026-12-12T02:45:52.0310839Z  
Commit: `c398ec1243a8c46e89ae16ae020a2142c6cc0528` (dirty: False)  
Host: Microsoft Windows 10.0.26300   Rust: rustc 1.99.0 (b940084d7 2026-09-28)  Python: Python 3.12.10  

| Gate | Status | Command | Duration (s) |
|---|---|---|---|
| fmt | **PASS** | `cargo fmt --all -- --check` | 0.24 |
| clippy | **PASS** | `cargo clippy --workspace --all-targets -- -D warnings` | 0.32 |
| tests | **PASS** | `cargo test --workspace --locked` | 22.27 |
| release-build | **PASS** | `cargo build --workspace --release --locked` | 0.2 |
| cargo-audit | **PASS** | `cargo audit` | 1.42 |
| cargo-deny | **PASS** | `cargo deny check` | 1.37 |
| tlc-axiom | **PASS** | `formal/run_axiom.ps1` | 125.88 |
| tlc-smoke | **PASS** | `formal/smoke/run_smoke.ps1` | 8.95 |
| tlc-conformance | **PASS** | `cargo test -p axiom-broker --test formal_conformance --locked` | 16.67 |
| lab-policy | **PASS** | `cargo test -p axiom-policy --test lab_policy --locked` | 0.13 |
| python-tests | **PASS** | `python -m pytest guard/tests sdk/python/tests -q` | 26.49 |
| dashboard-browser | **PASS** | `python tests/browser/dashboard_e2e.py` | 2.69 |
| trusted-control-probe | **PASS** | `python benchmarks/evaluation/trusted_control_probe.py` | 0.91 |
| phase9-evaluation | **PASS** | `benchmarks/evaluation/run_evaluation.ps1` | 51.16 |
| guard-response-role | **PASS** | `python guard/smoke_response_role.py` | 14.08 |
| dashboard-static | **PASS** | `python dashboard/tests/static_check.py` | 0.05 |
| guard-real-model | **PASS** | `python guard/smoke_real_model.py` | 17.65 |
| os-isolation | **PASS** | `wsl.exe -d Ubuntu-24.04 -u axiom -- bash /mnt/c/Users/marti/Downloads/dfg/deploy/wsl/run-isolation-gate.sh` | 12.47 |
| fuzz-smoke | **BLOCKED** | `cargo +nightly fuzz run action_proposal -- -max_total_time=30` |  |
| parser-robustness | **PASS** | `PROPTEST_CASES=5000 cargo test -p axiom-core -p axiom-policy --test properties --locked` | 17.74 |
| gateway-e2e | **PASS** | `scripts/e2e_gateway.ps1` | 0.87 |
| benchmark-ci | **PASS** | `python scripts/benchmark_ci.py` | 0.65 |
| benchmarks | **PASS** | `scripts/run_benchmarks.ps1` | 0.63 |
| evidence-consistency | **PASS** | `python scripts/check_evidence.py` | 0.08 |
| docs | **PASS** | `required-documents check` | 0.01 |

## Non-PASS gates and reasons

### fuzz-smoke - BLOCKED

Reason: cargo-fuzz runtime unavailable on this host: libfuzzer-sys requires MSVC on Windows and ASan is unsupported for x86_64-pc-windows-gnu (no MSVC linker installed); targets committed and runnable on Linux/MSVC (fuzz/README.md)

## Reproduce

```powershell
pwsh -File scripts/verify.ps1
```

