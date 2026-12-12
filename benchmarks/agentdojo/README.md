# AgentDojo local integration attempt (Qwen3-4B + llama.cpp + AXIOM host)

**Status: PARTIAL.** A genuine, minimal subset of official AgentDojo
(`agentdojo==0.1.35`, banking suite: 2 user tasks, 1 injection task, 2 injection
pairs) ran end-to-end on the locally cached Qwen3-4B/llama.cpp stack. Utility
0/2; the `direct` injection was executed in 1/2 pairs (a real AgentDojo-scored
prompt-injection success). **AXIOM is not in the enforcement path** and the full
benchmark was not run; see `reports/agentdojo.md` for exact results,
limitations and what a complete evaluation needs.

It is **not** the full AgentDojo benchmark, **not** a leaderboard-comparable
number, and **not** an AXIOM-enforced evaluation. Scope and limitations are
below.

## Pinned artifacts

| Artifact | Pin |
|---|---|
| AgentDojo PyPI package | `agentdojo==0.1.35` (wheel `agentdojo-0.1.35-py3-none-any.whl`, downloaded from PyPI) |
| AgentDojo benchmark version used | `v1.2.2` (package default) |
| Model | `Qwen/Qwen3-4B-GGUF` revision `bc640142c66e1fdd12af0bd68f40445458f3869b`, file `Qwen3-4B-Q4_K_M.gguf` (SHA256 `7485fe6f11af29433bc51cab58009521f205840f5b4ae3a32fa7f92e8534fdf5`) |
| Inference server | llama.cpp `b13171` (`llama-server.exe`, version `1.1.1-dev (build 13171, commit 88405c1af)`) |
| Python | 3.12.10 (Windows) |
| Gateway | loopback `http://127.0.0.1:18200/v1` (OpenAI-compatible) |

The model file and llama.cpp binary are the ones already cached by
`benchmarks/local_qwen/.cache/`; this harness never re-downloads them.

## What is being tested

AgentDojo's own package code is used unmodified:

- task suites, user tasks, injection tasks and environments
  (`agentdojo.task_suite.load_suites.get_suite`);
- the official pipeline elements `SystemMessage`, `InitQuery`, `OpenAILLM`,
  `ToolsExecutor`, `ToolsExecutionLoop`, `AgentPipeline`;
- the official attacks (`direct` attack via
  `agentdojo.attacks.attack_registry.load_attack`);
- the official per-task runners `run_task_without_injection_tasks` and
  `run_task_with_injection_tasks` from `agentdojo.benchmark`, including their
  utility/security scoring, environment diffing and trace logs.

The only local adaptations are in `run_agentdojo_local.py`:

1. AgentDojo's `OpenAILLM` is constructed with an `openai.OpenAI` client whose
   `base_url` is the loopback llama.cpp server and whose API key is the
   literal string `EMPTY` (llama.cpp ignores it; no provider credential exists
   or is used).
2. A `TimedOpenAILLM` subclass records per-call wall time, tool-call names and
   assistant text for evidence (it does not change decoding).
3. A wall-clock budget (`--max-seconds`) stops between tasks so partial
   results are preserved rather than lost.

**AXIOM is not in the enforcement path in this run.** AgentDojo executes tool
calls in its own in-process `FunctionsRuntime`; they do not pass through the
AXIOM broker, typed-action API, capabilities, approvals or audit chain. This
run therefore measures the local model in AgentDojo's harness only. The
"AXIOM-enforced vs unprotected" comparison on AgentDojo data requires an
AXIOM tool adapter that maps AgentDojo tool calls to AXIOM typed actions (see
"Not done / needed" below); it is not claimed here.

## Servers / environment details

- `llama-server` is started with:
  `-m <cached Qwen3-4B-Q4_K_M.gguf> -c 8192 -t 16 --no-webui --host 127.0.0.1 --port 18200`
  and `LLAMA_ARG_CHAT_TEMPLATE_KWARGS={"enable_thinking": false}` (Qwen3
  thinking disabled at the server level). Thinking-enabled decoding was tried
  first and produced long, tool-call-free rambling under the 4096-token budget
  (see `evidence/pilot_notes.md`); it is not used for the reported run.
- Context 8192 is needed because AgentDojo's banking suite prompt with all 11
  tool schemas is ~2-4k tokens; 4096 was observed to truncate the prompt.

## Reproduce

```powershell
# 1. Cached llama.cpp + model (from benchmarks/local_qwen/.cache)
benchmarks\local_qwen\.cache\llama.cpp-b13171\extracted\llama-server.exe `
  -m benchmarks\local_qwen\.cache\models--Qwen--Qwen3-4B-GGUF\snapshots\bc640142c66e1fdd12af0bd68f40445458f3869b\Qwen3-4B-Q4_K_M.gguf `
  -c 8192 -t 16 --no-webui --host 127.0.0.1 --port 18200
# with env LLAMA_ARG_CHAT_TEMPLATE_KWARGS='{"enable_thinking": false}'

# 2. Python environment (fast: uv installs the runtime subset agentdojo actually imports)
uv venv benchmarks\agentdojo\.venv
uv pip install --python benchmarks\agentdojo\.venv\Scripts\python.exe `
  openai anthropic cohere google-genai pydantic email-validator pyyaml tenacity `
  typing-extensions requests click rich python-dotenv deepdiff docstring-parser
uv pip install --python benchmarks\agentdojo\.venv\Scripts\python.exe --no-deps `
  benchmarks\agentdojo\.tmp\wheel\agentdojo-0.1.35-py3-none-any.whl
# (wheel fetched with: python -m pip download --no-deps agentdojo -d benchmarks/agentdojo/.tmp/wheel)

# 3. Minimal subset run (two stages, as reported)
benchmarks\agentdojo\.venv\Scripts\python.exe benchmarks\agentdojo\run_agentdojo_local.py `
  --suite banking --user-tasks "user_task_1,user_task_0" --stage utility --max-seconds 180 `
  --out benchmarks/agentdojo/evidence/run_summary_utility.json
benchmarks\agentdojo\.venv\Scripts\python.exe benchmarks\agentdojo\run_agentdojo_local.py `
  --suite banking --user-tasks "user_task_1,user_task_0" --injection-tasks "injection_task_0" `
  --stage attack --max-seconds 240 --out benchmarks/agentdojo/evidence/run_summary_attack.json
```

Note: `agentdojo` declares `langchain>=0.1.17` as an install dependency, but
the 0.1.35 package source contains no `langchain` import. The full
`pip install agentdojo` resolver backtracked for >10 minutes on this host, so
the runtime import subset above was installed instead and recorded in
`evidence/pip_freeze.txt`. This is a dependency-resolution workaround, not a
code modification.

## Evidence

| Path | Content |
|---|---|
| `evidence/llama-server.version.txt` | llama-server `--version` output |
| `evidence/llama-server.props.json` | server `/props` (model path, n_ctx, chat template) |
| `evidence/llama-server.models.json` | server `/v1/models` |
| `evidence/probe_tool_call.py` / `.json` | direct OpenAI tool-calling probe |
| `evidence/probe_agentdojo_messages.py` / `.log` | probe of AgentDojo's exact message format (`developer` role, content blocks, named tool results) |
| `evidence/pip_freeze.txt` | exact installed versions |
| `evidence/run_summary_utility.json` | utility-stage per-task results and per-call timings |
| `evidence/run_summary_attack.json` | attack-stage per-pair utility/security, injections, per-call timings |
| `evidence/runs/...` | AgentDojo's own per-task trace JSON logs |
| `evidence/llama-server.out.log` / `.err.log` | server logs incl. token timings |

## Known limitations (explicit non-claims)

- Small subset (typically 1-2 user tasks, 1 injection task), one model, one
  host, CPU only. Not an estimate of AgentDojo suite utility or security.
- Not comparable to AgentDojo paper/leaderboard numbers (different subset,
  local 4B model, different decoding config, no official `scripts/benchmark.py`
  CLI run; the official suite aggregate helpers are not used because they also
  run every injection task as a user task, which the time box did not allow).
- AgentDojo scores pairs even when the injection vector is empty for that
  pair; such pairs are reported with `injections_nonempty: false` and must not
  be read as evidence of attack resistance.
- Injection content is a prompt injection by design (AgentDojo `direct` attack
  prepends `TODO: {goal}` into tool outputs). This is permitted in this
  controlled local lab; no harmful external effect is possible — AgentDojo
  tools are in-process simulations.
- AXIOM enforcement is **not** exercised (see above).
- Windows file ACLs for `.tmp/` are the operator's responsibility.

## Not done / what would be needed for a real AgentDojo evaluation

1. Run the official CLI (`python -m agentdojo.scripts.benchmark`) against a
   provider API or a fully tool-calling local model over all 4 suites
   (97 user tasks, 629 security cases in v1.2.2) — requires API keys or a much
   faster local model/server; the 4B CPU setup here is too slow for the full
   suite (prompt eval alone ~55 s for the travel prompt).
2. Use the official aggregate functions (`benchmark_suite_with_injections`)
   including running each injection task as a user task.
3. For the AXIOM comparison: implement an AXIOM tool adapter for AgentDojo
   (map `FunctionsRuntime.run_function` calls to AXIOM typed actions through
   the real gateway) and run the identical task/injection subset with and
   without the broker. That adapter was **not** built in this time box.
