# AXIOM benchmark confidence intervals (Phase 10)

Status: **COMPLETE**  
Commit: `c26f0f209f232139df178027d443763d4b41c690`  
Generated (UTC): 2026-12-12T12:51:22Z  
Binary SHA256: `31EADAD8A60514CE1F61AF883A71454DDDA9F203D12C5C2FB83AA17189CC01E4`  

Scope: CPU/fixture microbenchmarks on the development host with repeated trials; NOT real Qwen/llama.cpp inference, GPU, agent-dataset or cross-model measurements. Guard classifier overhead is measured separately in guard/RESULTS.md.

Trials: 5; kernel 5000 decisions/trial; gateway 8 iterations/endpoint/trial.

## Kernel authorize() deny path (nanoseconds per decision)

| Metric | Mean | SD | 95% CI | Min | Max |
|---|---|---|---|---|---|
| p50 | 39.10 | 0.55 | [38.42, 39.78] | 38.50 | 40.00 |
| p95 | 43.12 | 2.43 | [40.11, 46.13] | 41.30 | 47.30 |
| p99 | 43.12 | 2.43 | [40.11, 46.13] | 41.30 | 47.30 |

## Gateway end-to-end (milliseconds, loopback + fixture model)

| Endpoint | Metric | Mean | SD | 95% CI | Min | Max |
|---|---|---|---|---|---|---|
| health_ms | p50 | 0.0899 | 0.0223 | [0.0622, 0.1176] | 0.0578 | 0.1137 |
| health_ms | p95 | 1.4202 | 0.1330 | [1.2550, 1.5853] | 1.2847 | 1.6296 |
| health_ms | p99 | 1.4202 | 0.1330 | [1.2550, 1.5853] | 1.2847 | 1.6296 |
| models_ms | p50 | 0.0860 | 0.0143 | [0.0682, 0.1037] | 0.0735 | 0.1095 |
| models_ms | p95 | 0.3326 | 0.0797 | [0.2337, 0.4315] | 0.2759 | 0.4724 |
| models_ms | p99 | 0.3326 | 0.0797 | [0.2337, 0.4315] | 0.2759 | 0.4724 |
| action_ms | p50 | 3.0476 | 0.0330 | [3.0065, 3.0886] | 3.0240 | 3.1041 |
| action_ms | p95 | 3.8690 | 1.5047 | [2.0010, 5.7370] | 3.0923 | 6.5548 |
| action_ms | p99 | 3.8690 | 1.5047 | [2.0010, 5.7370] | 3.0923 | 6.5548 |
| chat_ms | p50 | 0.9857 | 0.0209 | [0.9598, 1.0116] | 0.9566 | 1.0126 |
| chat_ms | p95 | 1.4137 | 0.5199 | [0.7683, 2.0591] | 1.1299 | 2.3406 |
| chat_ms | p99 | 1.4137 | 0.5199 | [0.7683, 2.0591] | 1.1299 | 2.3406 |

## Guard overhead

real Granite Guardian 3.1 2B CPU latency ~1.44-2.16 s per classification; two classifications per guarded chat (see guard/RESULTS.md).

## Limitations

- Kernel mode measures the deny path with an empty capability set (batch-timed); allow-path latency is covered by gateway action benchmarks.
- Gateway mode uses the fixture model and loopback HTTP; it is not real inference performance.
- Confidence intervals are Student-t 95% intervals over repeated process/run trials; latencies are not independently sampled per request.
- Single host (Windows, CPU-only); no GPU or Linux numbers are claimed.

