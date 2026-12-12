# AXIOM benchmark confidence intervals (Phase 10)

Status: **COMPLETE**  
Commit: `f27b9818c8d8858b4afaa881124c5217a35e45ed`  
Generated (UTC): 2026-12-12T03:46:54Z  
Binary SHA256: `CA7C6B2B4C9B39E1B9151ADD9F4583AF2F3A7CD45576528962E452668526FA63`  

Scope: CPU/fixture microbenchmarks on the development host with repeated trials; NOT real Qwen/llama.cpp inference, GPU, agent-dataset or cross-model measurements. Guard classifier overhead is measured separately in guard/RESULTS.md.

Trials: 5; kernel 5000 decisions/trial; gateway 8 iterations/endpoint/trial.

## Kernel authorize() deny path (nanoseconds per decision)

| Metric | Mean | SD | 95% CI | Min | Max |
|---|---|---|---|---|---|
| p50 | 39.12 | 1.18 | [37.66, 40.58] | 38.40 | 41.20 |
| p95 | 42.00 | 3.99 | [37.05, 46.95] | 39.90 | 49.10 |
| p99 | 42.00 | 3.99 | [37.05, 46.95] | 39.90 | 49.10 |

## Gateway end-to-end (milliseconds, loopback + fixture model)

| Endpoint | Metric | Mean | SD | 95% CI | Min | Max |
|---|---|---|---|---|---|---|
| health_ms | p50 | 0.0551 | 0.0107 | [0.0418, 0.0683] | 0.0440 | 0.0727 |
| health_ms | p95 | 1.1657 | 0.0806 | [1.0656, 1.2657] | 1.1107 | 1.3077 |
| health_ms | p99 | 1.1657 | 0.0806 | [1.0656, 1.2657] | 1.1107 | 1.3077 |
| models_ms | p50 | 0.0579 | 0.0065 | [0.0499, 0.0660] | 0.0499 | 0.0674 |
| models_ms | p95 | 0.2404 | 0.0312 | [0.2017, 0.2791] | 0.2184 | 0.2938 |
| models_ms | p99 | 0.2404 | 0.0312 | [0.2017, 0.2791] | 0.2184 | 0.2938 |
| action_ms | p50 | 2.5759 | 0.0570 | [2.5052, 2.6467] | 2.5323 | 2.6733 |
| action_ms | p95 | 2.9611 | 0.4278 | [2.4300, 3.4921] | 2.5705 | 3.4789 |
| action_ms | p99 | 2.9611 | 0.4278 | [2.4300, 3.4921] | 2.5705 | 3.4789 |
| chat_ms | p50 | 0.8149 | 0.0218 | [0.7878, 0.8420] | 0.7978 | 0.8506 |
| chat_ms | p95 | 0.8704 | 0.0274 | [0.8363, 0.9044] | 0.8445 | 0.9123 |
| chat_ms | p99 | 0.8704 | 0.0274 | [0.8363, 0.9044] | 0.8445 | 0.9123 |

## Guard overhead

real Granite Guardian 3.1 2B CPU latency ~1.44-2.16 s per classification; two classifications per guarded chat (see guard/RESULTS.md).

## Limitations

- Kernel mode measures the deny path with an empty capability set (batch-timed); allow-path latency is covered by gateway action benchmarks.
- Gateway mode uses the fixture model and loopback HTTP; it is not real inference performance.
- Confidence intervals are Student-t 95% intervals over repeated process/run trials; latencies are not independently sampled per request.
- Single host (Windows, CPU-only); no GPU or Linux numbers are claimed.

