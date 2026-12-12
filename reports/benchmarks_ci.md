# AXIOM benchmark confidence intervals (Phase 10)

Status: **COMPLETE**  
Commit: `d2921a1b8dba7a15c0d8b874c1295db1e2a2196f`  
Generated (UTC): 2026-12-12T02:45:01Z  
Binary SHA256: `CA7C6B2B4C9B39E1B9151ADD9F4583AF2F3A7CD45576528962E452668526FA63`  

Scope: CPU/fixture microbenchmarks on the development host with repeated trials; NOT real Qwen/llama.cpp inference, GPU, agent-dataset or cross-model measurements. Guard classifier overhead is measured separately in guard/RESULTS.md.

Trials: 5; kernel 5000 decisions/trial; gateway 8 iterations/endpoint/trial.

## Kernel authorize() deny path (nanoseconds per decision)

| Metric | Mean | SD | 95% CI | Min | Max |
|---|---|---|---|---|---|
| p50 | 38.26 | 0.68 | [37.42, 39.10] | 37.50 | 39.20 |
| p95 | 39.84 | 0.76 | [38.89, 40.79] | 38.60 | 40.60 |
| p99 | 39.84 | 0.76 | [38.89, 40.79] | 38.60 | 40.60 |

## Gateway end-to-end (milliseconds, loopback + fixture model)

| Endpoint | Metric | Mean | SD | 95% CI | Min | Max |
|---|---|---|---|---|---|---|
| health_ms | p50 | 0.0607 | 0.0132 | [0.0443, 0.0772] | 0.0496 | 0.0835 |
| health_ms | p95 | 1.4423 | 0.7245 | [0.5429, 2.3417] | 1.0854 | 2.7359 |
| health_ms | p99 | 1.4423 | 0.7245 | [0.5429, 2.3417] | 1.0854 | 2.7359 |
| models_ms | p50 | 0.0571 | 0.0049 | [0.0510, 0.0632] | 0.0520 | 0.0650 |
| models_ms | p95 | 0.2400 | 0.0215 | [0.2134, 0.2667] | 0.2122 | 0.2625 |
| models_ms | p99 | 0.2400 | 0.0215 | [0.2134, 0.2667] | 0.2122 | 0.2625 |
| action_ms | p50 | 2.5304 | 0.0201 | [2.5055, 2.5554] | 2.5108 | 2.5642 |
| action_ms | p95 | 2.7710 | 0.2590 | [2.4495, 3.0925] | 2.5829 | 3.2173 |
| action_ms | p99 | 2.7710 | 0.2590 | [2.4495, 3.0925] | 2.5829 | 3.2173 |
| chat_ms | p50 | 0.8274 | 0.0169 | [0.8063, 0.8484] | 0.8117 | 0.8560 |
| chat_ms | p95 | 0.8838 | 0.0329 | [0.8429, 0.9246] | 0.8360 | 0.9243 |
| chat_ms | p99 | 0.8838 | 0.0329 | [0.8429, 0.9246] | 0.8360 | 0.9243 |

## Guard overhead

real Granite Guardian 3.1 2B CPU latency ~1.44-2.16 s per classification; two classifications per guarded chat (see guard/RESULTS.md).

## Limitations

- Kernel mode measures the deny path with an empty capability set (batch-timed); allow-path latency is covered by gateway action benchmarks.
- Gateway mode uses the fixture model and loopback HTTP; it is not real inference performance.
- Confidence intervals are Student-t 95% intervals over repeated process/run trials; latencies are not independently sampled per request.
- Single host (Windows, CPU-only); no GPU or Linux numbers are claimed.

