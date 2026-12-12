# AXIOM benchmark results (fixture/kernel microbenchmarks)

Commit: 8d207edf888aac06d2d9bb94d33cdf67dc084e01
Generated (UTC): 2026-12-12T01:07:13Z

Scope: 
CPU fixture/kernel microbenchmarks on the development host; NOT real-model, AgentDojo/AgentDyn or cross-model measurements

## Kernel authorize() (deny path)
Samples: 5  p50: 37.0 ns  p95: 39.5 ns  p99: 39.5 ns

## Gateway end-to-end (loopback HTTP, fixture model)
health p50/p95/p99 ms: 0.0607 / 0.1809 / 1.292
models p50/p95/p99 ms: 0.052899999999999996 / 0.1023 / 0.3084
typed action p50/p95/p99 ms: 2.9688000000000003 / 4.4139 / 5.0153
chat p50/p95/p99 ms: 0.8920999999999999 / 0.9845999999999999 / 1.07

## Explicitly UNVERIFIED
- Real Qwen/llama.cpp inference, AgentDojo/AgentDyn scenarios, cross-model comparisons (see reports/benchmarks.json).
- Guard classifier overhead measured separately in guard/RESULTS.md (empirical Granite Guardian layer).

