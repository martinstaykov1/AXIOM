# AXIOM benchmark results (fixture/kernel microbenchmarks)

Commit: f27b9818c8d8858b4afaa881124c5217a35e45ed
Generated (UTC): 2026-12-12T03:47:08Z

Scope: 
CPU fixture/kernel microbenchmarks on the development host; NOT real-model, AgentDojo/AgentDyn or cross-model measurements

## Kernel authorize() (deny path)
Samples: 5  p50: 40.4 ns  p95: 49.0 ns  p99: 49.0 ns

## Gateway end-to-end (loopback HTTP, fixture model)
health p50/p95/p99 ms: 0.0455 / 0.1113 / 8.672300000000002
models p50/p95/p99 ms: 0.0462 / 0.064 / 0.2637
typed action p50/p95/p99 ms: 2.5027999999999997 / 2.5824 / 2.6229
chat p50/p95/p99 ms: 0.8220000000000001 / 0.8574 / 0.8637

## Explicitly UNVERIFIED
- Real Qwen/llama.cpp inference, AgentDojo/AgentDyn scenarios, cross-model comparisons (see reports/benchmarks.json).
- Guard classifier overhead measured separately in guard/RESULTS.md (empirical Granite Guardian layer).

