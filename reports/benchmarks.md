# AXIOM benchmark results (fixture/kernel microbenchmarks)

Commit: c398ec1243a8c46e89ae16ae020a2142c6cc0528
Generated (UTC): 2026-12-12T02:51:15Z

Scope: 
CPU fixture/kernel microbenchmarks on the development host; NOT real-model, AgentDojo/AgentDyn or cross-model measurements

## Kernel authorize() (deny path)
Samples: 5  p50: 39.3 ns  p95: 50.0 ns  p99: 50.0 ns

## Gateway end-to-end (loopback HTTP, fixture model)
health p50/p95/p99 ms: 0.0484 / 0.07959999999999999 / 1.2761
models p50/p95/p99 ms: 0.0422 / 0.0791 / 0.2431
typed action p50/p95/p99 ms: 2.5292 / 2.6168 / 2.6213
chat p50/p95/p99 ms: 0.815 / 0.9056 / 0.9765

## Explicitly UNVERIFIED
- Real Qwen/llama.cpp inference, AgentDojo/AgentDyn scenarios, cross-model comparisons (see reports/benchmarks.json).
- Guard classifier overhead measured separately in guard/RESULTS.md (empirical Granite Guardian layer).

