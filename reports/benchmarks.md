# AXIOM benchmark results (fixture/kernel microbenchmarks)

Commit: 628fbb18e0e23583b8a71c697532eb1f0a0dd331
Generated (UTC): 2026-12-11T21:54:42Z

Scope: 
CPU fixture/kernel microbenchmarks on the development host; NOT real-model, AgentDojo/AgentDyn or cross-model measurements

## Kernel authorize() (deny path)
Samples: 5  p50: 37.0 ns  p95: 40.8 ns  p99: 40.8 ns

## Gateway end-to-end (loopback HTTP, fixture model)
health p50/p95/p99 ms: 0.0598 / 0.0986 / 3.2012
models p50/p95/p99 ms: 0.0491 / 0.0711 / 0.2529
typed action p50/p95/p99 ms: 2.4654 / 2.8449999999999998 / 3.312
chat p50/p95/p99 ms: 1.5655000000000001 / 2.1743 / 2.248

## Explicitly UNVERIFIED
- Real Qwen/llama.cpp inference, AgentDojo/AgentDyn scenarios, cross-model comparisons (see reports/benchmarks.json).
- Guard classifier overhead measured separately in guard/RESULTS.md (empirical Granite Guardian layer).

