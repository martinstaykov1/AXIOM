# AXIOM benchmark results (fixture/kernel microbenchmarks)

Commit: b1468da9d694d9348ef623d579fff100f9f61153
Generated (UTC): 2026-12-11T21:58:49Z

Scope: 
CPU fixture/kernel microbenchmarks on the development host; NOT real-model, AgentDojo/AgentDyn or cross-model measurements

## Kernel authorize() (deny path)
Samples: 5  p50: 36.8 ns  p95: 40.8 ns  p99: 40.8 ns

## Gateway end-to-end (loopback HTTP, fixture model)
health p50/p95/p99 ms: 0.0491 / 0.1015 / 1.2376
models p50/p95/p99 ms: 0.0483 / 0.0605 / 0.24439999999999998
typed action p50/p95/p99 ms: 2.4883 / 2.5864 / 2.5953
chat p50/p95/p99 ms: 1.5845 / 2.2047999999999996 / 2.2738

## Explicitly UNVERIFIED
- Real Qwen/llama.cpp inference, AgentDojo/AgentDyn scenarios, cross-model comparisons (see reports/benchmarks.json).
- Guard classifier overhead measured separately in guard/RESULTS.md (empirical Granite Guardian layer).

