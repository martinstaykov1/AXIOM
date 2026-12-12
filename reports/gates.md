# AXIOM verification gates

Generated: 2026-12-12T01:01:49.7916327Z  
Commit: `8d207edf888aac06d2d9bb94d33cdf67dc084e01` (dirty: False)  
Host: Microsoft Windows 10.0.26300   Rust: rustc 1.99.0 (b940084d7 2026-09-28)  Python: Python 3.12.10  

| Gate | Status | Command | Duration (s) |
|---|---|---|---|
| fmt | **PASS** | `cargo fmt --all -- --check` | 0.27 |
| clippy | **PASS** | `cargo clippy --workspace --all-targets -- -D warnings` | 0.33 |
| tests | **PASS** | `cargo test --workspace --locked` | 23.87 |
| release-build | **PASS** | `cargo build --workspace --release --locked` | 0.22 |
| cargo-audit | **PASS** | `cargo audit` | 2.24 |
| cargo-deny | **PASS** | `cargo deny check` | 1.49 |
| tlc-axiom | **PASS** | `formal/run_axiom.ps1` | 127.64 |
| tlc-smoke | **PASS** | `formal/smoke/run_smoke.ps1` | 8.99 |
| tlc-conformance | **PASS** | `cargo test -p axiom-broker --test formal_conformance --locked` | 17.93 |
| lab-policy | **PASS** | `cargo test -p axiom-policy --test lab_policy --locked` | 0.14 |
| python-tests | **PASS** | `python -m pytest guard/tests sdk/python/tests -q` | 26.99 |
| dashboard-browser | **PASS** | `python tests/browser/dashboard_e2e.py` | 2.81 |
| phase9-evaluation | **PASS** | `benchmarks/evaluation/run_evaluation.ps1` | 54.03 |
| guard-response-role | **PASS** | `python guard/smoke_response_role.py` | 15.8 |
| dashboard-static | **PASS** | `python dashboard/tests/static_check.py` | 0.06 |
| guard-real-model | **PASS** | `python guard/smoke_real_model.py` | 19.82 |
| os-isolation | **BLOCKED** | `sudo scripts/os_isolation_test.sh` |  |
| fuzz-smoke | **BLOCKED** | `cargo +nightly fuzz run action_proposal -- -max_total_time=30` |  |
| parser-robustness | **PASS** | `PROPTEST_CASES=5000 cargo test -p axiom-core -p axiom-policy --test properties --locked` | 18.84 |
| gateway-e2e | **PASS** | `scripts/e2e_gateway.ps1` | 0.94 |
| benchmarks | **PASS** | `scripts/run_benchmarks.ps1` | 0.67 |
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

