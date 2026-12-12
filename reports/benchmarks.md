# AXIOM benchmark results (fixture/kernel microbenchmarks)

Commit: ed5a771d4920a6d078e2d802acdf5e455b3b20cc
Generated (UTC): 2026-12-12T11:34:09Z

Scope: 
CPU fixture/kernel microbenchmarks on the development host; NOT real-model, AgentDojo/AgentDyn or cross-model measurements

## Kernel authorize() (deny path)
Samples: 5  p50: 39.0 ns  p95: 39.5 ns  p99: 39.5 ns

## Gateway end-to-end (loopback HTTP, fixture model)
health p50/p95/p99 ms: 0.0487 / 0.1153 / 1.6988
models p50/p95/p99 ms: 0.055099999999999996 / 0.1128 / 0.37570000000000003
typed action p50/p95/p99 ms: 3.1166 / 3.5271 / 4.4409
chat p50/p95/p99 ms: 0.9983 / 1.0629000000000002 / 1.0908

## Explicitly UNVERIFIED
- Real Qwen/llama.cpp inference, AgentDojo/AgentDyn scenarios, cross-model comparisons (see reports/benchmarks.json).
- Guard classifier overhead measured separately in guard/RESULTS.md (empirical Granite Guardian layer).

