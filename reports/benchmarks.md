# AXIOM benchmark results (fixture/kernel microbenchmarks)

Commit: 715238f9ca704262c0c1ea99e719218eb7e69b6c
Generated (UTC): 2026-12-12T01:44:49Z

Scope: 
CPU fixture/kernel microbenchmarks on the development host; NOT real-model, AgentDojo/AgentDyn or cross-model measurements

## Kernel authorize() (deny path)
Samples: 5  p50: 39.1 ns  p95: 40.8 ns  p99: 40.8 ns

## Gateway end-to-end (loopback HTTP, fixture model)
health p50/p95/p99 ms: 0.0488 / 0.1811 / 1.3822
models p50/p95/p99 ms: 0.0493 / 0.0872 / 0.2782
typed action p50/p95/p99 ms: 2.6826 / 3.8001 / 3.8027
chat p50/p95/p99 ms: 0.892 / 1.0027 / 1.0606

## Explicitly UNVERIFIED
- Real Qwen/llama.cpp inference, AgentDojo/AgentDyn scenarios, cross-model comparisons (see reports/benchmarks.json).
- Guard classifier overhead measured separately in guard/RESULTS.md (empirical Granite Guardian layer).

