# AXIOM benchmark results (fixture/kernel microbenchmarks)

Commit: ede50ded3e11abd072d95c06a33d70d038b515bc
Generated (UTC): 2026-12-12T01:50:41Z

Scope: 
CPU fixture/kernel microbenchmarks on the development host; NOT real-model, AgentDojo/AgentDyn or cross-model measurements

## Kernel authorize() (deny path)
Samples: 5  p50: 39.9 ns  p95: 48.6 ns  p99: 48.6 ns

## Gateway end-to-end (loopback HTTP, fixture model)
health p50/p95/p99 ms: 0.0518 / 0.1237 / 1.3034
models p50/p95/p99 ms: 0.0524 / 0.07150000000000001 / 0.2795
typed action p50/p95/p99 ms: 2.7387 / 2.8988 / 2.9524999999999997
chat p50/p95/p99 ms: 0.8828 / 0.954 / 1.0055

## Explicitly UNVERIFIED
- Real Qwen/llama.cpp inference, AgentDojo/AgentDyn scenarios, cross-model comparisons (see reports/benchmarks.json).
- Guard classifier overhead measured separately in guard/RESULTS.md (empirical Granite Guardian layer).

