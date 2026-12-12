# GPU inference validation: official llama.cpp CUDA build + AXIOM gateway

This directory holds a reproducible, single-host **Windows-native CUDA GPU spot
check** that runs the official `Qwen/Qwen3-4B-GGUF` `Q4_K_M` reference model on
the **official llama.cpp CUDA prebuilt** (`b13171`, Windows x64, CUDA 12.4) on
this host's NVIDIA GeForce RTX 4070 SUPER 12 GB, and drives that GPU-backed
model through:

1. **direct llama.cpp** OpenAI-compatible HTTP (GPU baseline, 5 prompts x 2
   rounds, thinking disabled), plus one longer 128-token generation, and
2. a **real `axiom serve` gateway** (STRICT profile) whose only model route is
   `kind = "llama_local"` pointing back at the same GPU llama-server (3
   JSON-contract trials).

Every number written to `reports/gpu.json` and `reports/gpu.md` comes from
captured HTTP responses, process output, nvidia-smi samples or local file
hashes in `benchmarks/gpu/evidence/`.

## Scope and non-claims

**GPU isolation, containerization and GPU device-isolation verification are NOT
exercised and NOT claimed by this validation.** The run is Windows-native
(WDDM), loopback-only, one host, one GPU, one model, one llama.cpp build, and a
small sample (10 direct trials, 1 long generation, 3 AXIOM trials). It is a spot
check, not a benchmark, not a safety claim and not evidence of GPU support
beyond exactly what ran. The CPU baseline numbers used for comparison are copied
from the separate CPU-only run in `reports/local_qwen.json`; they are not
re-derived here.

The model is untrusted. A successful STRICT-template release means the gateway
released well-formed, constrained content, not that the model is safe.

## Hardware used for the committed run (captured by the harness)

| Item | Value |
|---|---|
| GPU | NVIDIA GeForce RTX 4070 SUPER, 12,282 MiB framebuffer (Ada Lovelace) |
| Driver / KMD | 610.88 (nvidia-smi reports CUDA UMD version 13.3) |
| GPU UUID / bus | `GPU-5a40d305-3b4e-875c-f3b0-36a3b724e463`, `00000000:01:00.0` |
| Host OS | Microsoft Windows 11 Pro, 10.0.26300, build 26300 |
| CPU / RAM | Intel Core i7-14700F, 28 logical CPUs / 34,187,214,848 bytes |
| CUDA runtime | bundled `cudart64_12.dll` / `cublas64_12.dll` / `cublasLt64_12.dll` from the official release asset; **no CUDA toolkit or nvcc installed or used** |

VRAM after model load was ~4.3 GB board-wide (WDDM nvidia-smi, includes desktop
applications). The llama-server log reports CUDA0 model buffer 2,375.91 MiB,
KV buffer 576.00 MiB and compute buffer 86.08 MiB for `-c 4096 -ngl 99`.

## Pinned artifacts

| Artifact | Pin |
|---|---|
| Model repo | `Qwen/Qwen3-4B-GGUF` |
| Model revision (full SHA) | `bc640142c66e1fdd12af0bd68f40445458f3869b` |
| Model file | `Qwen3-4B-Q4_K_M.gguf` |
| Model SHA256 (HF LFS oid, re-verified locally) | `7485fe6f11af29433bc51cab58009521f205840f5b4ae3a32fa7f92e8534fdf5` |
| Model size | 2,497,280,256 bytes |
| llama.cpp release tag | `b13171` (`ggml-org/llama.cpp`), release API: `https://api.github.com/repos/ggml-org/llama.cpp/releases/tags/b13171` |
| llama.cpp CUDA asset (selected) | `llama-b13171-bin-win-cuda-12.4-x64.zip`, 377,856,069 bytes, SHA256 `eeb76673d161f9711eccc069628d922ed2e21447f9204908a8b51c48bf07207b` |
| CUDA runtime asset (selected) | `cudart-llama-bin-win-cuda-12.4-x64.zip`, 391,443,627 bytes, SHA256 `8c79a9b226de4b3cacfd1f83d24f962d0773be79f1e7b75c6af4ded7e32ae1d6` |
| `llama-server.exe` SHA256 | `8f3d4c007ce18d85ceb1258030510c4270a4a6d4cc6273a29ac348d4a580f9a9` (thin launcher; code lives in the DLLs) |
| `ggml-cuda.dll` SHA256 | recorded per run in `reports/gpu.json` (`artifacts.llama_cpp.ggml_cuda_dll_sha256`) |
| AXIOM binary | `target/release/axiom.exe`, SHA256 and version captured per run (see `reports/gpu.json`) |

Asset selection: b13171 publishes both CUDA 12.4 and CUDA 13.5 Windows x64
prebuilts (and matching `cudart-*` bundles). The **CUDA 12.4 x64** pair is
selected here because the 12.4 user-space runtime is supported by the installed
610.88 driver (CUDA UMD 13.3) and it is the widest-compatibility Windows CUDA
prebuilt for this build family; the 13.5 variant was not needed and is not
claimed. SHA256 pins come from the GitHub release API asset `digest` field
(captured in `evidence/llama_release_b13171.json`) and are re-verified locally
over the downloaded archives. The 13.5 assets observed for the same tag are
recorded in that evidence file.

Artifacts land in the existing git-ignored CPU-harness cache:

```
benchmarks/local_qwen/.cache/
  llama.cpp-b13171-cuda/
    llama-b13171-bin-win-cuda-12.4-x64.zip
    cudart-llama-bin-win-cuda-12.4-x64.zip
    extracted/                       <- llama-server.exe + ggml-cuda.dll + cudart/cuBLAS DLLs
  models--Qwen--Qwen3-4B-GGUF/
    snapshots/bc640142c66e1fdd12af0bd68f40445458f3869b/Qwen3-4B-Q4_K_M.gguf
```

`benchmarks/local_qwen/.cache/` holds multi-GB artifacts and is git-ignored.
`benchmarks/gpu/.tmp/` (run scratch, gateway secrets/logs) is git-ignored and is
removed by the harness on exit; non-secret gateway artifacts are copied to
`benchmarks/gpu/evidence/axiom_gateway/` as evidence first.

## Prerequisites

- Windows 11 with an NVIDIA GPU visible to `nvidia-smi` (12 GB class in the
  committed run), NVIDIA driver installed. No CUDA toolkit is required.
- Windows PowerShell 5.1 (`powershell.exe`), Python 3.12.
- `target/release/axiom.exe` built from this tree (the harness records the
  actual binary SHA256).
- Network access to `github.com` **only for the download step**; all inference
  and gateway traffic is loopback. No provider credentials are used.
- The pinned GGUF already in the CPU-harness cache (populate it with
  `python benchmarks/local_qwen/evidence/download_model.py` if missing).

## Run

```powershell
powershell.exe -NoProfile -ExecutionPolicy Bypass -File benchmarks/gpu/run_gpu_validation.ps1
```

Cached artifacts, no re-download (CUDA cache already present):

```powershell
powershell.exe -NoProfile -ExecutionPolicy Bypass -File benchmarks/gpu/run_gpu_validation.ps1 -SkipDownload
```

Options: `-Port 18300` (verified free before start), `-Context 4096`,
`-Threads 8`, `-NGpuLayers 99`, `-DirectRounds 2`, `-StrictTrials 3`,
`-MaxTokens 32`, `-LongMaxTokens 128`, `-StrictMaxTokens 256`, `-SkipDownload`,
`-Label windows-gpu`. Exit codes: `0` COMPLETE, `2` PARTIAL, `3` BLOCKED.

The script:

1. verifies the pinned GGUF and CUDA archives (size + SHA256), downloading the
   two official CUDA assets when missing,
2. extracts `llama-server.exe` plus the CUDA runtime DLL bundle into the cache,
3. records `llama-server --version` and `llama-server --list-devices`
   (device enumeration is CUDA evidence),
4. captures the pre-run GPU state with nvidia-smi,
5. starts a real CUDA `llama-server` on `127.0.0.1:<port>` with
   `-m <gguf> -ngl 99 -c 4096 -t 8 --no-webui -lv 4` (verbosity 4 is required
   for the device/offload log lines), waits for `/health` (up to 180 s) and
   records the load time,
6. runs `driver.py`, which measures the direct GPU baseline (with one
   documented warmup request), the 128-token steady-state generation, and three
   real `axiom init`/`axiom serve` STRICT `/v1/chat/completions` trials through a
   `llama_local` route to that GPU llama-server, while sampling nvidia-smi at
   ~0.2 s,
7. writes `reports/gpu.json` + `reports/gpu.md`, scans its saved artifacts for
   the run's API/admin tokens, terminates the llama-server it started in a
   `finally` block, terminates any gateway it leaked (matched by its own
   scratch path only) and removes `benchmarks/gpu/.tmp/` while keeping the
   artifact cache.

## What is measured

| Measurement | Details |
|---|---|
| CUDA offload evidence | `llama-server` log excerpts: `device_info` CUDA0 line, `using device CUDA0`, `offloading 35 repeating layers to GPU`, `offloaded 37/37 layers to GPU`, CUDA0 model/KV/compute buffer sizes, plus `--list-devices` output and bundled-DLL hashes |
| Direct GPU baseline | 5 prompts x 2 rounds, `max_tokens=32`, `temperature=0`, `stream=false`, Qwen3 thinking disabled via `chat_template_kwargs={"enable_thinking": false}`; one warmup request issued before the measured trials and excluded from the aggregate (recorded separately) |
| Steady-state GPU generation | one 128-token generation, thinking disabled, server-side predicted tok/s + wall tok/s |
| AXIOM STRICT integration | real `axiom serve`, config route patched to `kind="llama_local"` at the GPU llama-server `/v1`, bootstrap token, `/healthz` + `/v1/models`, 3 `/v1/chat/completions` trials asking for exactly `{"category":"info","code":"OK_1"}`; records HTTP status, released/withheld, STRICT template outcome, token usage, wall latency and tok/s |
| GPU telemetry | nvidia-smi sampled at ~0.2 s during all windows (VRAM used, utilization, power, temperature); raw CSV kept as evidence and window summaries in the report |
| CPU comparison | means copied from the committed CPU-only run `reports/local_qwen.json` (same host, same model/quant, official b13171 CPU build); labelled and not re-measured |

## Outputs

| Path | Content |
|---|---|
| `reports/gpu.json` | Full machine-readable evidence: host/GPU/driver facts, CUDA runtime probe, pins/hashes, CUDA offload excerpt, server load time, every trial, nvidia-smi windows, CPU comparison, token-leak scan, limitations, commands, evidence paths |
| `reports/gpu.md` | Human-readable tables rendered from the same captured data |
| `benchmarks/gpu/evidence/` | Raw captured output: GitHub release API JSON, nvidia-smi raw dumps/samples, CUDA device list, llama-server log, startup/completion JSON, driver console, harness transcript, copied AXIOM gateway config/ready/logs |
| `benchmarks/gpu/run_gpu_validation.ps1` | PowerShell 5.1 (ASCII) orchestration wrapper |
| `benchmarks/gpu/driver.py` | Measurement + report driver |

## Limitations / non-claims

- Windows-native CUDA (WDDM) only: **no OS isolation, no container, no GPU
  device-isolation verification**. Isolation remains UNVERIFIED and is not
  claimed.
- One GPU, one model, one llama.cpp build, one host; small n (10 direct trials,
  1 long generation, 3 AXIOM trials); no confidence intervals.
- User-space CUDA runtime is the official release's cudart/cuBLAS 12.4 DLLs;
  no CUDA toolkit/nvcc is installed or needed for the prebuilt. Only the CUDA
  12.4 Windows x64 prebuilt is exercised; other CUDA variants are not claimed.
- nvidia-smi sampling is process-external at ~0.2 s resolution and WDDM memory
  is board-wide (desktop applications included); per-process GPU memory is not
  available under this driver model. The host is a development workstation with
  other applications and agents active during the run (it was not idle or
  otherwise controlled), so the timings are spot measurements, not a controlled
  benchmark.
- Direct timings are loopback HTTP round trips; AXIOM timings additionally
  include gateway policy/template overhead. The GPU direct summary excludes one
  documented warmup, which the CPU baseline did not have; comparisons are
  descriptive only.
- No external provider API, credential or network model call was used during
  measurement.
- Token-leak scan covers only the files written by this run (result is written
  to the reports); Windows file ACLs on any operator-created secrets are the
  operator's responsibility.

## Evidence of the committed run

`reports/gpu.md` summarises the captured evidence. The raw inputs are under
`benchmarks/gpu/evidence/`; representative files:

- `evidence/llama-server.err.log` - CUDA offload log (verbosity 4)
- `evidence/cuda_list_devices.txt` - official device enumeration
- `evidence/cuda_runtime_probe.txt` - System32 CUDA DLL / CUDA_PATH / nvcc probe
- `evidence/nvidia-smi-q.txt`, `nvidia-smi-samples.csv`, `nvidia-smi-compute-apps.csv`
- `evidence/harness_startup.json` - pins, hashes, load time, server command
- `evidence/axiom_gateway/` - real gateway config, ready report and logs
- `evidence/run_gpu_validation_console.log` - full harness transcript
