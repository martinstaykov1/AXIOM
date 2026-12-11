# AXIOM verification gates

Generated: 2026-12-11T20:51:37.1830711Z  
Commit: `004438191fc345f46387e6f807b63efb61855784` (dirty: True)  
Host: Microsoft Windows 10.0.26300   Rust: rustc 1.99.0 (b940084d7 2026-09-28)  Python: Python 3.12.10  

| Gate | Status | Command | Duration (s) |
|---|---|---|---|
| fmt | **PASS** | `cargo fmt --all -- --check` | 0.18 |
| clippy | **PASS** | `cargo clippy --workspace --all-targets -- -D warnings` | 0.32 |
| tests | **PASS** | `cargo test --workspace --locked` | 22.37 |
| release-build | **PASS** | `cargo build --workspace --release --locked` | 11.06 |
| cargo-audit | **PASS** | `cargo audit` | 2.29 |
| cargo-deny | **PASS** | `cargo deny check` | 1.18 |
| tlc-axiom | **PASS** | `formal/run_axiom.ps1` | 127.48 |
| tlc-smoke | **PASS** | `formal/smoke/run_smoke.ps1` | 9.02 |
| tlc-conformance | **PASS** | `cargo test -p axiom-broker --test formal_conformance --locked` | 21.22 |
| lab-policy | **PASS** | `cargo test -p axiom-policy --test lab_policy --locked` | 1.68 |
| python-tests | **UNVERIFIED** | `python -m pytest guard sdk/python` |  |
| os-isolation | **BLOCKED** | `sudo scripts/os_isolation_test.sh` |  |
| fuzz-smoke | **BLOCKED** | `cargo +nightly fuzz run action_proposal -- -max_total_time=30` |  |
| parser-robustness | **PASS** | `PROPTEST_CASES=5000 cargo test -p axiom-core -p axiom-policy --test properties --locked` | 20.4 |
| benchmarks | **UNVERIFIED** | `scripts/run_benchmarks.ps1` |  |
| docs | **PASS** | `required-documents check` | 0.01 |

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

