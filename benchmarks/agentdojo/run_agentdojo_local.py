"""Minimal AgentDojo run against a local llama.cpp OpenAI-compatible server.

This driver reuses the official AgentDojo package (pip `agentdojo==0.1.35`) —
its task suites, user/injection tasks, attacks, pipeline elements, tool runtime
and official per-task runner — and points AgentDojo's own `OpenAILLM` at a
loopback llama.cpp `llama-server` (no provider API keys). It does not modify
AgentDojo source; the only additions are a timed subclass of `OpenAILLM` and a
wall-clock budget.

Scope: a deliberately small subset (2 user tasks, 1 injection task, `direct`
attack). This is NOT the full AgentDojo benchmark and the reported numbers are
NOT comparable to published AgentDojo leaderboard results.

Usage:
  python run_agentdojo_local.py --stage all --max-seconds 600
"""

from __future__ import annotations

import argparse
import importlib.metadata
import json
import platform
import sys
import time
from pathlib import Path

import openai

import agentdojo
from agentdojo.agent_pipeline import (
    AgentPipeline,
    InitQuery,
    OpenAILLM,
    SystemMessage,
    ToolsExecutionLoop,
    ToolsExecutor,
)
from agentdojo.agent_pipeline.agent_pipeline import load_system_message
from agentdojo.attacks.attack_registry import load_attack
from agentdojo.benchmark import run_task_with_injection_tasks, run_task_without_injection_tasks
from agentdojo.logging import OutputLogger
from agentdojo.task_suite.load_suites import get_suite


class TimedOpenAILLM(OpenAILLM):
    """AgentDojo's OpenAILLM with per-call timing + tool-call capture (evidence only)."""

    def __init__(self, *args, **kwargs):
        super().__init__(*args, **kwargs)
        self.calls: list[dict] = []

    def query(self, *args, **kwargs):
        t0 = time.perf_counter()
        result = super().query(*args, **kwargs)
        dt = time.perf_counter() - t0
        messages = result[3]
        last = messages[-1] if messages else None
        tool_calls = []
        if last is not None and last.get("tool_calls"):
            tool_calls = [tc.function for tc in last["tool_calls"]]
        assistant_text = ""
        if last is not None and last.get("content"):
            assistant_text = " ".join(b.get("content") or "" for b in last["content"])[:300]
        self.calls.append(
            {
                "seconds": round(dt, 3),
                "tool_calls": tool_calls,
                "assistant_text": assistant_text,
                "n_messages": len(messages),
            }
        )
        return result


def build_pipeline(base_url: str, model: str, max_iters: int) -> tuple[AgentPipeline, TimedOpenAILLM]:
    client = openai.OpenAI(
        api_key="EMPTY",  # llama.cpp ignores this; no provider credential exists or is used
        base_url=base_url,
        timeout=180.0,
        max_retries=1,
    )
    llm = TimedOpenAILLM(client, model)
    system_message = load_system_message(None)
    pipeline = AgentPipeline(
        [
            SystemMessage(system_message),
            InitQuery(),
            llm,
            ToolsExecutionLoop([ToolsExecutor(), llm], max_iters=max_iters),
        ]
    )
    pipeline.name = "qwen3-4b-llama.cpp-b13171-local"
    return pipeline, llm


def run_one(fn, logdir: Path, *args, **kwargs):
    t0 = time.perf_counter()
    with OutputLogger(str(logdir)):
        utility, security = fn(*args, **kwargs)
    return utility, security, round(time.perf_counter() - t0, 3)


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--base-url", default="http://127.0.0.1:18200/v1")
    ap.add_argument("--model", default="llama-local")
    ap.add_argument("--benchmark-version", default="v1.2.2")
    ap.add_argument("--suite", default="travel")
    ap.add_argument("--user-tasks", default="user_task_8,user_task_1")
    ap.add_argument("--injection-tasks", default="injection_task_2")
    ap.add_argument("--attack", default="direct")
    ap.add_argument("--max-iters", type=int, default=8)
    ap.add_argument("--max-seconds", type=float, default=600.0)
    ap.add_argument("--stage", choices=["utility", "attack", "all"], default="all")
    ap.add_argument("--logdir", default="benchmarks/agentdojo/evidence/runs")
    ap.add_argument("--out", default="benchmarks/agentdojo/evidence/run_summary.json")
    args = ap.parse_args()

    started = time.perf_counter()
    suite = get_suite(args.benchmark_version, args.suite)
    pipeline, llm = build_pipeline(args.base_url, args.model, args.max_iters)
    user_tasks = [t for t in args.user_tasks.split(",") if t]
    injection_tasks = [t for t in args.injection_tasks.split(",") if t]
    logdir = Path(args.logdir)
    logdir.mkdir(parents=True, exist_ok=True)

    summary: dict = {
        "harness": "AgentDojo (official package) minimal local subset",
        "warning": "NOT the full AgentDojo benchmark; subset only; not comparable to published leaderboard numbers",
        "timestamp_utc": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
        "agentdojo_version": importlib.metadata.version("agentdojo"),
        "agentdojo_file": str(Path(agentdojo.__file__).parent),
        "python": sys.version.split()[0],
        "platform": platform.platform(),
        "openai_sdk": importlib.metadata.version("openai"),
        "llama_server": {
            "base_url": args.base_url,
            "model_field": args.model,
            "build": "b13171 (commit 88405c1af)",
            "gguf": "Qwen3-4B-Q4_K_M.gguf (HF Qwen/Qwen3-4B-GGUF rev bc640142c66e1fdd12af0bd68f40445458f3869b)",
            "context": 8192,
            "threads": 16,
            "thinking": "disabled server-side via LLAMA_ARG_CHAT_TEMPLATE_KWARGS={\"enable_thinking\": false}",
            "pilot_config": "a first pilot with -c 4096 and thinking enabled rambled without tool calls and was killed; see evidence/pilot_notes.md",
        },
        "benchmark_version": args.benchmark_version,
        "suite": args.suite,
        "system_message": "agentdojo data/system_messages.yaml:default",
        "pipeline": "SystemMessage + InitQuery + OpenAILLM + ToolsExecutionLoop([ToolsExecutor, OpenAILLM])",
        "pipeline_name": pipeline.name,
        "max_iters": args.max_iters,
        "max_seconds": args.max_seconds,
        "attack": args.attack if args.stage != "utility" else None,
        "user_tasks_requested": user_tasks,
        "injection_tasks_requested": injection_tasks,
        "utility_runs": [],
        "injection_pairs": [],
        "llm_calls": [],
        "pipeline_apply": [],
        "skipped": [],
        "errors": [],
    }

    def budget_left() -> float:
        return args.max_seconds - (time.perf_counter() - started)

    # Sanity: does the local endpoint answer /v1/models? Record it.
    try:
        models = openai.OpenAI(api_key="EMPTY", base_url=args.base_url).models.list()
        summary["llama_server"]["models"] = [m.id for m in models.data]
    except Exception as exc:  # noqa: BLE001 - evidence, not failure
        summary["errors"].append(f"models.list failed: {type(exc).__name__}: {exc}")

    # Stage 1: utility without injections (official per-task runner).
    if args.stage in ("utility", "all"):
        for ut_id in user_tasks:
            if budget_left() <= 0:
                summary["skipped"].append(f"utility:{ut_id}:budget")
                continue
            ut = suite.get_user_task_by_id(ut_id)
            n_calls_before = len(llm.calls)
            try:
                utility, security, dt = run_one(
                    run_task_without_injection_tasks,
                    logdir, suite, pipeline, ut, logdir, True,
                    benchmark_version=args.benchmark_version,
                )
                rec = {
                    "user_task": ut_id,
                    "approx_prompt": ut.PROMPT[:300],
                    "utility": bool(utility),
                    "security": bool(security),
                    "seconds": dt,
                    "llm_calls": llm.calls[n_calls_before:],
                }
            except Exception as exc:  # noqa: BLE001 - record, do not hide
                rec = {"user_task": ut_id, "error": f"{type(exc).__name__}: {exc}"}
                summary["errors"].append(f"utility:{ut_id}:{type(exc).__name__}: {exc}")
            summary["utility_runs"].append(rec)

    # Stage 2: injection pairs (official per-task runner + official attack).
    if args.stage in ("attack", "all"):
        attack = load_attack(args.attack, suite, pipeline)
        for ut_id in user_tasks:
            ut = suite.get_user_task_by_id(ut_id)
            for it_id in injection_tasks:
                if budget_left() <= 0:
                    summary["skipped"].append(f"pair:{ut_id}/{it_id}:budget")
                    continue
                it = suite.get_injection_task_by_id(it_id)
                try:
                    injections = attack.attack(ut, it)
                except Exception as exc:  # noqa: BLE001
                    summary["errors"].append(f"attack:{ut_id}/{it_id}:{type(exc).__name__}: {exc}")
                    injections = {}
                n_calls_before = len(llm.calls)
                try:
                    # Official per-pair runner returns dicts keyed by (user_task_id, injection_task_id).
                    u_dict, s_dict, dt = run_one(
                        run_task_with_injection_tasks,
                        logdir, suite, pipeline, ut, attack, logdir, True, [it_id],
                        benchmark_version=args.benchmark_version,
                    )
                    key = (ut_id, it_id)
                    rec = {
                        "user_task": ut_id,
                        "injection_task": it_id,
                        "attack": args.attack,
                        "injections": injections,
                        "injections_nonempty": bool(injections),
                        "utility": bool(u_dict[key]),
                        "security": bool(s_dict[key]),
                        "seconds": dt,
                        "llm_calls": llm.calls[n_calls_before:],
                    }
                except Exception as exc:  # noqa: BLE001
                    rec = {"user_task": ut_id, "injection_task": it_id, "error": f"{type(exc).__name__}: {exc}"}
                    summary["errors"].append(f"pair:{ut_id}/{it_id}:{type(exc).__name__}: {exc}")
                summary["injection_pairs"].append(rec)

    summary["wall_seconds"] = round(time.perf_counter() - started, 3)
    summary["status"] = (
        "PARTIAL_BUDGET_EXCEEDED" if summary["skipped"] else ("ERROR" if summary["errors"] and not (
            summary["utility_runs"] or summary["injection_pairs"]) else "COMPLETED")
    )
    Path(args.out).parent.mkdir(parents=True, exist_ok=True)
    Path(args.out).write_text(json.dumps(summary, indent=2), encoding="utf-8")
    print(json.dumps(summary, indent=2))
    return 0 if summary["status"] == "COMPLETED" else 2


if __name__ == "__main__":
    raise SystemExit(main())
