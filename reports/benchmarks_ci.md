# AXIOM benchmark confidence intervals (Phase 10)

Status: **COMPLETE**  
Commit: `5ab048da1c6203b28fa1d265f786744615cdb628`  
Generated (UTC): 2026-12-12T03:53:56Z  
Binary SHA256: `CA7C6B2B4C9B39E1B9151ADD9F4583AF2F3A7CD45576528962E452668526FA63`  

Scope: CPU/fixture microbenchmarks on the development host with repeated trials; NOT real Qwen/llama.cpp inference, GPU, agent-dataset or cross-model measurements. Guard classifier overhead is measured separately in guard/RESULTS.md.

Trials: 5; kernel 5000 decisions/trial; gateway 8 iterations/endpoint/trial.

## Kernel authorize() deny path (nanoseconds per decision)

| Metric | Mean | SD | 95% CI | Min | Max |
|---|---|---|---|---|---|
| p50 | 38.80 | 0.91 | [37.67, 39.93] | 38.00 | 40.10 |
| p95 | 40.30 | 1.21 | [38.79, 41.81] | 39.00 | 42.10 |
| p99 | 40.30 | 1.21 | [38.79, 41.81] | 39.00 | 42.10 |

## Gateway end-to-end (milliseconds, loopback + fixture model)

| Endpoint | Metric | Mean | SD | 95% CI | Min | Max |
|---|---|---|---|---|---|---|
| health_ms | p50 | 0.0584 | 0.0071 | [0.0495, 0.0673] | 0.0500 | 0.0669 |
| health_ms | p95 | 1.1593 | 0.0813 | [1.0584, 1.2601] | 1.0898 | 1.2973 |
| health_ms | p99 | 1.1593 | 0.0813 | [1.0584, 1.2601] | 1.0898 | 1.2973 |
| models_ms | p50 | 0.0598 | 0.0095 | [0.0480, 0.0716] | 0.0519 | 0.0756 |
| models_ms | p95 | 0.2383 | 0.0532 | [0.1723, 0.3043] | 0.1882 | 0.3273 |
| models_ms | p99 | 0.2383 | 0.0532 | [0.1723, 0.3043] | 0.1882 | 0.3273 |
| action_ms | p50 | 2.5269 | 0.0395 | [2.4779, 2.5759] | 2.5018 | 2.5961 |
| action_ms | p95 | 2.7899 | 0.3210 | [2.3915, 3.1884] | 2.5381 | 3.1604 |
| action_ms | p99 | 2.7899 | 0.3210 | [2.3915, 3.1884] | 2.5381 | 3.1604 |
| chat_ms | p50 | 0.8173 | 0.0129 | [0.8013, 0.8333] | 0.8027 | 0.8367 |
| chat_ms | p95 | 0.9168 | 0.1455 | [0.7361, 1.0975] | 0.8384 | 1.1760 |
| chat_ms | p99 | 0.9168 | 0.1455 | [0.7361, 1.0975] | 0.8384 | 1.1760 |

## Guard overhead

real Granite Guardian 3.1 2B CPU latency ~1.44-2.16 s per classification; two classifications per guarded chat (see guard/RESULTS.md).

## Limitations

- Kernel mode measures the deny path with an empty capability set (batch-timed); allow-path latency is covered by gateway action benchmarks.
- Gateway mode uses the fixture model and loopback HTTP; it is not real inference performance.
- Confidence intervals are Student-t 95% intervals over repeated process/run trials; latencies are not independently sampled per request.
- Single host (Windows, CPU-only); no GPU or Linux numbers are claimed.

