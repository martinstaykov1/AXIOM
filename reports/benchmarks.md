# AXIOM benchmark results (fixture/kernel microbenchmarks)

Commit: 179d43ddad9007ecce706d845ced311cc6cdb0f1
Generated (UTC): 2026-12-12T01:18:54Z

Scope: 
CPU fixture/kernel microbenchmarks on the development host; NOT real-model, AgentDojo/AgentDyn or cross-model measurements

## Kernel authorize() (deny path)
Samples: 5  p50: 37.5 ns  p95: 39.9 ns  p99: 39.9 ns

## Gateway end-to-end (loopback HTTP, fixture model)
health p50/p95/p99 ms: 0.0597 / 0.12760000000000002 / 1.6012000000000002
models p50/p95/p99 ms: 0.0566 / 0.22790000000000002 / 0.2934
typed action p50/p95/p99 ms: 2.7932 / 2.8977999999999997 / 3.1665
chat p50/p95/p99 ms: 0.885 / 0.9468 / 0.9487

## Explicitly UNVERIFIED
- Real Qwen/llama.cpp inference, AgentDojo/AgentDyn scenarios, cross-model comparisons (see reports/benchmarks.json).
- Guard classifier overhead measured separately in guard/RESULTS.md (empirical Granite Guardian layer).

