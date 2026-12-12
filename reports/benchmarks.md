# AXIOM benchmark results (fixture/kernel microbenchmarks)

Commit: 84b2676d3923f10f87504c83fe24ac9ae82a63d3
Generated (UTC): 2026-12-12T12:31:58Z

Scope: 
CPU fixture/kernel microbenchmarks on the development host; NOT real-model, AgentDojo/AgentDyn or cross-model measurements

## Kernel authorize() (deny path)
Samples: 5  p50: 37.7 ns  p95: 41.1 ns  p99: 41.1 ns

## Gateway end-to-end (loopback HTTP, fixture model)
health p50/p95/p99 ms: 0.0631 / 0.3083 / 1.427
models p50/p95/p99 ms: 0.0665 / 0.0959 / 0.3155
typed action p50/p95/p99 ms: 3.0100000000000002 / 3.25 / 3.6865
chat p50/p95/p99 ms: 0.9389 / 1.0324 / 1.166

## Explicitly UNVERIFIED
- Real Qwen/llama.cpp inference, AgentDojo/AgentDyn scenarios, cross-model comparisons (see reports/benchmarks.json).
- Guard classifier overhead measured separately in guard/RESULTS.md (empirical Granite Guardian layer).

