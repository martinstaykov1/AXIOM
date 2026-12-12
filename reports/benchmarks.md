# AXIOM benchmark results (fixture/kernel microbenchmarks)

Commit: d2921a1b8dba7a15c0d8b874c1295db1e2a2196f
Generated (UTC): 2026-12-12T02:45:02Z

Scope: 
CPU fixture/kernel microbenchmarks on the development host; NOT real-model, AgentDojo/AgentDyn or cross-model measurements

## Kernel authorize() (deny path)
Samples: 5  p50: 40.0 ns  p95: 40.5 ns  p99: 40.5 ns

## Gateway end-to-end (loopback HTTP, fixture model)
health p50/p95/p99 ms: 0.0679 / 0.09720000000000001 / 1.2493
models p50/p95/p99 ms: 0.0491 / 0.0694 / 0.2539
typed action p50/p95/p99 ms: 2.5049 / 2.6645000000000003 / 2.6814
chat p50/p95/p99 ms: 0.8174 / 0.9108999999999999 / 1.059

## Explicitly UNVERIFIED
- Real Qwen/llama.cpp inference, AgentDojo/AgentDyn scenarios, cross-model comparisons (see reports/benchmarks.json).
- Guard classifier overhead measured separately in guard/RESULTS.md (empirical Granite Guardian layer).

