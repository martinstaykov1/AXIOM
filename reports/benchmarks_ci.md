# AXIOM benchmark confidence intervals (Phase 10)

Status: **COMPLETE**  
Commit: `715238f9ca704262c0c1ea99e719218eb7e69b6c`  
Generated (UTC): 2026-12-12T01:44:48Z  
Binary SHA256: `BA260CB57729E15C223AA5350BA2BC6D36213101AF1B0C395AFD00AC658E1CD8`  

Scope: CPU/fixture microbenchmarks on the development host with repeated trials; NOT real Qwen/llama.cpp inference, GPU, agent-dataset or cross-model measurements. Guard classifier overhead is measured separately in guard/RESULTS.md.

Trials: 5; kernel 5000 decisions/trial; gateway 8 iterations/endpoint/trial.

## Kernel authorize() deny path (nanoseconds per decision)

| Metric | Mean | SD | 95% CI | Min | Max |
|---|---|---|---|---|---|
| p50 | 39.44 | 1.08 | [38.10, 40.78] | 38.20 | 40.70 |
| p95 | 43.76 | 4.08 | [38.70, 48.82] | 40.30 | 48.60 |
| p99 | 43.76 | 4.08 | [38.70, 48.82] | 40.30 | 48.60 |

## Gateway end-to-end (milliseconds, loopback + fixture model)

| Endpoint | Metric | Mean | SD | 95% CI | Min | Max |
|---|---|---|---|---|---|---|
| health_ms | p50 | 0.0720 | 0.0163 | [0.0518, 0.0922] | 0.0563 | 0.0907 |
| health_ms | p95 | 1.3373 | 0.0983 | [1.2153, 1.4594] | 1.2221 | 1.4276 |
| health_ms | p99 | 1.3373 | 0.0983 | [1.2153, 1.4594] | 1.2221 | 1.4276 |
| models_ms | p50 | 0.0639 | 0.0100 | [0.0515, 0.0763] | 0.0510 | 0.0756 |
| models_ms | p95 | 0.2525 | 0.0255 | [0.2208, 0.2842] | 0.2268 | 0.2907 |
| models_ms | p99 | 0.2525 | 0.0255 | [0.2208, 0.2842] | 0.2268 | 0.2907 |
| action_ms | p50 | 2.7251 | 0.0249 | [2.6942, 2.7560] | 2.6937 | 2.7625 |
| action_ms | p95 | 2.9682 | 0.2509 | [2.6567, 3.2797] | 2.8280 | 3.4155 |
| action_ms | p99 | 2.9682 | 0.2509 | [2.6567, 3.2797] | 2.8280 | 3.4155 |
| chat_ms | p50 | 0.8954 | 0.0126 | [0.8799, 0.9110] | 0.8815 | 0.9122 |
| chat_ms | p95 | 0.9547 | 0.0295 | [0.9181, 0.9913] | 0.9118 | 0.9880 |
| chat_ms | p99 | 0.9547 | 0.0295 | [0.9181, 0.9913] | 0.9118 | 0.9880 |

## Guard overhead

real Granite Guardian 3.1 2B CPU latency ~1.44-2.16 s per classification; two classifications per guarded chat (see guard/RESULTS.md).

## Limitations

- Kernel mode measures the deny path with an empty capability set (batch-timed); allow-path latency is covered by gateway action benchmarks.
- Gateway mode uses the fixture model and loopback HTTP; it is not real inference performance.
- Confidence intervals are Student-t 95% intervals over repeated process/run trials; latencies are not independently sampled per request.
- Single host (Windows, CPU-only); no GPU or Linux numbers are claimed.

