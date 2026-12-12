# AXIOM benchmark results (fixture/kernel microbenchmarks)

Commit: c26f0f209f232139df178027d443763d4b41c690
Generated (UTC): 2026-12-12T12:52:03Z

Scope: 
CPU fixture/kernel microbenchmarks on the development host; NOT real-model, AgentDojo/AgentDyn or cross-model measurements

## Kernel authorize() (deny path)
Samples: 5  p50: 68.9 ns  p95: 72.9 ns  p99: 72.9 ns

## Gateway end-to-end (loopback HTTP, fixture model)
health p50/p95/p99 ms: 0.0809 / 0.12229999999999999 / 1.7688000000000001
models p50/p95/p99 ms: 0.0582 / 0.21330000000000002 / 0.3708
typed action p50/p95/p99 ms: 3.0225999999999997 / 3.1839 / 3.2307
chat p50/p95/p99 ms: 0.9812 / 1.0651 / 1.1052

## Explicitly UNVERIFIED
- Real Qwen/llama.cpp inference, AgentDojo/AgentDyn scenarios, cross-model comparisons (see reports/benchmarks.json).
- Guard classifier overhead measured separately in guard/RESULTS.md (empirical Granite Guardian layer).

