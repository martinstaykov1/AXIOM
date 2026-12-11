# AXIOM verification gates

Generated: 2026-12-11T21:34:24.4522689Z  
Commit: `f3bc523e08133cb86b6139c61f03b25f6b478cba` (dirty: False)  
Host: Microsoft Windows 10.0.26300   Rust: rustc 1.99.0 (b940084d7 2026-09-28)  Python: Python 3.12.10  

| Gate | Status | Command | Duration (s) |
|---|---|---|---|
| fmt | **PASS** | `cargo fmt --all -- --check` | 0.22 |
| clippy | **PASS** | `cargo clippy --workspace --all-targets -- -D warnings` | 0.31 |
| tests | **PASS** | `cargo test --workspace --locked` | 22.12 |
| release-build | **PASS** | `cargo build --workspace --release --locked` | 0.19 |
| cargo-audit | **PASS** | `cargo audit` | 2.25 |
| cargo-deny | **PASS** | `cargo deny check` | 1.6 |
| tlc-axiom | **PASS** | `formal/run_axiom.ps1` | 126.23 |
| tlc-smoke | **PASS** | `formal/smoke/run_smoke.ps1` | 8.95 |
| tlc-conformance | **PASS** | `cargo test -p axiom-broker --test formal_conformance --locked` | 16.5 |
| lab-policy | **PASS** | `cargo test -p axiom-policy --test lab_policy --locked` | 0.13 |
| python-tests | **PASS** | `python -m pytest guard/tests sdk/python/tests -q` | 24.62 |
| dashboard-static | **PASS** | `python dashboard/tests/static_check.py` | 0.05 |
| guard-real-model | **PASS** | `python guard/smoke_real_model.py` | 17.55 |
| os-isolation | **BLOCKED** | `sudo scripts/os_isolation_test.sh` |  |
| fuzz-smoke | **BLOCKED** | `cargo +nightly fuzz run action_proposal -- -max_total_time=30` |  |
| parser-robustness | **PASS** | `PROPTEST_CASES=5000 cargo test -p axiom-core -p axiom-policy --test properties --locked` | 17.28 |
| benchmarks | **UNVERIFIED** | `scripts/run_benchmarks.ps1` |  |
| docs | **PASS** | `required-documents check` | 0 |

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

