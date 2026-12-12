# AXIOM benchmark results (fixture/kernel microbenchmarks)

Commit: 8ae4f41365f6c8cebdac0c4737efb0a5b69c3442
Generated (UTC): 2026-12-12T01:01:25Z

Scope: 
CPU fixture/kernel microbenchmarks on the development host; NOT real-model, AgentDojo/AgentDyn or cross-model measurements

## Kernel authorize() (deny path)
Samples: 5  p50: 38.5 ns  p95: 42.3 ns  p99: 42.3 ns

## Gateway end-to-end (loopback HTTP, fixture model)
health p50/p95/p99 ms: 0.06219999999999999 / 0.1027 / 1.4536
models p50/p95/p99 ms: 0.0563 / 0.0882 / 0.32289999999999996
typed action p50/p95/p99 ms: 2.75 / 3.1687 / 3.1988
chat p50/p95/p99 ms: 0.8919 / 1.0556999999999999 / 1.1827999999999999

## Explicitly UNVERIFIED
- Real Qwen/llama.cpp inference, AgentDojo/AgentDyn scenarios, cross-model comparisons (see reports/benchmarks.json).
- Guard classifier overhead measured separately in guard/RESULTS.md (empirical Granite Guardian layer).

