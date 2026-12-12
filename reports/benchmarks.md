# AXIOM benchmark results (fixture/kernel microbenchmarks)

Commit: f5cd5eff280832f88bc6f2c830d0c4628429941f
Generated (UTC): 2026-12-12T01:24:42Z

Scope: 
CPU fixture/kernel microbenchmarks on the development host; NOT real-model, AgentDojo/AgentDyn or cross-model measurements

## Kernel authorize() (deny path)
Samples: 5  p50: 38.8 ns  p95: 40.6 ns  p99: 40.6 ns

## Gateway end-to-end (loopback HTTP, fixture model)
health p50/p95/p99 ms: 0.0511 / 0.1069 / 1.6861000000000002
models p50/p95/p99 ms: 0.06559999999999999 / 0.1851 / 0.2705
typed action p50/p95/p99 ms: 2.7031 / 2.8676 / 2.8836999999999997
chat p50/p95/p99 ms: 0.924 / 1.0305 / 1.0511

## Explicitly UNVERIFIED
- Real Qwen/llama.cpp inference, AgentDojo/AgentDyn scenarios, cross-model comparisons (see reports/benchmarks.json).
- Guard classifier overhead measured separately in guard/RESULTS.md (empirical Granite Guardian layer).

