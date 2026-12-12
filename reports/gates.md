# AXIOM verification gates

Generated: 2026-12-12T12:43:13.6360958Z  
Commit: `c26f0f209f232139df178027d443763d4b41c690` (dirty: False)  
Host: Microsoft Windows 10.0.26300   Rust: rustc 1.99.0 (b940084d7 2026-09-28)  Python: Python 3.12.10  

| Gate | Status | Command | Duration (s) |
|---|---|---|---|
| fmt | **PASS** | `cargo fmt --all -- --check` | 0.62 |
| clippy | **PASS** | `cargo clippy --workspace --all-targets -- -D warnings` | 3.46 |
| tests | **PASS** | `cargo test --workspace --locked` | 42.43 |
| release-build | **PASS** | `cargo build --workspace --release --locked` | 41.03 |
| cargo-audit | **PASS** | `cargo audit` | 2.87 |
| cargo-deny | **PASS** | `cargo deny check` | 2.05 |
| tlc-axiom | **PASS** | `formal/run_axiom.ps1` | 131.71 |
| tlc-smoke | **PASS** | `formal/smoke/run_smoke.ps1` | 9.09 |
| tlc-conformance | **PASS** | `cargo test -p axiom-broker --test formal_conformance --locked` | 19.65 |
| lab-policy | **PASS** | `cargo test -p axiom-policy --test lab_policy --locked` | 0.19 |
| python-tests | **PASS** | `python -m pytest guard/tests sdk/python/tests -q` | 27.5 |
| dashboard-browser | **PASS** | `python tests/browser/dashboard_e2e.py` | 4.05 |
| trusted-control-probe | **PASS** | `python benchmarks/evaluation/trusted_control_probe.py` | 1.03 |
| phase9-evaluation | **PASS** | `benchmarks/evaluation/run_evaluation.ps1` | 61.91 |
| guard-response-role | **PASS** | `python guard/smoke_response_role.py` | 18.51 |
| dashboard-static | **PASS** | `python dashboard/tests/static_check.py` | 0.09 |
| guard-real-model | **PASS** | `python guard/smoke_real_model.py` | 22.29 |
| os-isolation | **PASS** | `wsl.exe -d Ubuntu-24.04 -u axiom -- bash <repo>/deploy/wsl/run-isolation-gate.sh` | 14.25 |
| fuzz-smoke | **PASS** | `wsl.exe -d Ubuntu-24.04 -u axiom -- env "AXIOM_FUZZ_PLAN=action_proposal=30 policy_toml=30" "AXIOM_FUZZ_EVIDENCE_DIR=/home/axiom/axiom-fuzz-work/gate-evidence" bash <repo>/deploy/wsl/fuzz/run-fuzz.sh` | 62.29 |
| parser-robustness | **PASS** | `PROPTEST_CASES=5000 cargo test -p axiom-core -p axiom-policy --test properties --locked` | 21.32 |
| gateway-e2e | **PASS** | `scripts/e2e_gateway.ps1` | 1.49 |
| benchmark-ci | **PASS** | `python scripts/benchmark_ci.py` | 0.79 |
| gpu-validation | **PASS** | `benchmarks/gpu/run_gpu_validation.ps1 -SkipDownload -DirectRounds 1 -StrictTrials 1 -JsonOut .tmp/gpu_gate.json -MdOut .tmp/gpu_gate.md` | 17.57 |
| gpu-isolation | **PASS** | `wsl.exe -d Ubuntu-24.04 -u axiom -- bash <repo>/deploy/wsl/gpu/run-gpu-isolation.sh` | 22.49 |
| benchmarks | **PASS** | `scripts/run_benchmarks.ps1` | 0.74 |
| evidence-consistency | **PASS** | `python scripts/check_evidence.py` | 0.1 |
| docs | **PASS** | `required-documents check` | 0.01 |

All gates PASS.
## Reproduce

```powershell
pwsh -File scripts/verify.ps1
```

