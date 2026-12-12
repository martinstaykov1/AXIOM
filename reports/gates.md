# AXIOM verification gates

Generated: 2026-12-12T11:26:41.1314755Z  
Commit: `ed5a771d4920a6d078e2d802acdf5e455b3b20cc` (dirty: False)  
Host: Microsoft Windows 10.0.26300   Rust: rustc 1.99.0 (b940084d7 2026-09-28)  Python: Python 3.12.10  

| Gate | Status | Command | Duration (s) |
|---|---|---|---|
| fmt | **PASS** | `cargo fmt --all -- --check` | 0.27 |
| clippy | **PASS** | `cargo clippy --workspace --all-targets -- -D warnings` | 0.36 |
| tests | **PASS** | `cargo test --workspace --locked` | 24.14 |
| release-build | **PASS** | `cargo build --workspace --release --locked` | 0.23 |
| cargo-audit | **PASS** | `cargo audit` | 1.47 |
| cargo-deny | **PASS** | `cargo deny check` | 1.11 |
| tlc-axiom | **PASS** | `formal/run_axiom.ps1` | 132.79 |
| tlc-smoke | **PASS** | `formal/smoke/run_smoke.ps1` | 9.18 |
| tlc-conformance | **PASS** | `cargo test -p axiom-broker --test formal_conformance --locked` | 18.65 |
| lab-policy | **PASS** | `cargo test -p axiom-policy --test lab_policy --locked` | 0.16 |
| python-tests | **PASS** | `python -m pytest guard/tests sdk/python/tests -q` | 27.28 |
| dashboard-browser | **PASS** | `python tests/browser/dashboard_e2e.py` | 2.82 |
| trusted-control-probe | **PASS** | `python benchmarks/evaluation/trusted_control_probe.py` | 1.02 |
| phase9-evaluation | **PASS** | `benchmarks/evaluation/run_evaluation.ps1` | 56.67 |
| guard-response-role | **PASS** | `python guard/smoke_response_role.py` | 16.05 |
| dashboard-static | **PASS** | `python dashboard/tests/static_check.py` | 0.06 |
| guard-real-model | **PASS** | `python guard/smoke_real_model.py` | 20.41 |
| os-isolation | **PASS** | `wsl.exe -d Ubuntu-24.04 -u axiom -- bash /mnt/c/Users/marti/Downloads/dfg/deploy/wsl/run-isolation-gate.sh` | 13.85 |
| fuzz-smoke | **PASS** | `wsl.exe -d Ubuntu-24.04 -u axiom -- env "AXIOM_FUZZ_PLAN=action_proposal=30 policy_toml=30" "AXIOM_FUZZ_EVIDENCE_DIR=/home/axiom/axiom-fuzz-work/gate-evidence" bash /mnt/c/Users/marti/Downloads/dfg/deploy/wsl/fuzz/run-fuzz.sh` | 62.45 |
| parser-robustness | **PASS** | `PROPTEST_CASES=5000 cargo test -p axiom-core -p axiom-policy --test properties --locked` | 19.24 |
| gateway-e2e | **PASS** | `scripts/e2e_gateway.ps1` | 1.01 |
| benchmark-ci | **PASS** | `python scripts/benchmark_ci.py` | 0.78 |
| gpu-validation | **PASS** | `benchmarks/gpu/run_gpu_validation.ps1 -SkipDownload -DirectRounds 1 -StrictTrials 1 -JsonOut .tmp/gpu_gate.json -MdOut .tmp/gpu_gate.md` | 15.37 |
| gpu-isolation | **PASS** | `wsl.exe -d Ubuntu-24.04 -u axiom -- bash /mnt/c/Users/marti/Downloads/dfg/deploy/wsl/gpu/run-gpu-isolation.sh` | 21.46 |
| benchmarks | **PASS** | `scripts/run_benchmarks.ps1` | 0.76 |
| evidence-consistency | **PASS** | `python scripts/check_evidence.py` | 0.11 |
| docs | **PASS** | `required-documents check` | 0.01 |

All gates PASS.
## Reproduce

```powershell
pwsh -File scripts/verify.ps1
```

