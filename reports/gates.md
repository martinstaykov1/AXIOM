# AXIOM verification gates

Generated: 2026-12-11T21:54:50.3020658Z  
Commit: `b1468da9d694d9348ef623d579fff100f9f61153` (dirty: False)  
Host: Microsoft Windows 10.0.26300   Rust: rustc 1.99.0 (b940084d7 2026-09-28)  Python: Python 3.12.10  

| Gate | Status | Command | Duration (s) |
|---|---|---|---|
| fmt | **PASS** | `cargo fmt --all -- --check` | 0.24 |
| clippy | **PASS** | `cargo clippy --workspace --all-targets -- -D warnings` | 0.31 |
| tests | **PASS** | `cargo test --workspace --locked` | 22.48 |
| release-build | **PASS** | `cargo build --workspace --release --locked` | 0.2 |
| cargo-audit | **PASS** | `cargo audit` | 2.29 |
| cargo-deny | **PASS** | `cargo deny check` | 1.2 |
| tlc-axiom | **PASS** | `formal/run_axiom.ps1` | 126.12 |
| tlc-smoke | **PASS** | `formal/smoke/run_smoke.ps1` | 8.94 |
| tlc-conformance | **PASS** | `cargo test -p axiom-broker --test formal_conformance --locked` | 16.49 |
| lab-policy | **PASS** | `cargo test -p axiom-policy --test lab_policy --locked` | 0.13 |
| python-tests | **PASS** | `python -m pytest guard/tests sdk/python/tests -q` | 24.14 |
| dashboard-static | **PASS** | `python dashboard/tests/static_check.py` | 0.04 |
| guard-real-model | **PASS** | `python guard/smoke_real_model.py` | 18 |
| os-isolation | **BLOCKED** | `sudo scripts/os_isolation_test.sh` |  |
| fuzz-smoke | **BLOCKED** | `cargo +nightly fuzz run action_proposal -- -max_total_time=30` |  |
| parser-robustness | **PASS** | `PROPTEST_CASES=5000 cargo test -p axiom-core -p axiom-policy --test properties --locked` | 17.38 |
| gateway-e2e | **PASS** | `scripts/e2e_gateway.ps1` | 0.86 |
| benchmarks | **PASS** | `scripts/run_benchmarks.ps1` | 0.65 |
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

