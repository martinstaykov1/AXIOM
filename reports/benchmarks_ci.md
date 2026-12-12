# AXIOM benchmark confidence intervals (Phase 10)

Status: **COMPLETE**  
Commit: `ede50ded3e11abd072d95c06a33d70d038b515bc`  
Generated (UTC): 2026-12-12T01:50:40Z  
Binary SHA256: `BA260CB57729E15C223AA5350BA2BC6D36213101AF1B0C395AFD00AC658E1CD8`  

Scope: CPU/fixture microbenchmarks on the development host with repeated trials; NOT real Qwen/llama.cpp inference, GPU, agent-dataset or cross-model measurements. Guard classifier overhead is measured separately in guard/RESULTS.md.

Trials: 5; kernel 5000 decisions/trial; gateway 8 iterations/endpoint/trial.

## Kernel authorize() deny path (nanoseconds per decision)

| Metric | Mean | SD | 95% CI | Min | Max |
|---|---|---|---|---|---|
| p50 | 39.96 | 2.99 | [36.25, 43.67] | 38.40 | 45.30 |
| p95 | 46.60 | 8.76 | [35.73, 57.47] | 39.90 | 59.10 |
| p99 | 46.60 | 8.76 | [35.73, 57.47] | 39.90 | 59.10 |

## Gateway end-to-end (milliseconds, loopback + fixture model)

| Endpoint | Metric | Mean | SD | 95% CI | Min | Max |
|---|---|---|---|---|---|---|
| health_ms | p50 | 0.0702 | 0.0056 | [0.0633, 0.0771] | 0.0624 | 0.0758 |
| health_ms | p95 | 6.0417 | 10.5282 | [-7.0288, 19.1121] | 1.1982 | 24.8739 |
| health_ms | p99 | 6.0417 | 10.5282 | [-7.0288, 19.1121] | 1.1982 | 24.8739 |
| models_ms | p50 | 0.0724 | 0.0155 | [0.0532, 0.0916] | 0.0529 | 0.0884 |
| models_ms | p95 | 0.2897 | 0.0400 | [0.2401, 0.3394] | 0.2334 | 0.3385 |
| models_ms | p99 | 0.2897 | 0.0400 | [0.2401, 0.3394] | 0.2334 | 0.3385 |
| action_ms | p50 | 2.8277 | 0.1014 | [2.7019, 2.9536] | 2.6894 | 2.9487 |
| action_ms | p95 | 3.6177 | 0.8521 | [2.5599, 4.6755] | 2.8142 | 4.8684 |
| action_ms | p99 | 3.6177 | 0.8521 | [2.5599, 4.6755] | 2.8142 | 4.8684 |
| chat_ms | p50 | 0.9579 | 0.1250 | [0.8027, 1.1131] | 0.8872 | 1.1808 |
| chat_ms | p95 | 1.0379 | 0.1308 | [0.8755, 1.2003] | 0.9476 | 1.2683 |
| chat_ms | p99 | 1.0379 | 0.1308 | [0.8755, 1.2003] | 0.9476 | 1.2683 |

## Guard overhead

real Granite Guardian 3.1 2B CPU latency ~1.44-2.16 s per classification; two classifications per guarded chat (see guard/RESULTS.md).

## Limitations

- Kernel mode measures the deny path with an empty capability set (batch-timed); allow-path latency is covered by gateway action benchmarks.
- Gateway mode uses the fixture model and loopback HTTP; it is not real inference performance.
- Confidence intervals are Student-t 95% intervals over repeated process/run trials; latencies are not independently sampled per request.
- Single host (Windows, CPU-only); no GPU or Linux numbers are claimed.

