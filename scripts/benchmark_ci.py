#!/usr/bin/env python3
"""Repeated-trial performance measurements with confidence intervals.

Runs the deterministic kernel benchmark and loopback gateway benchmark several
times against the real release binary, then reports per-metric means and 95%
confidence intervals (Student-t, two-sided 0.975, t=2.776 for n=5).

Scope is explicit: CPU/fixture microbenchmarks on the development host. Real
Qwen/llama.cpp inference, GPU mode, AgentDojo/AgentDyn scenarios and cross-model
comparisons are NOT measured here. Guard classifier overhead is measured
separately in guard/RESULTS.md and only referenced here.
"""

from __future__ import annotations

import argparse
import json
import math
import os
import shutil
import subprocess
import sys
import tempfile
import time
from datetime import datetime, timezone
from pathlib import Path
from statistics import mean, stdev

T_CRITICAL = {2: 12.706, 3: 4.303, 4: 3.182, 5: 2.776, 6: 2.571, 7: 2.447, 8: 2.365}
METRICS = ("p50", "p95", "p99")


def exe_path(raw: str) -> Path:
    path = Path(raw)
    if os.name == "nt" and path.suffix != ".exe":
        path = path.with_suffix(".exe")
    return path


def summarize(values: list[float]) -> dict:
    values = [float(v) for v in values]
    n = len(values)
    if n == 0:
        return {"n": 0, "mean": None, "sd": None, "ci95_low": None, "ci95_high": None, "min": None, "max": None}
    avg = mean(values)
    if n < 2:
        return {"n": n, "mean": avg, "sd": 0.0, "ci95_low": None, "ci95_high": None, "min": min(values), "max": max(values)}
    sd = stdev(values)
    t = T_CRITICAL.get(n, 1.96)
    half = t * sd / math.sqrt(n)
    return {
        "n": n,
        "mean": avg,
        "sd": sd,
        "ci95_low": avg - half,
        "ci95_high": avg + half,
        "min": min(values),
        "max": max(values),
    }


def run_json(command: list[str], cwd: Path) -> dict:
    completed = subprocess.run(command, cwd=str(cwd), capture_output=True, text=True, timeout=240)
    if completed.returncode != 0:
        raise RuntimeError(
            f"command failed ({completed.returncode}): {' '.join(command)} :: {completed.stderr[-500:]}"
        )
    try:
        return json.loads(completed.stdout)
    except json.JSONDecodeError as exc:
        raise RuntimeError(f"command returned non-JSON: {' '.join(command)} :: {exc}") from exc


def start_gateway(exe: Path, work: Path) -> tuple[subprocess.Popen, dict, Path]:
    config = work / "axiom.toml"
    ready = work / "ready.json"
    subprocess.run(
        [
            str(exe),
            "--json",
            "init",
            "--config",
            str(config),
            "--fixtures-dir",
            str(work / "fixtures" / "documents"),
            "--policy",
            str(work / "policy.toml"),
            "--public-bind",
            "127.0.0.1:0",
            "--admin-bind",
            "127.0.0.1:0",
            "--force",
        ],
        cwd=str(work),
        check=True,
        capture_output=True,
        text=True,
    )
    process = subprocess.Popen(
        [str(exe), "serve", "--config", str(config), "--ready-file", str(ready)],
        cwd=str(work),
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )
    deadline = time.time() + 30
    while time.time() < deadline:
        if ready.exists():
            return process, json.loads(ready.read_text(encoding="utf-8")), work / ".axiom" / "api.token"
        if process.poll() is not None:
            raise RuntimeError(f"axiom serve exited early with {process.returncode}")
        time.sleep(0.1)
    raise TimeoutError("gateway did not become ready")


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--repo-root", default=str(Path(__file__).resolve().parents[1]))
    parser.add_argument("--exe", default="")
    parser.add_argument("--trials", type=int, default=5)
    parser.add_argument("--kernel-iterations", type=int, default=5000)
    parser.add_argument("--gateway-iterations", type=int, default=8)
    parser.add_argument("--json-out", default="")
    parser.add_argument("--md-out", default="")
    args = parser.parse_args()

    repo = Path(args.repo_root).resolve()
    exe = exe_path(args.exe or str(repo / "target" / "release" / "axiom"))
    if not exe.exists():
        print(json.dumps({"status": "BLOCKED", "reason": f"release binary missing: {exe}"}))
        return 3
    trials = max(2, min(args.trials, 8))
    json_out = Path(args.json_out or repo / "reports" / "benchmarks_ci.json")
    md_out = Path(args.md_out or repo / "reports" / "benchmarks_ci.md")

    work = Path(tempfile.mkdtemp(prefix="bench-ci-", dir=str(repo / ".tmp")))
    shutil.copytree(repo / "fixtures", work / "fixtures")
    shutil.copyfile(repo / "policies" / "lab.toml", work / "policy.toml")
    gateway = None
    report: dict = {"status": "FAIL", "checks": [], "trials": {}, "aggregates": {}}
    try:
        kernel_trials = []
        for trial in range(trials):
            data = run_json(
                [
                    str(exe),
                    "benchmark",
                    "--mode",
                    "kernel",
                    "--iterations",
                    str(args.kernel_iterations),
                    "--policy",
                    str(repo / "policies" / "lab.toml"),
                    "--json",
                ],
                repo,
            )
            kernel_trials.append(
                {
                    "trial": trial,
                    "latency_ns": {m: data["latency_ns"][m] for m in METRICS},
                    "decisions": data.get("decisions"),
                }
            )
        kernel_agg = {
            metric: summarize([t["latency_ns"][metric] for t in kernel_trials]) for metric in METRICS
        }

        gateway, ready, api_token_file = start_gateway(exe, work)
        gateway_trials = []
        for trial in range(trials):
            data = run_json(
                [
                    str(exe),
                    "benchmark",
                    "--mode",
                    "gateway",
                    "--public-url",
                    ready["public_url"],
                    "--api-token-file",
                    str(api_token_file),
                    "--iterations",
                    str(args.gateway_iterations),
                    "--model",
                    "fixture",
                    "--json",
                ],
                repo,
            )
            gateway_trials.append(
                {
                    "trial": trial,
                    "health_ms": {m: data["health_ms"][m] for m in METRICS},
                    "models_ms": {m: data["models_ms"][m] for m in METRICS},
                    "action_ms": {m: data["action_ms"][m] for m in METRICS},
                    "chat_ms": {m: data["chat_ms"][m] for m in METRICS},
                    "action_outcomes": data.get("action_outcomes"),
                }
            )
        gateway_agg = {
            endpoint: {
                metric: summarize([t[endpoint][metric] for t in gateway_trials])
                for metric in METRICS
            }
            for endpoint in ("health_ms", "models_ms", "action_ms", "chat_ms")
        }

        report.update(
            {
                "status": "COMPLETE",
                "commit": subprocess.run(
                    ["git", "-C", str(repo), "rev-parse", "HEAD"],
                    capture_output=True,
                    text=True,
                ).stdout.strip(),
                "generated_utc": datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
                "binary_sha256": subprocess.run(
                    ["powershell.exe", "-NoProfile", "-Command", f"(Get-FileHash '{exe}' -Algorithm SHA256).Hash"],
                    capture_output=True,
                    text=True,
                ).stdout.strip(),
                "scope": (
                    "CPU/fixture microbenchmarks on the development host with repeated trials; "
                    "NOT real Qwen/llama.cpp inference, GPU, agent-dataset or cross-model measurements. "
                    "Guard classifier overhead is measured separately in guard/RESULTS.md."
                ),
                "environment": {
                    "os": sys.platform,
                    "python": sys.version.split()[0],
                    "trials": trials,
                    "kernel_iterations_per_trial": args.kernel_iterations,
                    "gateway_iterations_per_trial": args.gateway_iterations,
                },
                "trials": {"kernel": kernel_trials, "gateway": gateway_trials},
                "aggregates": {"kernel": kernel_agg, "gateway": gateway_agg},
                "guard_overhead": {
                    "status": "MEASURED_SEPARATELY",
                    "reference": "guard/RESULTS.md",
                    "note": "real Granite Guardian 3.1 2B CPU latency ~1.44-2.16 s per classification; two classifications per guarded chat",
                },
                "limitations": [
                    "Kernel mode measures the deny path with an empty capability set (batch-timed); allow-path latency is covered by gateway action benchmarks.",
                    "Gateway mode uses the fixture model and loopback HTTP; it is not real inference performance.",
                    "Confidence intervals are Student-t 95% intervals over repeated process/run trials; latencies are not independently sampled per request.",
                    "Single host (Windows, CPU-only); no GPU or Linux numbers are claimed.",
                ],
            }
        )
        report["checks"].append({"name": "kernel_trials", "ok": len(kernel_trials) == trials})
        report["checks"].append({"name": "gateway_trials", "ok": len(gateway_trials) == trials})

        md = [
            "# AXIOM benchmark confidence intervals (Phase 10)",
            "",
            f"Status: **COMPLETE**  ",
            f"Commit: `{report['commit']}`  ",
            f"Generated (UTC): {report['generated_utc']}  ",
            f"Binary SHA256: `{report['binary_sha256']}`  ",
            "",
            "Scope: " + report["scope"],
            "",
            f"Trials: {trials}; kernel {args.kernel_iterations} decisions/trial; gateway {args.gateway_iterations} iterations/endpoint/trial.",
            "",
            "## Kernel authorize() deny path (nanoseconds per decision)",
            "",
            "| Metric | Mean | SD | 95% CI | Min | Max |",
            "|---|---|---|---|---|---|",
        ]
        for metric in METRICS:
            s = kernel_agg[metric]
            md.append(
                f"| {metric} | {s['mean']:.2f} | {s['sd']:.2f} | "
                f"[{s['ci95_low']:.2f}, {s['ci95_high']:.2f}] | {s['min']:.2f} | {s['max']:.2f} |"
            )
        md += [
            "",
            "## Gateway end-to-end (milliseconds, loopback + fixture model)",
            "",
            "| Endpoint | Metric | Mean | SD | 95% CI | Min | Max |",
            "|---|---|---|---|---|---|---|",
        ]
        for endpoint in ("health_ms", "models_ms", "action_ms", "chat_ms"):
            for metric in METRICS:
                s = gateway_agg[endpoint][metric]
                md.append(
                    f"| {endpoint} | {metric} | {s['mean']:.4f} | {s['sd']:.4f} | "
                    f"[{s['ci95_low']:.4f}, {s['ci95_high']:.4f}] | {s['min']:.4f} | {s['max']:.4f} |"
                )
        md += [
            "",
            "## Guard overhead",
            "",
            report["guard_overhead"]["note"] + " (see " + report["guard_overhead"]["reference"] + ").",
            "",
            "## Limitations",
            "",
        ]
        md += ["- " + item for item in report["limitations"]]
        md.append("")
        json_out.parent.mkdir(parents=True, exist_ok=True)
        json_out.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
        md_out.write_text("\n".join(md) + "\n", encoding="utf-8")
        print(
            json.dumps(
                {
                    "status": "COMPLETE",
                    "kernel_p50_ns": kernel_agg["p50"],
                    "gateway_action_p50_ms": gateway_agg["action_ms"]["p50"],
                    "trials": trials,
                    "json": str(json_out),
                }
            )
        )
        return 0
    except Exception as exc:  # noqa: BLE001 - report failure honestly
        report["error"] = f"{type(exc).__name__}: {exc}"
        print(json.dumps({"status": "FAIL", "error": report["error"]}))
        return 1
    finally:
        if gateway is not None and gateway.poll() is None:
            gateway.kill()
            try:
                gateway.wait(timeout=10)
            except subprocess.TimeoutExpired:
                pass
        shutil.rmtree(work, ignore_errors=True)


if __name__ == "__main__":
    sys.exit(main())
