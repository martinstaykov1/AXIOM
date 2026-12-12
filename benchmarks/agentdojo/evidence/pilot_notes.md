# Pilot notes (not part of the reported run)

These are honest notes on the two aborted/pilot configurations tried before the
reported run in `evidence/run_summary.json`. Commands and symptoms are recorded
so the failure is not hidden.

## Pilot 1 — 4096 context, thinking enabled, travel suite

- Server: `llama-server -m Qwen3-4B-Q4_K_M.gguf -c 4096 -t 8 --no-webui --host 127.0.0.1 --port 18200`
- Runner: `run_agentdojo_local.py --suite travel --user-tasks user_task_8,user_task_1 --injection-tasks injection_task_2 --max-seconds 420`
- Symptom: AgentDojo's travel prompt (28 tool schemas) is larger than 4096
  tokens; llama-server logged `prompt processing, n_tokens = 4096, progress =
  0.95` (truncated prompt). The first LLM call then generated 470+ completion
  tokens of prose without a single tool call (server log `n_gen` up to 473,
  ~10 tok/s) and the wall-clock budget was burning; the run was killed.
- Evidence: `llama-server.err.log` lines from that pilot were overwritten by
  the later restart. Console log was empty because output was redirected and
  the run was killed before writing the summary. The measured token counts and
  timings quoted above were read from the live server log during the pilot.

## Pilot 2 — 8192 context, `--reasoning-budget 0`, travel suite

- Server restart with `--reasoning-budget 0` (thinking suppressed via budget).
- Symptom: the first LLM call again produced a long tool-call-free answer
  (server log showed `n_gen` 473+ tokens at ~10 tok/s). Killed for the same
  reason.
- Note: the direct single-tool probe with
  `chat_template_kwargs={"enable_thinking": false}` was fast (~2.5-4.8 s,
  35 completion tokens, correct `tool_calls`). The difference between the two
  is the 28-tool travel prompt and the request-level absence of the kwarg.

## Reported configuration

- `-c 8192 -t 16`, `LLAMA_ARG_CHAT_TEMPLATE_KWARGS={"enable_thinking": false}`
  (env var avoids Windows argument-quoting corruption of the JSON value; a
  direct CLI attempt with `--chat-template-kwargs '{"enable_thinking": false}'`
  was rejected by llama-server with `json.exception.parse_error.101`).
- banking suite (11 tools) to keep the prompt eval cost manageable on CPU.
