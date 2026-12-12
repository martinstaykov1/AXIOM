# AXIOM benchmark results (fixture/kernel microbenchmarks)

Commit: 5ab048da1c6203b28fa1d265f786744615cdb628
Generated (UTC): 2026-12-12T03:54:10Z

Scope: 
CPU fixture/kernel microbenchmarks on the development host; NOT real-model, AgentDojo/AgentDyn or cross-model measurements

## Kernel authorize() (deny path)
Samples: 5  p50: 38.8 ns  p95: 40.8 ns  p99: 40.8 ns

## Gateway end-to-end (loopback HTTP, fixture model)
health p50/p95/p99 ms: 0.06559999999999999 / 0.09000000000000001 / 1.2695
models p50/p95/p99 ms: 0.0521 / 0.07100000000000001 / 0.2491
typed action p50/p95/p99 ms: 2.511 / 2.6755 / 3.2081000000000004
chat p50/p95/p99 ms: 0.8094 / 0.8809999999999999 / 0.9326

## Explicitly UNVERIFIED
- Real Qwen/llama.cpp inference, AgentDojo/AgentDyn scenarios, cross-model comparisons (see reports/benchmarks.json).
- Guard classifier overhead measured separately in guard/RESULTS.md (empirical Granite Guardian layer).

