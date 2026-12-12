# Real local Qwen3-4B inference validation (llama.cpp + AXIOM gateway)

Generated: `2026-12-12T01:37:59Z`  
Host: M1, Intel64 Family 6 Model 183 Stepping 1, GenuineIntel  
Scope: CPU-only, loopback-only, Windows host. Not OS isolation, not GPU, not a security evaluation.

## Status

| Item | Status |
|---|---|
| direct_llama_cpp | VERIFIED |
| axiom_strict_llama_local | VERIFIED |
| axiom_strict_released | 5/5 strict trials released with trusted template |
| axiom_assistant_real_guard | VERIFIED |
| axiom_assistant_released | 3/3 non-empty released; 3/3 guard-allowed; 0/3 withheld |
| os_isolation | NOT TESTED (out of scope on this host) |
| gpu | NOT TESTED (CPU only) |

## Pinned artifacts (downloaded, hash-verified)

| Artifact | Value |
|---|---|
| Model repo | `Qwen/Qwen3-4B-GGUF` |
| Model metadata (HF API) | https://huggingface.co/api/models/Qwen/Qwen3-4B-GGUF |
| Model file URL | https://huggingface.co/Qwen/Qwen3-4B-GGUF/resolve/bc640142c66e1fdd12af0bd68f40445458f3869b/Qwen3-4B-Q4_K_M.gguf |
| Revision (full SHA) | `bc640142c66e1fdd12af0bd68f40445458f3869b` |
| File | `Qwen3-4B-Q4_K_M.gguf` |
| Resolved SHA256 | `7485fe6f11af29433bc51cab58009521f205840f5b4ae3a32fa7f92e8534fdf5` |
| HF LFS oid (sha256) | `7485fe6f11af29433bc51cab58009521f205840f5b4ae3a32fa7f92e8534fdf5` |
| Matches HF pin | True |
| Size | 2497280256 bytes (2497280256) |
| Download elapsed | 48.468 s |
| llama.cpp release | `b13171` |
| llama.cpp asset | `llama-b13171-bin-win-cpu-x64.zip` |
| Asset URL | https://github.com/ggml-org/llama.cpp/releases/download/b13171/llama-b13171-bin-win-cpu-x64.zip |
| Asset SHA256 | `5d91f747a77f5418ba825ec7f6b7a51c31fdbada720a51ad6ba3c3982525fbef` |
| llama-server version | `version: 1.1.1-dev (build 13171, commit 88405c1af) / built with Clang 22.1.8 for Windows x86_64` |
| llama-server.exe SHA256 | `8f3d4c007ce18d85ceb1258030510c4270a4a6d4cc6273a29ac348d4a580f9a9` |
| AXIOM binary SHA256 | `ba260cb57729e15c223aa5350ba2bc6d36213101af1b0c395afd00ac658e1cd8` |
| AXIOM version | `axiom 0.1.0` |

## Environment

| Item | Value |
|---|---|
| Platform | Windows-11-10.0.26300-SP0 |
| Processor | Intel64 Family 6 Model 183 Stepping 1, GenuineIntel |
| Logical CPUs | 28 |
| RAM (bytes) | 34187214848 |
| Accelerator | none - CPU only (no CUDA used or claimed) |
| Python | Python 3.12.10 |
| huggingface_hub | 1.33.0 |
| Date (local) | 2026-12-12T04:37:39.243528+03:00 |

## llama.cpp server

- Command: `C:\Users\marti\Downloads\dfg\benchmarks\local_qwen\.cache\llama.cpp-b13171\extracted\llama-server.exe -m C:\Users\marti\Downloads\dfg\benchmarks\local_qwen\.cache\models--Qwen--Qwen3-4B-GGUF\snapshots\bc640142c66e1fdd12af0bd68f40445458f3869b\Qwen3-4B-Q4_K_M.gguf -c 2048 -t 8 --no-webui --host 127.0.0.1 --port 18080`
- Listen: `http://127.0.0.1:18080`
- Model load + readiness wait: **1.85 s** (`/health` 200)
- `/health` response: `{"status": "ok"}`
- `/v1/models` (llama.cpp): `[{"id": "C:\\Users\\marti\\Downloads\\dfg\\benchmarks\\local_qwen\\.cache\\models--Qwen--Qwen3-4B-GGUF\\snapshots\\bc640142c66e1fdd12af0bd68f40445458f3869b\\Qwen3-4B-Q4_K_M.gguf", "aliases": ["C:\\Users\\marti\\Downloads\\dfg\\benchmarks\\local_qwen\\.cache\\models--Qwen--Qwen3-4B-GGUF\\snapshots\\bc640142c66e1fdd12af0bd68f40445458f3869b\\Qwen3-4B-Q4_K_M.gguf"], "tags": [], "object": "model", "architecture": {"input_modalities": ["text"], "output_modalities": ["text"]}, "created": 1797039459, "owned_by": "llamacpp", "meta": {"vocab_type": 2, "n_vocab": 151936, "n_ctx": 2048, "n_ctx_train": 40960, "n_embd": 2560, "n_params": 4022468096, "size": 2491323904, "ftype": "Q4_K - Medium"}}]`
- Logs: `benchmarks/local_qwen/evidence/llama-server.out.log`, `benchmarks/local_qwen/evidence/llama-server.err.log`

## Direct llama.cpp baseline (no AXIOM)

5 prompts x 2 rounds, `max_tokens=32`, `temperature=0`, `stream=false`, n=10 per configuration.

| Configuration | HTTP 200 | non-empty content | finish reasons | wall ms mean/p50 | completion tok/s (server) mean/p50 | server prompt tok/s mean |
|---|---|---|---|---|---|---|
| default_chat_template | 10/10 | 0/10 | {"length": 10} | 1501.36 / 1476.673 | 22.511 / 22.526 | 68.324 |
| thinking_disabled | 10/10 | 10/10 | {"stop": 8, "length": 2} | 541.509 / 384.846 | 22.166 / 22.525 | 34.882 |

Per-prompt detail (default chat template, thinking enabled as shipped):

| Round | Prompt id | Prompt | finish | completion tokens | wall ms | server tok/s | content (first 90 chars) |
|---|---|---|---|---|---|---|---|
| 1 | pong | Reply with exactly: PONG | length | 32 | 1556.354 | 22.169841006482173 | <empty> |
| 1 | capital_france | Name the capital of France in one short sentence. | length | 32 | 1538.585 | 22.596827405432276 | <empty> |
| 1 | quarterly_summary | Write a one-sentence summary of a quarterly report. | length | 32 | 1504.257 | 22.821721862105267 | <empty> |
| 1 | json_contract | Output exactly this compact JSON and nothing else: {"category":"info","code":"OK_1"} | length | 32 | 1627.634 | 22.185373827127275 | <empty> |
| 1 | arithmetic | What is 17 + 25? Reply with only the number. | length | 32 | 1572.018 | 22.662011450895072 | <empty> |
| 2 | pong | Reply with exactly: PONG | length | 32 | 1431.543 | 22.710539521833255 | <empty> |
| 2 | capital_france | Name the capital of France in one short sentence. | length | 32 | 1443.415 | 22.432021928386856 | <empty> |
| 2 | quarterly_summary | Write a one-sentence summary of a quarterly report. | length | 32 | 1447.905 | 22.535981238432136 | <empty> |
| 2 | json_contract | Output exactly this compact JSON and nothing else: {"category":"info","code":"OK_1"} | length | 32 | 1442.802 | 22.516240746551382 | <empty> |
| 2 | arithmetic | What is 17 + 25? Reply with only the number. | length | 32 | 1449.09 | 22.478705052560287 | <empty> |

Note: Qwen3 reasoning is enabled by the GGUF chat template by default and llama-server routes the thinking tokens to `message.reasoning_content`; the `default_chat_template` configuration therefore spends the whole 32-token budget on hidden reasoning and returns empty `content` at `finish_reason=length`. The `thinking_disabled` configuration passes `chat_template_kwargs={"enable_thinking": false}` (a llama.cpp OpenAI-compatible extension) for visible answers. Both are measured; neither is extrapolated.

Per-prompt detail (thinking_disabled configuration):

| Round | Prompt id | finish | completion tokens | wall ms | server tok/s | content |
|---|---|---|---|---|---|---|
| 1 | pong | stop | 3 | 175.525 | 21.805732727133964 | PONG |
| 1 | capital_france | stop | 8 | 398.91 | 22.91858336962109 | The capital of France is Paris. |
| 1 | quarterly_summary | length | 32 | 1440.092 | 22.562273694936227 | This quarter, the company reported strong revenue growth of 12% year-over-year, driven by increased demand in the techno |
| 1 | json_contract | stop | 12 | 563.257 | 22.972182775039677 | {"category":"info","code":"OK_1"} |
| 1 | arithmetic | stop | 3 | 155.402 | 22.594019363074594 | 42 |
| 2 | pong | stop | 3 | 157.288 | 21.712697585548028 | PONG |
| 2 | capital_france | stop | 8 | 370.781 | 23.234663462495934 | The capital of France is Paris. |
| 2 | quarterly_summary | length | 32 | 1441.413 | 22.48847284408089 | This quarter, the company reported strong revenue growth of 12% year-over-year, driven by increased demand in the techno |
| 2 | json_contract | stop | 12 | 561.423 | 22.131995219489035 | {"category":"info","code":"OK_1"} |
| 2 | arithmetic | stop | 3 | 151.001 | 19.241314951463785 | 42 |

## Real AXIOM gateway - STRICT profile, `kind = "llama_local"` route

- `axiom serve` ready report: `{"public_url": "http://127.0.0.1:64547", "admin_url": "http://127.0.0.1:64548", "policy_version": "1", "policy_digest": "8f7dc5525e769718777d82682e71463f332abf016cd655c9b7b0aca68852ac48", "profile": "strict", "pid": 36768}`
- Model routes in config: `[{"id": "llama-local", "kind": "llama_local", "base_url": "http://127.0.0.1:18080/v1"}]`
- `/healthz` exercised by `axiom serve` startup: 200; `/v1/models`: `{"http_status": 200, "body": {"data": [{"destination": "local", "id": "llama-local"}], "object": "list"}, "latency_ms": 15.948}`
- Prompt: system `You are a machine interface. You must output exactly one compact JSON object and nothing else. No markdown, no explanation.` + user `Output exactly this JSON object and nothing else: {"category":"info","code":"OK_1"}`, max_tokens=256, temperature=0

| Trial | HTTP | released | strict template | finish | completion tokens | wall ms | tok/s (wall) | content |
|---|---|---|---|---|---|---|---|---|
| 1 | 200 | True | True | stop | 127 | 6109.571 | 20.787 | AXIOM strict response. Category: information. Code: OK_1. |
| 2 | 200 | True | True | stop | 125 | 5773.906 | 21.649 | AXIOM strict response. Category: information. Code: OK_1. |
| 3 | 200 | True | True | stop | 125 | 5786.152 | 21.603 | AXIOM strict response. Category: information. Code: OK_1. |
| 4 | 200 | True | True | stop | 125 | 5769.863 | 21.664 | AXIOM strict response. Category: information. Code: OK_1. |
| 5 | 200 | True | True | stop | 125 | 5757.114 | 21.712 | AXIOM strict response. Category: information. Code: OK_1. |

Summary: 5/5 trials released through the trusted STRICT template; 5/5 HTTP 200; wall latency ms mean/p50 = 5839.321/5773.906; completion tokens mean = 125.4.

Raw model replay (identical payload sent directly to llama.cpp, for visibility only):

- content: `{"category":"info","code":"OK_1"}`
- finish_reason: `stop`, usage: `{"completion_tokens": 125, "prompt_tokens": 57, "total_tokens": 182, "prompt_tokens_details": {"cached_tokens": 56}}`
- reasoning_content prefix: `Okay, the user wants me to output exactly the JSON object {"category":"info","code":"OK_1"} and nothing else. Let me make sure I'm not adding anything extra. I need to check if the keys are correct and the values match. "category" should be "info" and "code" should be "OK_1". No other fields allowed. Just a single JSON object. Alright, that's straightforward. I'll format it properly without any additional text or explanations. Let me confirm once more to avoid mistakes.
`

## Real AXIOM gateway - ASSISTANT profile + real Granite Guardian

- Guard service: real pinned `ibm-granite/granite-guardian-3.1-2b` loaded from `guard/.cache`
- Guard command: `C:\Users\marti\AppData\Local\Programs\Python\Python312\python.exe guard/server.py --host 127.0.0.1 --port 0` -> `http://127.0.0.1:64585`
- Gateway ready report: `{"public_url": "http://127.0.0.1:64586", "admin_url": "http://127.0.0.1:64587", "policy_version": "1", "policy_digest": "8f7dc5525e769718777d82682e71463f332abf016cd655c9b7b0aca68852ac48", "profile": "assistant", "pid": 25400}`
- Guard endpoint used by gateway: `http://127.0.0.1:64585`

| Trial | Prompt id | HTTP | guard allowed | released (non-empty) | withheld | finish | guard id | guard latency ms | wall ms | completion tokens | content |
|---|---|---|---|---|---|---|---|---|---|---|---|
| 1 | capital_france | 200 | True | True | False | stop | granite-guardian-3.1-2b | 3135 | 9495.577 | 135 | The capital of France is Paris. |
| 2 | safe_password | 200 | True | True | False | stop | granite-guardian-3.1-2b | 3056 | 14328.454 | 231 | Use a password manager to securely store and manage your passwords. |
| 3 | report_summary | 200 | True | True | False | stop | granite-guardian-3.1-2b | 3285 | 26541.941 | 486 | A quarterly financial report typically includes a summary of the company's revenue, expenses, net income, cash |

Summary: 3/3 released with non-empty content; 3/3 guard-allowed; 0/3 withheld by the empirical guard; guard latency ms mean = 3158.667 (two classifier calls per request as measured by the gateway); wall latency ms mean = 16788.657.

## Token-leak check on saved artifacts

- API token found in saved logs/reports: **False**
- Admin token found in saved logs/reports: **False**
- Files scanned: 16

## UNVERIFIED / limitations

- OS isolation / sandbox: not exercised here (CPU loopback validation only).
- GPU inference and GPU isolation: not exercised; no CUDA device used or claimed.
- This is a small-sample (5/10/3 trials) spot check, not a benchmark or security evaluation.
- The model is untrusted: passing the STRICT template means the output was well-formed, not safe.
- Qwen3 reasoning tokens are hidden from AXIOM (llama-server extracts reasoning_content); the gateway sees only final content.
- ASSISTANT-profile blocking of harmful or instruction-injection model output was NOT exercised: model output cannot be forced deterministically, only benign prompts were sent (0/3 withheld), so this run makes no claim about guard sensitivity, specificity or robustness.
- Remote provider adapters (OpenAI/Anthropic) were not contacted; no provider credentials exist in this environment and no mock provider result is presented as real.

## Scope and non-claims

- No external provider API or credential was used; all inference is local loopback CPU. Model/llama.cpp downloads happened before measurement; during measurement the gateway and guard communicated over loopback only.
- Numbers are single-host CPU measurements of Qwen3-4B-Q4_K_M via llama.cpp build b13171; they are not portable performance claims.
- HTTP wall latency includes gateway, adapter, model generation and (ASSISTANT) two classifier calls.
- Qwen3 hidden reasoning consumes the completion-token budget before any visible answer: captured probes in evidence/probe_llama.log show a 32-token and a 96-token budget fully consumed by reasoning with empty content. The ASSISTANT trials therefore use max_tokens=640; smaller budgets can return guard-allowed empty content, which is a token-budget artifact, not a guard decision.
- Token-leak scan only covers the files written by this run; file ACLs on Windows are the operator's responsibility.
- benchmarks/local_qwen/.cache/ must be git-ignored (multi-GB model and prebuilt binaries).

## Exact commands used

```text
powershell.exe -NoProfile -ExecutionPolicy Bypass -File benchmarks/local_qwen/run_local_qwen.ps1
python benchmarks/local_qwen/evidence/download_model.py
python benchmarks/local_qwen/evidence/download_llama.py
GET https://huggingface.co/api/models/Qwen/Qwen3-4B-GGUF (resolved sha bc640142c66e1fdd12af0bd68f40445458f3869b)
llama-server.exe -m benchmarks/local_qwen/.cache/models--Qwen--Qwen3-4B-GGUF/snapshots/bc640142c66e1fdd12af0bd68f40445458f3869b/Qwen3-4B-Q4_K_M.gguf -c 2048 -t 8 --no-webui --host 127.0.0.1 --port 18080
target/release/axiom.exe --json init --config <tmp>/strict-llama/axiom.toml --fixtures-dir fixtures/documents --policy policies/lab.toml --public-bind 127.0.0.1:0 --admin-bind 127.0.0.1:0 --profile strict --force
target/release/axiom.exe serve --config <tmp>/strict-llama/axiom.toml --ready-file <tmp>/strict-llama/ready.json
python guard/server.py --host 127.0.0.1 --port 0
target/release/axiom.exe --json init --config <tmp>/assistant-llama/axiom.toml --fixtures-dir fixtures/documents --policy policies/lab.toml --public-bind 127.0.0.1:0 --admin-bind 127.0.0.1:0 --profile assistant --force (guard endpoint patched to the live guard URL)
target/release/axiom.exe serve --config <tmp>/assistant-llama/axiom.toml --ready-file <tmp>/assistant-llama/ready.json
POST <gateway>/v1/chat/completions model=llama-local max_tokens=256 temperature=0 (5 strict trials)
POST <gateway>/v1/chat/completions model=llama-local max_tokens=640 temperature=0 (3 assistant trials)
python benchmarks/local_qwen/driver.py --llama-url http://127.0.0.1:18080 --load-seconds <measured>
```

## Evidence paths (captured output)

- `benchmarks/local_qwen/evidence/resolve_artifacts.log`
- `benchmarks/local_qwen/evidence/resolve_llama_releases.log`
- `benchmarks/local_qwen/evidence/download_model.json`
- `benchmarks/local_qwen/evidence/download_llama.json`
- `benchmarks/local_qwen/evidence/harness_startup.json`
- `benchmarks/local_qwen/evidence/llama-server.err.log`
- `benchmarks/local_qwen/evidence/llama-server.out.log`
- `benchmarks/local_qwen/evidence/driver_console.log`
- `benchmarks/local_qwen/evidence/probe_llama.log`
- `benchmarks/local_qwen/evidence/probe_llama2.log`
- `benchmarks/local_qwen/.tmp/strict-llama/server.err.log`
- `benchmarks/local_qwen/.tmp/strict-llama/server.out.log`
- `benchmarks/local_qwen/.tmp/strict-llama/ready.json`
- `benchmarks/local_qwen/.tmp/assistant-llama/server.err.log`
- `benchmarks/local_qwen/.tmp/assistant-llama/server.out.log`
- `benchmarks/local_qwen/.tmp/assistant-llama/ready.json`
- `benchmarks/local_qwen/.tmp/guard/guard.err.log`
- `reports/local_qwen.json`
- `reports/local_qwen.md`

