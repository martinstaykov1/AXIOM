# AXIOM verification gates

Generated: 2026-12-12T12:23:53.8183336Z  
Commit: `84b2676d3923f10f87504c83fe24ac9ae82a63d3` (dirty: False)  
Host: Microsoft Windows 10.0.26300   Rust: rustc 1.99.0 (b940084d7 2026-09-28)  Python: Python 3.12.10  

| Gate | Status | Command | Duration (s) |
|---|---|---|---|
| fmt | **PASS** | `cargo fmt --all -- --check` | 0.78 |
| clippy | **PASS** | `cargo clippy --workspace --all-targets -- -D warnings` | 4.55 |
| tests | **PASS** | `cargo test --workspace --locked` | 39.29 |
| release-build | **PASS** | `cargo build --workspace --release --locked` | 1.63 |
| cargo-audit | **PASS** | `cargo audit` | 2.79 |
| cargo-deny | **PASS** | `cargo deny check` | 2.04 |
| tlc-axiom | **PASS** | `formal/run_axiom.ps1` | 131.31 |
| tlc-smoke | **PASS** | `formal/smoke/run_smoke.ps1` | 9.08 |
| tlc-conformance | **PASS** | `cargo test -p axiom-broker --test formal_conformance --locked` | 19.39 |
| lab-policy | **PASS** | `cargo test -p axiom-policy --test lab_policy --locked` | 0.19 |
| python-tests | **PASS** | `python -m pytest guard/tests sdk/python/tests -q` | 27.48 |
| dashboard-browser | **PASS** | `python tests/browser/dashboard_e2e.py` | 3.71 |
| trusted-control-probe | **PASS** | `python benchmarks/evaluation/trusted_control_probe.py` | 1.04 |
| phase9-evaluation | **PASS** | `benchmarks/evaluation/run_evaluation.ps1` | 60.3 |
| guard-response-role | **PASS** | `python guard/smoke_response_role.py` | 18.37 |
| dashboard-static | **PASS** | `python dashboard/tests/static_check.py` | 0.12 |
| guard-real-model | **PASS** | `python guard/smoke_real_model.py` | 21.39 |
| os-isolation | **PASS** | `wsl.exe -d Ubuntu-24.04 -u axiom -- bash <repo>/deploy/wsl/run-isolation-gate.sh` | 14.36 |
| fuzz-smoke | **PASS** | `wsl.exe -d Ubuntu-24.04 -u axiom -- env "AXIOM_FUZZ_PLAN=action_proposal=30 policy_toml=30" "AXIOM_FUZZ_EVIDENCE_DIR=/home/axiom/axiom-fuzz-work/gate-evidence" bash <repo>/deploy/wsl/fuzz/run-fuzz.sh` | 62.44 |
| parser-robustness | **PASS** | `PROPTEST_CASES=5000 cargo test -p axiom-core -p axiom-policy --test properties --locked` | 20.87 |
| gateway-e2e | **PASS** | `scripts/e2e_gateway.ps1` | 1.44 |
| benchmark-ci | **PASS** | `python scripts/benchmark_ci.py` | 0.77 |
| gpu-validation | **PASS** | `benchmarks/gpu/run_gpu_validation.ps1 -SkipDownload -DirectRounds 1 -StrictTrials 1 -JsonOut .tmp/gpu_gate.json -MdOut .tmp/gpu_gate.md` | 17.63 |
| gpu-isolation | **PASS** | `wsl.exe -d Ubuntu-24.04 -u axiom -- bash <repo>/deploy/wsl/gpu/run-gpu-isolation.sh` | 22.64 |
| benchmarks | **PASS** | `scripts/run_benchmarks.ps1` | 0.73 |
| evidence-consistency | **PASS** | `python scripts/check_evidence.py` | 0.11 |
| docs | **PASS** | `required-documents check` | 0.01 |

All gates PASS.
## Reproduce

```powershell
pwsh -File scripts/verify.ps1
```

