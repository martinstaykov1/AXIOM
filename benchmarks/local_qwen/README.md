# Real local Qwen3-4B inference through llama.cpp + AXIOM

This directory holds a reproducible, single-host **CPU spot check** that runs the
official `Qwen/Qwen3-4B-GGUF` `Q4_K_M` reference model on llama.cpp and drives it
through a real `axiom serve` gateway with a `kind = "llama_local"` model route
(STRICT profile), plus an optional ASSISTANT-profile path through the real pinned
Granite Guardian guard service.

It exists to close the `E25.6` "real Qwen/llama.cpp inference" UNVERIFIED item
with captured evidence. Every number written to `reports/local_qwen.json` and
`reports/local_qwen.md` comes from captured HTTP responses, process output or
local file hashes in `evidence/`.

**This is not a benchmark, not a security evaluation and not a safety claim.**
It is a small-sample (n=5/10/3) loopback measurement on one Windows host.

## Pinned artifacts

| Artifact | Pin |
|---|---|
| Model repo | `Qwen/Qwen3-4B-GGUF` |
| Revision (full SHA) | `bc640142c66e1fdd12af0bd68f40445458f3869b` |
| File | `Qwen3-4B-Q4_K_M.gguf` |
| File SHA256 (HF LFS oid, verified locally) | `7485fe6f11af29433bc51cab58009521f205840f5b4ae3a32fa7f92e8534fdf5` |
| File size | 2,497,280,256 bytes |
| llama.cpp release | tag `b13171` (`ggml-org/llama.cpp`) |
| Asset | `llama-b13171-bin-win-cpu-x64.zip` |
| Asset URL | `https://github.com/ggml-org/llama.cpp/releases/download/b13171/llama-b13171-bin-win-cpu-x64.zip` |
| Asset SHA256 (verified locally) | `5d91f747a77f5418ba825ec7f6b7a51c31fdbada720a51ad6ba3c3982525fbef` |
| Guard model (optional ASSISTANT path) | `ibm-granite/granite-guardian-3.1-2b` revision `81145486e85c6c82c01e759c0356d9d6da4d21a5`, cached by the `guard/` harness |

llama.cpp asset selection: `b13171` is the newest official Windows CPU x64
prebuilt at run time (2026-12-11); the release contains a CPU-only build, so no
GPU/CUDA claim is made. Verify the archive hash before extracting.

Downloads land in `benchmarks/local_qwen/.cache/`:

```
.cache/
  llama.cpp-b13171/
    llama-b13171-bin-win-cpu-x64.zip
    llama-b13171-bin-win-cpu-x64.zip.sha256
    extracted/llama-server.exe ...
  models--Qwen--Qwen3-4B-GGUF/
    snapshots/bc640142c66e1fdd12af0bd68f40445458f3869b/Qwen3-4B-Q4_K_M.gguf
```

`benchmarks/local_qwen/.cache/` holds multi-GB artifacts and must be
**git-ignored** (to be added to the repository `.gitignore`; this harness only
documents the requirement).

## Prerequisites

- Windows 11, PowerShell 5.1 (`powershell.exe`), no MSVC required (prebuilt
  llama.cpp binaries only).
- Python 3.12 with `huggingface_hub` (used only for the pinned model download;
  `sys.executable` is used for the guard service).
- `target/release/axiom.exe` already built (`cargo build --workspace --release --locked`).
- Network access to `huggingface.co` and `github.com` **for the download step
  only**; all inference and gateway traffic is loopback. No provider credentials.
- Optional ASSISTANT path: the pinned Granite Guardian snapshot already in
  `guard/.cache` (see `guard/RESULTS.md`); otherwise the assistant step is
  reported UNVERIFIED with the exact error.

## Run

Full run (downloads when missing, verifies pins, starts llama-server, runs
STRICT + ASSISTANT measurement, stops everything, writes reports):

```powershell
powershell.exe -NoProfile -ExecutionPolicy Bypass -File benchmarks/local_qwen/run_local_qwen.ps1
```

Cached artifacts, no guard path (faster, STRICT only):

```powershell
powershell.exe -NoProfile -ExecutionPolicy Bypass -File benchmarks/local_qwen/run_local_qwen.ps1 -SkipDownload -SkipGuard
```

Options: `-Port 18080` (verified free before start), `-Context 2048`,
`-Threads 8`, `-StrictTrials 5`, `-AssistantTrials 3`, `-SkipDownload`,
`-SkipGuard`, `-Label windows`. Exit codes: `0` COMPLETE, `2` PARTIAL,
`3` BLOCKED.

The script:
1. downloads/verifies the pinned GGUF and llama.cpp archive (SHA256 + size),
2. extracts `llama-server.exe` and records its `--version`,
3. starts `llama-server` on `127.0.0.1:<port>` with
   `-m <gguf> -c 2048 -t 8 --no-webui --host 127.0.0.1 --port <port>`,
   waits for `/health` (up to 180 s) and records the load time,
4. runs `driver.py`, which (a) measures the direct llama.cpp baseline,
   (b) starts a real `axiom init`/`axiom serve` STRICT gateway whose only model
   route is `llama_local` at `http://127.0.0.1:<port>/v1` and sends 5 strict
   contract trials, (c) optionally starts the real guard service and sends 3
   benign ASSISTANT-profile trials, then writes the reports,
5. terminates the llama-server it started in a `finally` block and verifies no
   run process remains.

No tokens are written to saved artifacts; `driver.py` scans the logs it wrote
for the run's API/admin tokens and reports the result in the JSON/Markdown.

## Outputs

| Path | Content |
|---|---|
| `reports/local_qwen.json` | Full machine-readable evidence: pins, hashes, environment, per-trial results, token-leak scan, UNVERIFIED items, exact commands |
| `reports/local_qwen.md` | Human-readable tables rendered from the same captured data |
| `benchmarks/local_qwen/evidence/` | Raw captured logs/JSON: artifact resolution, downloads, llama-server logs, harness startup evidence, driver console |
| `benchmarks/local_qwen/.tmp/` | Scratch gateway/guard configs, secrets and logs (git-ignored; `<tmp>` placeholders in reports) |

## What is measured

- Direct llama.cpp baseline: 5 prompts x 2 rounds, `max_tokens=32`,
  `temperature=0`, two chat-template modes (Qwen3 thinking enabled as shipped,
  and `chat_template_kwargs={"enable_thinking": false}`), with completion
  tokens, finish reasons, wall latency, server prompt/generation timings and
  tokens/second.
- AXIOM STRICT integration: real `axiom serve` process, `llama_local` route,
  bootstrap token, `/healthz` + `/v1/models`, then 5 `/v1/chat/completions`
  trials asking for exactly `{"category":"info","code":"OK_1"}`; each trial
  records HTTP status, whether the trusted strict template was released, the
  guard block reason/header, token usage and latency. Invalid model output is
  fail-closed by design, so a withheld result is a valid integration result,
  not a harness failure.
- ASSISTANT integration (optional): real pinned Granite Guardian CPU classifier
  over loopback, 3 benign prompts, released/withheld, guard id and guard latency.

## Limitations / non-claims

- CPU only; no GPU validation and no GPU isolation.
- No OS isolation: this is loopback HTTP on the development host, not the
  rootless-Podman reference deployment.
- Small sample (n=5/10/3), single host, single llama.cpp build; no confidence
  intervals or cross-model comparison. Not the AgentDojo/AgentDyn datasets.
- The model is untrusted. Passing the STRICT template means the output was
  well-formed and constrained; it does **not** mean the model is safe and it is
  not evidence for any "jailbreak-proof" claim.
- Qwen3 emits hidden reasoning tokens; llama-server surfaces them as
  `message.reasoning_content`. AXIOM's `llama_local` adapter only consumes final
  `content`, so reasoning tokens are invisible to the gateway (documented, not
  hidden).
- Windows file ACLs are the operator's responsibility for `.tmp/` secrets.
