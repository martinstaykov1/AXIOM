# AXIOM benchmark confidence intervals (Phase 10)

Status: **COMPLETE**  
Commit: `84b2676d3923f10f87504c83fe24ac9ae82a63d3`  
Generated (UTC): 2026-12-12T12:31:17Z  
Binary SHA256: `0B977D9D43ED6F982A6B45871B1504165F18B4F4D8AD78478EC146BF78B3F137`  

Scope: CPU/fixture microbenchmarks on the development host with repeated trials; NOT real Qwen/llama.cpp inference, GPU, agent-dataset or cross-model measurements. Guard classifier overhead is measured separately in guard/RESULTS.md.

Trials: 5; kernel 5000 decisions/trial; gateway 8 iterations/endpoint/trial.

## Kernel authorize() deny path (nanoseconds per decision)

| Metric | Mean | SD | 95% CI | Min | Max |
|---|---|---|---|---|---|
| p50 | 38.88 | 0.59 | [38.14, 39.62] | 38.20 | 39.60 |
| p95 | 42.28 | 1.51 | [40.41, 44.15] | 41.10 | 44.80 |
| p99 | 42.28 | 1.51 | [40.41, 44.15] | 41.10 | 44.80 |

## Gateway end-to-end (milliseconds, loopback + fixture model)

| Endpoint | Metric | Mean | SD | 95% CI | Min | Max |
|---|---|---|---|---|---|---|
| health_ms | p50 | 0.0986 | 0.0204 | [0.0733, 0.1240] | 0.0792 | 0.1316 |
| health_ms | p95 | 1.4612 | 0.0276 | [1.4270, 1.4954] | 1.4191 | 1.4872 |
| health_ms | p99 | 1.4612 | 0.0276 | [1.4270, 1.4954] | 1.4191 | 1.4872 |
| models_ms | p50 | 0.0799 | 0.0070 | [0.0712, 0.0886] | 0.0703 | 0.0899 |
| models_ms | p95 | 0.3128 | 0.0513 | [0.2492, 0.3765] | 0.2713 | 0.4007 |
| models_ms | p99 | 0.3128 | 0.0513 | [0.2492, 0.3765] | 0.2713 | 0.4007 |
| action_ms | p50 | 3.0215 | 0.0101 | [3.0090, 3.0341] | 3.0111 | 3.0373 |
| action_ms | p95 | 3.3221 | 0.2482 | [3.0140, 3.6303] | 3.0808 | 3.7207 |
| action_ms | p99 | 3.3221 | 0.2482 | [3.0140, 3.6303] | 3.0808 | 3.7207 |
| chat_ms | p50 | 0.9820 | 0.0294 | [0.9456, 1.0184] | 0.9473 | 1.0235 |
| chat_ms | p95 | 1.0853 | 0.0586 | [1.0125, 1.1581] | 1.0108 | 1.1735 |
| chat_ms | p99 | 1.0853 | 0.0586 | [1.0125, 1.1581] | 1.0108 | 1.1735 |

## Guard overhead

real Granite Guardian 3.1 2B CPU latency ~1.44-2.16 s per classification; two classifications per guarded chat (see guard/RESULTS.md).

## Limitations

- Kernel mode measures the deny path with an empty capability set (batch-timed); allow-path latency is covered by gateway action benchmarks.
- Gateway mode uses the fixture model and loopback HTTP; it is not real inference performance.
- Confidence intervals are Student-t 95% intervals over repeated process/run trials; latencies are not independently sampled per request.
- Single host (Windows, CPU-only); no GPU or Linux numbers are claimed.

