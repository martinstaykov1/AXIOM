# AXIOM verification gates

Generated: 2026-12-11T20:55:42.1607455Z  
Commit: `420cb5ce53dc0c16465c5f20be62a4b0bccba2ff` (dirty: False)  
Host: Microsoft Windows 10.0.26300   Rust: rustc 1.99.0 (b940084d7 2026-09-28)  Python: Python 3.12.10  

| Gate | Status | Command | Duration (s) |
|---|---|---|---|
| fmt | **PASS** | `cargo fmt --all -- --check` | 0.2 |
| clippy | **PASS** | `cargo clippy --workspace --all-targets -- -D warnings` | 0.33 |
| tests | **PASS** | `cargo test --workspace --locked` | 21.96 |
| release-build | **PASS** | `cargo build --workspace --release --locked` | 0.22 |
| cargo-audit | **PASS** | `cargo audit` | 2.23 |
| cargo-deny | **PASS** | `cargo deny check` | 1.18 |
| tlc-axiom | **PASS** | `formal/run_axiom.ps1` | 127.62 |
| tlc-smoke | **PASS** | `formal/smoke/run_smoke.ps1` | 9.01 |
| tlc-conformance | **PASS** | `cargo test -p axiom-broker --test formal_conformance --locked` | 17.78 |
| lab-policy | **PASS** | `cargo test -p axiom-policy --test lab_policy --locked` | 0.14 |
| python-tests | **UNVERIFIED** | `python -m pytest guard sdk/python` |  |
| os-isolation | **BLOCKED** | `sudo scripts/os_isolation_test.sh` |  |
| fuzz-smoke | **BLOCKED** | `cargo +nightly fuzz run action_proposal -- -max_total_time=30` |  |
| parser-robustness | **PASS** | `PROPTEST_CASES=5000 cargo test -p axiom-core -p axiom-policy --test properties --locked` | 18.99 |
| benchmarks | **UNVERIFIED** | `scripts/run_benchmarks.ps1` |  |
| docs | **PASS** | `required-documents check` | 0 |

## Non-PASS gates and reasons

### python-tests - UNVERIFIED

Reason: no Python tests implemented yet (Phases 6-7)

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

