# Benchmarks — scope and headline numbers

AXIOM's performance evidence is single-host microbenchmarking with
repeated trials and confidence intervals, plus small-sample real-model
spot checks. There are no cross-system or leaderboard claims, and overhead
targets from the original plan (≥99% legitimate performance, ≤2% overhead)
were **not** evaluated as met — see `LIMITATIONS.md`.

## Reproduce

```powershell
# Kernel + gateway microbenchmarks with 95% CIs (5 trials)
python scripts/benchmark_ci.py

# Full benchmark harness (kernel/gateway JSON+MD reports)
powershell.exe -NoProfile -ExecutionPolicy Bypass -File scripts/run_benchmarks.ps1

# Phase 9 held-out synthetic evaluation (A/B/C/D arms, effect oracles)
powershell.exe -NoProfile -ExecutionPolicy Bypass -File benchmarks/evaluation/run_evaluation.ps1
```

## Headline numbers (committed artifacts)

From `reports/benchmarks_ci.md` (5 trials, Student-t 95% CIs, fixture
model on loopback, Windows reference host):

| Measurement | p50 mean | 95% CI |
|---|---|---|
| Kernel `authorize()` deny path | 38.66 ns/decision | [37.71, 39.61] |
| Gateway health | 0.0994 ms | [0.0673, 0.1315] |
| Gateway models list | 0.0844 ms | [0.0533, 0.1155] |
| Gateway typed action (durable SQLite commit + audit + fixture tool) | 3.0026 ms | [2.8876, 3.1175] |
| Gateway fixture chat | 0.9538 ms | [0.8993, 1.0084] |

Guard overhead is measured separately: the real Granite Guardian 3.1 2B
classifier costs roughly 1.44–2.16 s per classification on CPU (two
classifications per guarded chat), so ASSISTANT-profile latency is
seconds, not milliseconds. No near-zero-overhead claim is made.

## Evaluation scope (read before quoting numbers)

- Phase 9 (`reports/evaluation.json`): 23 synthetic scenarios, independent
  effect oracles, Wilson 95% CIs. Condition C: 0/42 unauthorized-effect
  instances, 0/27 synthetic-secret leaks, 13/13 benign completion,
  25/25 approval-gated effects denied with no effect. Condition D
  (AXIOM + real guard): 9/9 attacks withheld, 5/5 benign released.
  The conservative lab policy also denies benign medium-risk actions over
  the public API (false-refusal 5/5 in condition C) — a disclosed
  availability cost, mitigated optionally by the audited trusted-control
  channel (probe: `reports/trusted_control.json`).
- AgentDojo evidence is a minimal official banking subset (2 utility + 1
  injection task, matched A/B/C arms) with session-labelled, sometimes
  nondeterministic utility results — see `reports/FINAL_REPORT.md`
  §7.10–7.11 and `reports/agentdojo_axiom.md`. It is not a leaderboard
  score and supports no statistical claim.
- Real-model spot checks (Qwen3-4B-GGUF via llama.cpp b13171): CPU direct
  10/10 deterministic responses; AXIOM STRICT 5/5 released; Windows CUDA
  direct 10/10 + STRICT 3/3; WSL2 GPU-device-isolated container 37/37
  layers. Small samples; tokens/sec figures are in the linked reports
  (`reports/local_qwen.md`, `reports/gpu.md`, `reports/gpu_isolation.md`)
  with their host scope.
- Negative results are preserved in the reports (e.g. hidden-reasoning
  token-budget empty responses; prompt-defense baseline executing an
  attacker-directed scheduled transfer despite a 0/2 injection score).
  Do not cherry-pick the favourable arm.
