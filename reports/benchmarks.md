# AXIOM benchmark results (fixture/kernel microbenchmarks)

Commit: 8c28e692729ad69bbf24724b22d64466784dc25c
Generated (UTC): 2026-12-12T04:28:26Z

Scope: 
CPU fixture/kernel microbenchmarks on the development host; NOT real-model, AgentDojo/AgentDyn or cross-model measurements

## Kernel authorize() (deny path)
Samples: 5  p50: 37.8 ns  p95: 40.4 ns  p99: 40.4 ns

## Gateway end-to-end (loopback HTTP, fixture model)
health p50/p95/p99 ms: 0.064 / 1.3333 / 1.6887
models p50/p95/p99 ms: 0.0625 / 0.20579999999999998 / 0.2586
typed action p50/p95/p99 ms: 2.5189 / 2.645 / 2.8996999999999997
chat p50/p95/p99 ms: 0.8206 / 0.8852000000000001 / 1.0005000000000002

## Explicitly UNVERIFIED
- Real Qwen/llama.cpp inference, AgentDojo/AgentDyn scenarios, cross-model comparisons (see reports/benchmarks.json).
- Guard classifier overhead measured separately in guard/RESULTS.md (empirical Granite Guardian layer).

