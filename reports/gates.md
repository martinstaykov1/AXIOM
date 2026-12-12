# AXIOM verification gates

Generated: 2026-12-12T03:40:29.3284026Z  
Commit: `f27b9818c8d8858b4afaa881124c5217a35e45ed` (dirty: True)  
Host: Microsoft Windows 10.0.26300   Rust: rustc 1.99.0 (b940084d7 2026-09-28)  Python: Python 3.12.10  

| Gate | Status | Command | Duration (s) |
|---|---|---|---|
| fmt | **PASS** | `cargo fmt --all -- --check` | 0.24 |
| clippy | **PASS** | `cargo clippy --workspace --all-targets -- -D warnings` | 0.32 |
| tests | **PASS** | `cargo test --workspace --locked` | 22.29 |
| release-build | **PASS** | `cargo build --workspace --release --locked` | 0.26 |
| cargo-audit | **PASS** | `cargo audit` | 2.16 |
| cargo-deny | **PASS** | `cargo deny check` | 1.28 |
| tlc-axiom | **PASS** | `formal/run_axiom.ps1` | 126.31 |
| tlc-smoke | **PASS** | `formal/smoke/run_smoke.ps1` | 8.96 |
| tlc-conformance | **PASS** | `cargo test -p axiom-broker --test formal_conformance --locked` | 16.45 |
| lab-policy | **PASS** | `cargo test -p axiom-policy --test lab_policy --locked` | 0.13 |
| python-tests | **PASS** | `python -m pytest guard/tests sdk/python/tests -q` | 26.36 |
| dashboard-browser | **PASS** | `python tests/browser/dashboard_e2e.py` | 2.59 |
| trusted-control-probe | **PASS** | `python benchmarks/evaluation/trusted_control_probe.py` | 0.88 |
| phase9-evaluation | **PASS** | `benchmarks/evaluation/run_evaluation.ps1` | 50.73 |
| guard-response-role | **PASS** | `python guard/smoke_response_role.py` | 13.92 |
| dashboard-static | **PASS** | `python dashboard/tests/static_check.py` | 0.04 |
| guard-real-model | **PASS** | `python guard/smoke_real_model.py` | 18.05 |
| os-isolation | **PASS** | `wsl.exe -d Ubuntu-24.04 -u axiom -- bash /mnt/c/Users/marti/Downloads/dfg/deploy/wsl/run-isolation-gate.sh` | 12.2 |
| fuzz-smoke | **PASS** | `wsl.exe -d Ubuntu-24.04 -u axiom -- env "AXIOM_FUZZ_PLAN=action_proposal=30 policy_toml=30" "AXIOM_FUZZ_EVIDENCE_DIR=/home/axiom/axiom-fuzz-work/gate-evidence" bash /mnt/c/Users/marti/Downloads/dfg/deploy/wsl/fuzz/run-fuzz.sh` | 62.83 |
| parser-robustness | **PASS** | `PROPTEST_CASES=5000 cargo test -p axiom-core -p axiom-policy --test properties --locked` | 17.22 |
| gateway-e2e | **PASS** | `scripts/e2e_gateway.ps1` | 0.85 |
| benchmark-ci | **PASS** | `python scripts/benchmark_ci.py` | 0.65 |
| gpu-validation | **PASS** | `benchmarks/gpu/run_gpu_validation.ps1 -SkipDownload -DirectRounds 1 -StrictTrials 1 -JsonOut .tmp/gpu_gate.json -MdOut .tmp/gpu_gate.md` | 13.52 |
| benchmarks | **PASS** | `scripts/run_benchmarks.ps1` | 0.65 |
| evidence-consistency | **PASS** | `python scripts/check_evidence.py` | 0.07 |
| docs | **PASS** | `required-documents check` | 0.01 |

All gates PASS.
## Reproduce

```powershell
pwsh -File scripts/verify.ps1
```

