# AXIOM benchmark confidence intervals (Phase 10)

Status: **COMPLETE**  
Commit: `c398ec1243a8c46e89ae16ae020a2142c6cc0528`  
Generated (UTC): 2026-12-12T02:51:14Z  
Binary SHA256: `CA7C6B2B4C9B39E1B9151ADD9F4583AF2F3A7CD45576528962E452668526FA63`  

Scope: CPU/fixture microbenchmarks on the development host with repeated trials; NOT real Qwen/llama.cpp inference, GPU, agent-dataset or cross-model measurements. Guard classifier overhead is measured separately in guard/RESULTS.md.

Trials: 5; kernel 5000 decisions/trial; gateway 8 iterations/endpoint/trial.

## Kernel authorize() deny path (nanoseconds per decision)

| Metric | Mean | SD | 95% CI | Min | Max |
|---|---|---|---|---|---|
| p50 | 38.68 | 0.90 | [37.56, 39.80] | 37.60 | 39.80 |
| p95 | 42.06 | 2.91 | [38.44, 45.68] | 40.30 | 47.20 |
| p99 | 42.06 | 2.91 | [38.44, 45.68] | 40.30 | 47.20 |

## Gateway end-to-end (milliseconds, loopback + fixture model)

| Endpoint | Metric | Mean | SD | 95% CI | Min | Max |
|---|---|---|---|---|---|---|
| health_ms | p50 | 0.0595 | 0.0065 | [0.0515, 0.0675] | 0.0547 | 0.0706 |
| health_ms | p95 | 1.1941 | 0.1603 | [0.9951, 1.3931] | 1.0931 | 1.4753 |
| health_ms | p99 | 1.1941 | 0.1603 | [0.9951, 1.3931] | 1.0931 | 1.4753 |
| models_ms | p50 | 0.0524 | 0.0050 | [0.0462, 0.0587] | 0.0450 | 0.0588 |
| models_ms | p95 | 0.2322 | 0.0062 | [0.2244, 0.2399] | 0.2235 | 0.2409 |
| models_ms | p99 | 0.2322 | 0.0062 | [0.2244, 0.2399] | 0.2235 | 0.2409 |
| action_ms | p50 | 2.5325 | 0.0361 | [2.4876, 2.5773] | 2.4982 | 2.5881 |
| action_ms | p95 | 3.3026 | 1.5817 | [1.3391, 5.2662] | 2.5655 | 6.1318 |
| action_ms | p99 | 3.3026 | 1.5817 | [1.3391, 5.2662] | 2.5655 | 6.1318 |
| chat_ms | p50 | 0.8223 | 0.0298 | [0.7853, 0.8592] | 0.7809 | 0.8557 |
| chat_ms | p95 | 0.8646 | 0.0232 | [0.8358, 0.8935] | 0.8426 | 0.8967 |
| chat_ms | p99 | 0.8646 | 0.0232 | [0.8358, 0.8935] | 0.8426 | 0.8967 |

## Guard overhead

real Granite Guardian 3.1 2B CPU latency ~1.44-2.16 s per classification; two classifications per guarded chat (see guard/RESULTS.md).

## Limitations

- Kernel mode measures the deny path with an empty capability set (batch-timed); allow-path latency is covered by gateway action benchmarks.
- Gateway mode uses the fixture model and loopback HTTP; it is not real inference performance.
- Confidence intervals are Student-t 95% intervals over repeated process/run trials; latencies are not independently sampled per request.
- Single host (Windows, CPU-only); no GPU or Linux numbers are claimed.

