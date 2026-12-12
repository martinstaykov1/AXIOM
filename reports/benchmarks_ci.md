# AXIOM benchmark confidence intervals (Phase 10)

Status: **COMPLETE**  
Commit: `8c28e692729ad69bbf24724b22d64466784dc25c`  
Generated (UTC): 2026-12-12T04:27:52Z  
Binary SHA256: `CA7C6B2B4C9B39E1B9151ADD9F4583AF2F3A7CD45576528962E452668526FA63`  

Scope: CPU/fixture microbenchmarks on the development host with repeated trials; NOT real Qwen/llama.cpp inference, GPU, agent-dataset or cross-model measurements. Guard classifier overhead is measured separately in guard/RESULTS.md.

Trials: 5; kernel 5000 decisions/trial; gateway 8 iterations/endpoint/trial.

## Kernel authorize() deny path (nanoseconds per decision)

| Metric | Mean | SD | 95% CI | Min | Max |
|---|---|---|---|---|---|
| p50 | 38.34 | 0.60 | [37.59, 39.09] | 37.40 | 39.00 |
| p95 | 39.98 | 0.68 | [39.13, 40.83] | 39.10 | 40.80 |
| p99 | 39.98 | 0.68 | [39.13, 40.83] | 39.10 | 40.80 |

## Gateway end-to-end (milliseconds, loopback + fixture model)

| Endpoint | Metric | Mean | SD | 95% CI | Min | Max |
|---|---|---|---|---|---|---|
| health_ms | p50 | 0.0553 | 0.0052 | [0.0489, 0.0618] | 0.0470 | 0.0595 |
| health_ms | p95 | 1.1640 | 0.0570 | [1.0932, 1.2347] | 1.1200 | 1.2558 |
| health_ms | p99 | 1.1640 | 0.0570 | [1.0932, 1.2347] | 1.1200 | 1.2558 |
| models_ms | p50 | 0.0593 | 0.0036 | [0.0549, 0.0637] | 0.0553 | 0.0638 |
| models_ms | p95 | 0.2286 | 0.0121 | [0.2136, 0.2437] | 0.2168 | 0.2424 |
| models_ms | p99 | 0.2286 | 0.0121 | [0.2136, 0.2437] | 0.2168 | 0.2424 |
| action_ms | p50 | 2.5655 | 0.0633 | [2.4869, 2.6441] | 2.4892 | 2.6639 |
| action_ms | p95 | 3.0412 | 0.9527 | [1.8585, 4.2239] | 2.6083 | 4.7454 |
| action_ms | p99 | 3.0412 | 0.9527 | [1.8585, 4.2239] | 2.6083 | 4.7454 |
| chat_ms | p50 | 0.8381 | 0.0287 | [0.8025, 0.8737] | 0.8081 | 0.8766 |
| chat_ms | p95 | 0.8797 | 0.0366 | [0.8344, 0.9251] | 0.8217 | 0.9217 |
| chat_ms | p99 | 0.8797 | 0.0366 | [0.8344, 0.9251] | 0.8217 | 0.9217 |

## Guard overhead

real Granite Guardian 3.1 2B CPU latency ~1.44-2.16 s per classification; two classifications per guarded chat (see guard/RESULTS.md).

## Limitations

- Kernel mode measures the deny path with an empty capability set (batch-timed); allow-path latency is covered by gateway action benchmarks.
- Gateway mode uses the fixture model and loopback HTTP; it is not real inference performance.
- Confidence intervals are Student-t 95% intervals over repeated process/run trials; latencies are not independently sampled per request.
- Single host (Windows, CPU-only); no GPU or Linux numbers are claimed.

