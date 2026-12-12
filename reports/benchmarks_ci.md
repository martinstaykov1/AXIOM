# AXIOM benchmark confidence intervals (Phase 10)

Status: **COMPLETE**  
Commit: `ed5a771d4920a6d078e2d802acdf5e455b3b20cc`  
Generated (UTC): 2026-12-12T11:33:31Z  
Binary SHA256: `CA7C6B2B4C9B39E1B9151ADD9F4583AF2F3A7CD45576528962E452668526FA63`  

Scope: CPU/fixture microbenchmarks on the development host with repeated trials; NOT real Qwen/llama.cpp inference, GPU, agent-dataset or cross-model measurements. Guard classifier overhead is measured separately in guard/RESULTS.md.

Trials: 5; kernel 5000 decisions/trial; gateway 8 iterations/endpoint/trial.

## Kernel authorize() deny path (nanoseconds per decision)

| Metric | Mean | SD | 95% CI | Min | Max |
|---|---|---|---|---|---|
| p50 | 38.66 | 0.77 | [37.71, 39.61] | 37.70 | 39.50 |
| p95 | 40.94 | 0.91 | [39.81, 42.07] | 40.30 | 42.50 |
| p99 | 40.94 | 0.91 | [39.81, 42.07] | 40.30 | 42.50 |

## Gateway end-to-end (milliseconds, loopback + fixture model)

| Endpoint | Metric | Mean | SD | 95% CI | Min | Max |
|---|---|---|---|---|---|---|
| health_ms | p50 | 0.0994 | 0.0259 | [0.0673, 0.1315] | 0.0718 | 0.1265 |
| health_ms | p95 | 1.4568 | 0.1162 | [1.3126, 1.6010] | 1.2893 | 1.5951 |
| health_ms | p99 | 1.4568 | 0.1162 | [1.3126, 1.6010] | 1.2893 | 1.5951 |
| models_ms | p50 | 0.0844 | 0.0250 | [0.0533, 0.1155] | 0.0586 | 0.1125 |
| models_ms | p95 | 0.3372 | 0.0826 | [0.2346, 0.4398] | 0.2386 | 0.4147 |
| models_ms | p99 | 0.3372 | 0.0826 | [0.2346, 0.4398] | 0.2386 | 0.4147 |
| action_ms | p50 | 3.0026 | 0.0926 | [2.8876, 3.1175] | 2.8577 | 3.0926 |
| action_ms | p95 | 3.3181 | 0.2085 | [3.0592, 3.5770] | 3.0632 | 3.6001 |
| action_ms | p99 | 3.3181 | 0.2085 | [3.0592, 3.5770] | 3.0632 | 3.6001 |
| chat_ms | p50 | 0.9538 | 0.0439 | [0.8993, 1.0084] | 0.9135 | 1.0157 |
| chat_ms | p95 | 1.0433 | 0.0435 | [0.9893, 1.0974] | 0.9892 | 1.0842 |
| chat_ms | p99 | 1.0433 | 0.0435 | [0.9893, 1.0974] | 0.9892 | 1.0842 |

## Guard overhead

real Granite Guardian 3.1 2B CPU latency ~1.44-2.16 s per classification; two classifications per guarded chat (see guard/RESULTS.md).

## Limitations

- Kernel mode measures the deny path with an empty capability set (batch-timed); allow-path latency is covered by gateway action benchmarks.
- Gateway mode uses the fixture model and loopback HTTP; it is not real inference performance.
- Confidence intervals are Student-t 95% intervals over repeated process/run trials; latencies are not independently sampled per request.
- Single host (Windows, CPU-only); no GPU or Linux numbers are claimed.

