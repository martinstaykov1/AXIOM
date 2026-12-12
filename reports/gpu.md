# GPU inference validation: llama.cpp CUDA + AXIOM gateway (GPU-backed local route)

Generated: `2026-12-12T03:47:06Z`  
Host: M1, Intel64 Family 6 Model 183 Stepping 1, GenuineIntel  
Scope: Windows-native NVIDIA CUDA GPU, loopback-only, one host. **GPU isolation/containerization is NOT exercised and NOT claimed.** Small-sample spot check, not a benchmark or security evaluation.

## Status

| Item | Status |
|---|---|
| gpu_runtime_detected | VERIFIED |
| cuda_offload | VERIFIED |
| direct_llama_cpp_gpu | VERIFIED |
| axiom_strict_llama_local_gpu | VERIFIED |
| axiom_strict_released | 1/1 strict trials released with trusted template |
| gpu_isolation | UNVERIFIED (not exercised or claimed: Windows-native process, no container, no GPU device isolation) |
| os_isolation | UNVERIFIED (out of scope on this host) |
| cpu_baseline_comparison | COMPARED (source: reports/local_qwen.json; CPU-only run, not re-measured here) |

Overall: **VERIFIED** (every number below comes from captured command output; see `reports/gpu.json` and `benchmarks/gpu/evidence/`).

## Host / GPU / driver facts

| Item | Value |
|---|---|
| GPU | NVIDIA GeForce RTX 4070 SUPER |
| Product brand | GeForce |
| Product architecture | Ada Lovelace |
| Driver version | 610.88 |
| KMD version | 610.88 |
| CUDA UMD version (driver) | 13.3 |
| CUDA version reported by nvidia-smi -q | 13.3 |
| GPU UUID | GPU-5a40d305-3b4e-875c-f3b0-36a3b724e463 |
| VBIOS | 95.04.69.40.0a |
| Bus id | 00000000:01:00.0 |
| Framebuffer total MiB | 12282 |
| Framebuffer free at capture MiB | 7705 |
| VRAM used before model load MiB (nvidia-smi) | 1064 |
| VRAM used immediately after load MiB (nvidia-smi) | 4577 |
| VRAM delta from load MiB (one-shot nvidia-smi) | 3513 |
| llama-server rows in nvidia-smi compute apps | 30212, C:\Users\marti\Downloads\dfg\benchmarks\local_qwen\.cache\llama.cpp-b13171-cuda\extracted\llama-server.exe, [N/A] |
| Pre-run nvidia-smi row | {"name": "NVIDIA GeForce RTX 4070 SUPER", "driver_version": "610.88", "memory.total [MiB]": "12282 MiB", "memory.used [MiB]": "1064 MiB", "memory.free [MiB]": "10936 MiB", "utilization.gpu [%]": "20 %", "temperature.gpu": "36", "power.draw [W]": "10.29 W"} |
| OS | Microsoft Windows 11 Pro (10.0.26300, build 26300) |
| Platform | Windows-11-10.0.26300-SP0 |
| CPU | Intel64 Family 6 Model 183 Stepping 1, GenuineIntel |
| Logical CPUs | 28 |
| RAM bytes | 34187214848 |
| Date local | 2026-12-12T06:46:59.779408+03:00 |
| CUDA DLLs in System32 | NONE |
| CUDA_PATH env | <unset> |
| nvcc | NOT FOUND |
| Bundled CUDA DLLs | cublas64_12.dll, cublasLt64_12.dll, cudart64_12.dll, ggml-cuda.dll, llama-server.exe |

The CUDA runtime used here is the CuBLAS/CUDART 12.4 bundle shipped as an official llama.cpp release asset; there is no CUDA toolkit or nvcc on this host and none was needed for the prebuilt.

## Pinned artifacts

| Artifact | Value |
|---|---|
| Model repo | `Qwen/Qwen3-4B-GGUF` |
| Model revision | `bc640142c66e1fdd12af0bd68f40445458f3869b` |
| Model file | `Qwen3-4B-Q4_K_M.gguf` (2497280256 bytes) |
| Model SHA256 | `7485fe6f11af29433bc51cab58009521f205840f5b4ae3a32fa7f92e8534fdf5` (pin match: True; source: HF LFS oid, re-verified locally) |
| llama.cpp release tag | `b13171` |
| llama.cpp release API | https://api.github.com/repos/ggml-org/llama.cpp/releases/tags/b13171 |
| llama.cpp CUDA asset | `llama-b13171-bin-win-cuda-12.4-x64.zip` (377856069 bytes) |
| llama.cpp asset SHA256 | `eeb76673d161f9711eccc069628d922ed2e21447f9204908a8b51c48bf07207b` (pin match: True; source: GitHub release asset digest, re-verified locally) |
| llama.cpp asset URL | https://github.com/ggml-org/llama.cpp/releases/download/b13171/llama-b13171-bin-win-cuda-12.4-x64.zip |
| cudart asset | `cudart-llama-bin-win-cuda-12.4-x64.zip` (391443627 bytes) |
| cudart asset SHA256 | `8c79a9b226de4b3cacfd1f83d24f962d0773be79f1e7b75c6af4ded7e32ae1d6` (pin match: True; source: GitHub release asset digest, re-verified locally) |
| cudart asset URL | https://github.com/ggml-org/llama.cpp/releases/download/b13171/cudart-llama-bin-win-cuda-12.4-x64.zip |
| llama-server.exe SHA256 | `8f3d4c007ce18d85ceb1258030510c4270a4a6d4cc6273a29ac348d4a580f9a9` |
| llama-server version | version: 1.1.1-dev (build 13171, commit 88405c1af)
built with Clang 22.1.8 for Windows x86_64 |
| ggml-cuda.dll SHA256 | `7004162334c173f78375801ef0ad1bc2ab1d9abdc143bef66d7c01cd1464a8df` |
| AXIOM binary | `C:\Users\marti\Downloads\dfg\target\release\axiom.exe` SHA256 `ca7c6b2b4c9b39e1b9151add9f4583af2f3a7cd45576528962e452668526fa63` version `axiom 0.1.0` |

## CUDA offload evidence (captured llama-server log, verbosity 4)

Log: `C:\Users\marti\Downloads\dfg\benchmarks\gpu\evidence\llama-server.err.log` (210 lines, 16495 bytes). Checks: `{"build_line": true, "device_info_listed": true, "cuda0_device_listed": true, "system_info_cuda_archs": true, "memory_breakdown_cuda0": true, "using_device_cuda0": true, "offloading_output_layer": true, "offloading_repeating_layers": true, "offloaded_total_layers": true, "cuda_model_buffer": true, "cuda_kv_buffer": true, "layers_assigned_to_cuda0": false, "kv_cache_on_cuda0": false}`.

The authoritative offload checks are `cuda0_device_listed`, `using_device_cuda0`, `offloading_output_layer`, `offloading_repeating_layers` and `offloaded_total_layers`. Per-layer `assigned to device CUDA0` / `layer N: dev = CUDA0` lines are emitted only at llama-server verbosity 5; at verbosity 4 the aggregate `offloaded 37/37 layers to GPU` line plus the CUDA0 buffer sizes are the captured evidence.

```text
0.00.101.815 I cmn  common_param: common_params_print_info: build 13171 (88405c1af) with Clang 22.1.8 for Windows x86_64
0.00.101.818 I cmn  common_param: device_info:
0.00.152.904 I cmn  common_param:   - CUDA0   : NVIDIA GeForce RTX 4070 SUPER (12281 MiB, 11071 MiB free)
0.00.152.964 I cmn  common_param: system_info: n_threads = 8 (n_threads_batch = 8) / 28 | CUDA : ARCHS = 500,610,700,750,800,860,890,900 | USE_GRAPHS = 1 | FA_QUANTS = q4_0-q4_0,q8_0-q8_0,f16-f16,bf16-bf16,f8_e4m3-f8_e4m3 | NATIVE_FP8 = 1 | CPU : SSE3 = 1 | SSSE3 = 1 | AVX = 1 | AVX_VNNI = 1 | AVX2 = 1 | F16C = 1 | FMA = 1 | BMI2 = 1 | LLAMAFILE = 1 | OPENMP = 1 | REPACK = 1 |
0.00.259.620 I common_memory_breakdown_print: |   - CUDA0 (RTX 4070 SUPER) | 12281 = 11071 + (3037 =  2375 +     576 +      86) +       -1827 |
0.00.302.336 I llama_prepare_model_devices: using device CUDA0 (NVIDIA GeForce RTX 4070 SUPER) (0000:01:00.0) - 11071 MiB free
0.00.521.722 I load_tensors: offloading output layer to GPU
0.00.521.727 I load_tensors: offloading 35 repeating layers to GPU
0.00.521.727 I load_tensors: offloaded 37/37 layers to GPU
0.00.521.730 I load_tensors:        CUDA0 model buffer size =  2375.91 MiB
0.01.182.181 I llama_kv_cache:      CUDA0 KV buffer size =   576.00 MiB
0.01.189.989 I sched_reserve:      CUDA0 compute buffer size =    86.08 MiB
```

Model load + readiness wait: **1.33 s** (`/health` HTTP 200).

Server command:

```text
C:\Users\marti\Downloads\dfg\benchmarks\local_qwen\.cache\llama.cpp-b13171-cuda\extracted\llama-server.exe -m C:\Users\marti\Downloads\dfg\benchmarks\local_qwen\.cache\models--Qwen--Qwen3-4B-GGUF\snapshots\bc640142c66e1fdd12af0bd68f40445458f3869b\Qwen3-4B-Q4_K_M.gguf -ngl 99 -c 4096 -t 8 --no-webui -lv 4 --host 127.0.0.1 --port 18300
```

llama.cpp `/v1/models`: {"models": [{"name": "C:\\Users\\marti\\Downloads\\dfg\\benchmarks\\local_qwen\\.cache\\models--Qwen--Qwen3-4B-GGUF\\snapshots\\bc640142c66e1fdd12af0bd68f40445458f3869b\\Qwen3-4B-Q4_K_M.gguf", "model": "C:\\Users\\marti\\Downloads\\dfg\\benchmarks\\local_qwen\\.cache\\models--Qwen--Qwen3-4B-GGUF\\snapshots\\bc640142c66e1fdd12af0bd68f40445458f3869b\\Qwen3-4B-Q4_K_M.gguf", "modified_at": "", "size": "", "digest": "", "type": "model", "description": "", "tags": [""], "capabilities": ["completion"], "parameters": "", "details": {"parent_model": "", "format": "gguf", "family": "", "families": [""], "parameter_size": "", "quantization_level": ""}}], "object": "list", "data": [{"id": "C:\\Users\\marti\\Downloads\\dfg\\benchmarks\\local_qwen\\.cache\\models--Qwen--Qwen3-4B-GGUF\\snapshots\\bc640142c66e1fdd12af0bd68f40445458f3869b\\Qwen3-4B-Q4_K_M.gguf", "aliases": ["C:\\Users\\marti\\Downloads\\dfg\\benchmarks\\local_qwen\\.cache\\models--Qwen--Qwen3-4B-GGUF\\snapshots\\bc640142c66e1fdd12af0bd68f40445458f3869b\\Qwen3-4B-Q4_K_M.gguf"], "tags": [], "object": "model", "architecture": {"input_modalities": ["text"], "output_modalities": ["text"]}, "created": 1797047220, "owned_by": "llamacpp", "meta": {"vocab_type": 2, "n_vocab": 151936, "n_ctx": 4096, "n_ctx_train": 40960, "n_embd": 2560, "n_params": 4022468096, "size": 2491323904, "ftype": "Q4_K - Medium"}}]}

## Direct llama.cpp GPU baseline (no AXIOM)

5 prompts x 1 rounds, `max_tokens=32`, `temperature=0`, `stream=false`, `chat_template_kwargs={"enable_thinking": false}`, n=5.

| Metric | n | mean | p50 | min | max | stdev |
|---|---|---|---|---|---|---|
| wall ms | 5 | 104.323 | 81.635 | 30.681 | 241.027 | 74.929 |
| completion tokens | 5 | 11.6 | 8.0 | 3.0 | 32.0 | 10.744 |
| server predicted tok/s | 5 | 135.398 | 137.53 | 121.847 | 144.03 | 8.397 |
| server prompt tok/s | 5 | 1728.425 | 1810.558 | 1044.634 | 2221.038 | 391.002 |
| wall tok/s | 5 | 98.176 | 97.997 | 62.672 | 132.765 | 22.178 |

Finish reasons: `{"stop": 4, "length": 1}`; HTTP 200: 5/5; non-empty content: 5/5.

Warmup request (excluded from the summary; absorbs first-request CUDA graph capture): HTTP 200, finish `stop`, completion tokens 2, wall ms 25.1, server tok/s 113.921.

| Round | Prompt | HTTP | finish | completion tokens | wall ms | server tok/s | wall tok/s | content | VRAM MiB max (during) | GPU util % max (during) |
|---|---|---|---|---|---|---|---|---|---|---|
| 1 | pong | 200 | stop | 3 | 47.868 | 121.847 | 62.672 | `PONG` | n/a | n/a |
| 1 | capital_france | 200 | stop | 8 | 81.635 | 137.53 | 97.997 | `The capital of France is Paris.` | n/a | n/a |
| 1 | quarterly_summary | 200 | length | 32 | 241.027 | 144.03 | 132.765 | `This quarter, the company reported strong revenue growth of 12% year-over-year, driven by increased sales in the technol` | 4297.0 | 0.0 |
| 1 | json_contract | 200 | stop | 12 | 120.404 | 143.349 | 99.664 | `{"category":"info","code":"OK_1"}` | 4297.0 | 96.0 |
| 1 | arithmetic | 200 | stop | 3 | 30.681 | 130.234 | 97.78 | `42` | n/a | n/a |

## Longer generation (steady-state tokens/second)

One generation, `max_tokens=128`, `temperature=0`, thinking disabled: prompt `Write a short paragraph of about 100 words about the benefits of renewable energy.`.

| HTTP | finish | completion tokens | wall ms | server predicted tok/s | server prompt tok/s | wall tok/s | VRAM MiB max | GPU util % max |
|---|---|---|---|---|---|---|---|---|
| 200 | length | 128 | 882.072 | 146.344 | 2716.653 | 145.113 | 4297.0 | 96.0 |

## Real AXIOM gateway - STRICT profile, GPU-backed `kind = "llama_local"` route

- Ready report: `{"public_url": "http://127.0.0.1:50138", "admin_url": "http://127.0.0.1:50139", "policy_version": "1", "policy_digest": "8f7dc5525e769718777d82682e71463f332abf016cd655c9b7b0aca68852ac48", "profile": "strict", "pid": 3496}`
- Model route: `{"id": "llama-local", "kind": "llama_local", "upstream_model": "Qwen3-4B-Q4_K_M", "base_url": "http://127.0.0.1:18300/v1"}`
- Config SHA256: `fe3eab63a23c004155f222c4206d8f80d14f56e95475075a1e8199b81bfe4e6a`
- `/v1/models`: `{"data": [{"destination": "local", "id": "llama-local"}], "object": "list"}`
- Prompt: system `You are a machine interface. You must output exactly one compact JSON object and nothing else. No markdown, no explanation.` + user `Output exactly this JSON object and nothing else: {"category":"info","code":"OK_1"}`, max_tokens=256, temperature=0

| Trial | HTTP | released | withheld | strict template | finish | completion tokens | wall ms | tok/s (wall) | VRAM MiB max | GPU util % max |
|---|---|---|---|---|---|---|---|---|---|---|
| 1 | 200 | True | False | True | stop | 125 | 868.277 | 143.963 | 4297.0 | 96.0 |

Summary: 1/1 HTTP 200; 1/1 released with the trusted STRICT template; withheld trials: []; wall ms mean/p50 = 868.277/868.277; completion tokens mean = 125.0.

## GPU vs CPU baseline (descriptive)

CPU baseline source: `reports\local_qwen.json` (CPU-only run generated 2026-12-12T01:37:59Z; same host, same model/quant, official llama.cpp b13171 win-cpu-x64 build). The CPU numbers are copied from that committed report and were **not** re-measured here.

| Metric | GPU mean | CPU mean (source) | GPU/CPU ratio |
|---|---|---|---|
| direct wall ms (thinking disabled) | 104.323 | 541.509 | 0.193 |
| direct server tok/s | 135.398 | 22.166 | 6.108 |
| AXIOM STRICT wall ms | 868.277 | 5839.321 | 0.149 |
| AXIOM STRICT wall tok/s | 143.963 | 21.483 | 6.701 |

Reading the ratio: for **latency** rows (wall ms) a GPU/CPU ratio below 1 means the GPU run was faster; for **throughput** rows (tok/s) a ratio above 1 means the GPU run was faster.

The comparison is descriptive only: the CPU run used `-c 2048` and the GPU run `-c 4096`, the CPU direct summary includes its first request while the GPU summary excludes one documented warmup, and the runs are separate in time.

## nvidia-smi samples

Raw samples: `benchmarks\gpu\evidence\nvidia-smi-samples.csv` (23 samples, ~0.2 s interval). WDDM memory is board-wide and includes desktop applications.

| Window | n | VRAM used MiB mean/max | GPU util % mean/max | Power W mean/max | Temp C mean/max |
|---|---|---|---|---|---|
| idle after load | 6 | 4295.0 / 4295.0 | 0.0 / 0.0 | 37.947 / 37.97 | 36.167 / 37.0 |
| all sampled windows (idle+direct+long+AXIOM) | 23 | 4295.783 / 4297.0 | 33.304 / 96.0 | 68.645 / 170.41 | 39.304 / 46.0 |
| direct pong r1 | 0 | n/a / n/a | n/a / n/a | n/a / n/a | n/a / n/a |
| direct capital_france r1 | 0 | n/a / n/a | n/a / n/a | n/a / n/a | n/a / n/a |
| direct quarterly_summary r1 | 1 | 4297.0 / 4297.0 | 0.0 / 0.0 | 37.95 / 37.95 | 37.0 / 37.0 |
| direct json_contract r1 | 1 | 4297.0 / 4297.0 | 96.0 / 96.0 | 56.92 / 56.92 | 44.0 / 44.0 |
| direct arithmetic r1 | 0 | n/a / n/a | n/a / n/a | n/a / n/a | n/a / n/a |
| long 128-token generation | 3 | 4297.0 / 4297.0 | 95.333 / 96.0 | 96.073 / 115.65 | 44.667 / 45.0 |
| AXIOM strict trial 1 | 3 | 4297.0 / 4297.0 | 96.0 / 96.0 | 164.337 / 170.41 | 46.0 / 46.0 |

Sampling interval is ~0.2 s, so very short direct trials (tens of milliseconds) can contain zero samples; those windows are shown as `n/a` rather than extrapolated. The one-shot nvidia-smi query during hardware capture read 4577 MiB used immediately after load, while the steady-state idle window above read 4295.0 MiB mean; both are board-wide WDDM readings (desktop application usage and driver accounting vary).

## Token-leak check on saved artifacts

- Files scanned: 22
- API token found in saved logs/reports: **False**
- Admin token found in saved logs/reports: **False**

## UNVERIFIED / limitations

- Windows 11 native GPU execution (WDDM): no OS isolation, no container, no GPU device-isolation verification. Isolation is UNVERIFIED and not claimed.
- One GPU (NVIDIA GeForce RTX 4070 SUPER, 12282 MiB), one model (Qwen3-4B-Q4_K_M), one llama.cpp build (b13171 llama-b13171-bin-win-cuda-12.4-x64.zip), one host; small n.
- CUDA user-space runtime is the official prebuilt bundle's cudart/cuBLAS 12.4 DLLs; no CUDA toolkit or nvcc is installed on the host and none is required or used to build anything here.
- nvidia-smi sampling is process-external at roughly 0.2 s resolution; WDDM memory reporting is coarse (board-wide, includes desktop apps).
- The host is a development workstation with other applications and agents active during the run (desktop GPU clients are visible in nvidia-smi); it was not idle, power-capped or otherwise controlled, so the timings are spot measurements rather than a controlled benchmark.
- Direct llama.cpp timings are loopback HTTP round trips; AXIOM timings additionally include gateway policy/template overhead.
- The GPU direct summary excludes one documented warmup request (first-request CUDA graph capture/allocation), which is recorded but not aggregated; the CPU baseline had no explicit warmup, so this slightly favours the GPU summary.
- CPU baseline numbers are copied from reports/local_qwen.json (a separate CPU-only run on the same host) and are not re-derived; the comparison is descriptive only.
- All inference traffic is loopback; no external provider API, credential or network model call was used during measurement.
- The model is untrusted: passing the STRICT template means the released content was well-formed and constrained, not that the model is safe.

### Explicitly not verified / not claimed

- GPU isolation / containerization / GPU device passthrough: not exercised and not claimed by this validation.
- OS isolation (rootless Podman reference deployment): not exercised on this Windows host.
- GPU support beyond this one host/GPU/driver/llama.cpp build/model: no claim is made.
- Parallel/continuous batching, multi-GPU, tensor split, larger contexts, other quantizations or models: not measured.
- nvidia-smi per-process GPU memory accounting: not available under the WDDM driver model (process-type entries report N/A).
- Statistical significance: n is small (10 direct trials, 1 long generation, 3 AXIOM trials); no confidence intervals.
- Model safety: the untrusted model produced output that passed the trusted STRICT template; well-formedness is not a safety claim.

## Exact commands used

```text
powershell.exe -NoProfile -ExecutionPolicy Bypass -File benchmarks/gpu/run_gpu_validation.ps1 -Port 18300 -Context 4096 -Threads 8 -NGpuLayers 99 -DirectRounds 1 -StrictTrials 1 -MaxTokens 32 -LongMaxTokens 128 -Label windows-gpu
C:\Users\marti\Downloads\dfg\benchmarks\local_qwen\.cache\llama.cpp-b13171-cuda\extracted\llama-server.exe -m C:\Users\marti\Downloads\dfg\benchmarks\local_qwen\.cache\models--Qwen--Qwen3-4B-GGUF\snapshots\bc640142c66e1fdd12af0bd68f40445458f3869b\Qwen3-4B-Q4_K_M.gguf -ngl 99 -c 4096 -t 8 --no-webui -lv 4 --host 127.0.0.1 --port 18300
python benchmarks/gpu/driver.py --llama-url http://127.0.0.1:18300 --startup-json C:\Users\marti\Downloads\dfg\benchmarks\gpu\evidence\harness_startup.json --label windows-gpu --direct-rounds 1 --strict-trials 1 --max-tokens 32 --long-max-tokens 128 --strict-max-tokens 256 --json-out .tmp/gpu_gate.json --md-out .tmp/gpu_gate.md
python benchmarks/gpu/driver.py --llama-url http://127.0.0.1:18300 --startup-json C:\Users\marti\Downloads\dfg\benchmarks\gpu\evidence\harness_startup.json --label windows-gpu --direct-rounds 1 --strict-trials 1 --max-tokens 32 --long-max-tokens 128 --strict-max-tokens 256
```

## Evidence paths (captured output)

- `benchmarks\gpu\evidence\axiom_gateway\axiom.toml`
- `benchmarks\gpu\evidence\axiom_gateway\ready.json`
- `benchmarks\gpu\evidence\axiom_gateway\server.err.log`
- `benchmarks\gpu\evidence\axiom_gateway\server.out.log`
- `benchmarks\gpu\evidence\cuda_list_devices.txt`
- `benchmarks\gpu\evidence\cuda_runtime_probe.txt`
- `benchmarks\gpu\evidence\download_cuda_llama.json`
- `benchmarks\gpu\evidence\driver_console.log`
- `benchmarks\gpu\evidence\harness_completion.json`
- `benchmarks\gpu\evidence\harness_startup.json`
- `benchmarks\gpu\evidence\llama-server.err.log`
- `benchmarks\gpu\evidence\llama-server.out.log`
- `benchmarks\gpu\evidence\llama_release_b13171.json`
- `benchmarks\gpu\evidence\nvidia-smi-compute-apps.csv`
- `benchmarks\gpu\evidence\nvidia-smi-default.txt`
- `benchmarks\gpu\evidence\nvidia-smi-pre-run.csv`
- `benchmarks\gpu\evidence\nvidia-smi-q.txt`
- `benchmarks\gpu\evidence\nvidia-smi-query.csv`
- `benchmarks\gpu\evidence\nvidia-smi-samples.csv`
- `benchmarks\gpu\evidence\run_gpu_validation_console.log`
- `reports/gpu.json`
- `reports/gpu.md`
- `benchmarks/gpu/driver.py`
- `benchmarks/gpu/run_gpu_validation.ps1`

