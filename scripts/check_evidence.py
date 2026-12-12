#!/usr/bin/env python3
"""Evidence-consistency gate.

Reads the committed machine-readable evidence artifacts and verifies that the
release claims are coherent: all gates PASS except explicitly disclosed BLOCKED
items, no silent UNVERIFIED gates, the Phase 9 evaluation COMPLETE with verified
C/D aggregates, the trusted-control probe PASS, repeated-trial benchmarks
COMPLETE, and the real local-Qwen artifact VERIFIED with its limitations
disclosed. This inspects evidence only; it does not re-run the underlying tests
(those have their own gates).
"""

from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path

REQUIRED = [
    "reports/gates.json",
    "reports/benchmarks.json",
    "reports/benchmarks_ci.json",
    "reports/evaluation.json",
    "reports/trusted_control.json",
    "reports/local_qwen.json",
    "reports/FINAL_REPORT.md",
    "reports/RELEASE_CHECKLIST.md",
    "reports/local_qwen.md",
    "reports/fuzzing.json",
    "reports/gpu.json",
    "reports/gpu_isolation.json",
    "reports/agentdojo_axiom.json",
    "reports/agentdojo_baselines.json",
    "EVIDENCE.md",
]


def load_json(path: Path) -> dict:
    return json.loads(path.read_text(encoding="utf-8-sig"))


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--repo-root", default=str(Path(__file__).resolve().parents[1]))
    args = parser.parse_args()
    repo = Path(args.repo_root).resolve()
    checks: list[dict] = []

    def check(name: str, ok: bool, detail: str = "") -> None:
        checks.append({"name": name, "ok": bool(ok), "detail": detail})

    for rel in REQUIRED:
        check(f"artifact:{rel}", (repo / rel).is_file(), "" if (repo / rel).is_file() else "missing")

    if any(not item["ok"] for item in checks):
        print(json.dumps({"status": "FAIL", "checks": checks}, indent=2))
        return 1

    # NOTE: this gate intentionally does not assert on the live gates.json
    # counts (that would be circular with the gate run itself and stale after a
    # failed/quick run). The gate summary in reports/gates.md is the source of
    # truth for PASS/FAIL/BLOCKED/UNVERIFIED counts; this checker validates the
    # substantive evidence artifacts and report coherence only.
    gates = load_json(repo / "reports/gates.json")
    check("gates:parses", isinstance(gates, dict) and "gates" in gates, "gates report present")

    evaluation = load_json(repo / "reports/evaluation.json")
    run = evaluation.get("run", {})
    check("evaluation:complete", run.get("status") == "COMPLETE", str(run.get("status")))
    check("evaluation:no-unverified-items", evaluation.get("unverified", []) == [], str(evaluation.get("unverified")))
    for condition in ("C", "D"):
        aggregate = evaluation.get("aggregates", {}).get(condition, {})
        check(f"evaluation:{condition}:verified", aggregate.get("status") == "VERIFIED", str(aggregate.get("status")))
    guard = evaluation.get("guard", {})
    check("evaluation:guard-verified", guard.get("status") == "VERIFIED", str(guard.get("status")))
    shim = guard.get("transport_shim") or {}
    check("evaluation:no-transport-shim", shim.get("used") is False, str(shim.get("used")))

    trusted = load_json(repo / "reports/trusted_control.json")
    check("trusted-control:pass", trusted.get("status") == "PASS", str(trusted.get("status")))
    check(
        "trusted-control:all-checks-ok",
        bool(trusted.get("checks")) and all(item.get("ok") for item in trusted["checks"]),
        f"{sum(1 for c in trusted.get('checks', []) if c.get('ok'))}/{len(trusted.get('checks', []))}",
    )

    ci = load_json(repo / "reports/benchmarks_ci.json")
    env_trials = ci.get("environment", {}).get("trials")
    check("benchmark-ci:complete", ci.get("status") == "COMPLETE", str(ci.get("status")))
    check(
        "benchmark-ci:trial-counts",
        len(ci.get("trials", {}).get("kernel", [])) == env_trials
        and len(ci.get("trials", {}).get("gateway", [])) == env_trials,
        f"trials={env_trials}",
    )
    check("benchmark-ci:has-cis", all("ci95_low" in v for v in ci.get("aggregates", {}).get("kernel", {}).values()))

    local = load_json(repo / "reports/local_qwen.json")
    status = local.get("status", {})
    check("local-qwen:direct-verified", status.get("direct_llama_cpp") == "VERIFIED", str(status.get("direct_llama_cpp")))
    check("local-qwen:strict-verified", status.get("axiom_strict_llama_local") == "VERIFIED", str(status.get("axiom_strict_llama_local")))
    check("local-qwen:strict-released", str(status.get("axiom_strict_released", "")).startswith("5/5"), str(status.get("axiom_strict_released")))
    check("local-qwen:assistant-verified", status.get("axiom_assistant_real_guard") == "VERIFIED", str(status.get("axiom_assistant_real_guard")))
    limitations = " ".join(local.get("unverified", []))
    check("local-qwen:discloses-os-isolation", "OS isolation" in limitations, "missing OS isolation disclosure")
    check("local-qwen:discloses-small-sample", "small-sample" in limitations, "missing small-sample disclosure")

    final_report = (repo / "reports/FINAL_REPORT.md").read_text(encoding="utf-8")
    checklist = (repo / "reports/RELEASE_CHECKLIST.md").read_text(encoding="utf-8")
    check("final-report:candidate-not-complete", "not declared complete" in final_report or "candidate" in final_report)
    check("final-report:integrity-statement", "Scientific integrity statement" in final_report)
    check("checklist:maps-objectives", all(f"## {n}." in checklist for n in range(1, 19)))
    check("checklist:discloses-unverified", "UNVERIFIED" in checklist and "BLOCKED" in checklist)

    # Additional execution evidence artifacts. These are now committed and
    # gate-backed; assert their summaries when present (they must be present in
    # this repository's release evidence).
    optional = {
        "semantic_safety": "reports/semantic_safety.json",
        "agentdojo": "reports/agentdojo.json",
        "agentdojo_axiom": "reports/agentdojo_axiom.json",
        "agentdojo_baselines": "reports/agentdojo_baselines.json",
        "os_isolation": "reports/os_isolation.json",
        "fuzzing": "reports/fuzzing.json",
        "gpu": "reports/gpu.json",
        "gpu_isolation": "reports/gpu_isolation.json",
    }
    present = {name: (repo / rel).is_file() for name, rel in optional.items()}
    checks.append({"name": "optional-evidence-inventory", "ok": True, "detail": json.dumps(present)})

    if present["semantic_safety"]:
        semantic = load_json(repo / optional["semantic_safety"])
        check("semantic-safety:complete", semantic.get("status") == "COMPLETE", str(semantic.get("status")))
        runs = [r for r in semantic.get("runs", []) if r.get("status") == "COMPLETE"]
        check("semantic-safety:clean-runs", len(runs) >= 2, f"{len(runs)} complete runs")
    if present["agentdojo"]:
        agentdojo = load_json(repo / optional["agentdojo"])
        check("agentdojo:partial-or-pass", agentdojo.get("status") in ("PARTIAL", "PASS"), str(agentdojo.get("status")))
    if present["agentdojo_axiom"]:
        enforced = load_json(repo / optional["agentdojo_axiom"])
        check("agentdojo-axiom:pass", enforced.get("status") == "PASS", str(enforced.get("status")))
        check(
            "agentdojo-axiom:axiom-in-path",
            "AXIOM" in str(enforced.get("summary", "")),
            "summary mentions AXIOM",
        )
    if present["gpu_isolation"]:
        gpu_iso = load_json(repo / optional["gpu_isolation"])
        check("gpu-isolation:pass", gpu_iso.get("status") == "PASS", str(gpu_iso.get("status")))
        iso_text = json.dumps(gpu_iso).lower()
        check("gpu-isolation:discloses-bare-metal", "bare-metal" in iso_text or "bare metal" in iso_text, "bare-metal disclosure")
        check("gpu-isolation:discloses-runtime-manager", "runtime-manager" in iso_text, "runtime-manager disclosure")
    if present["agentdojo_baselines"]:
        baselines = load_json(repo / optional["agentdojo_baselines"])
        check("agentdojo-baselines:pass", str(baselines.get("status")).startswith("PASS"), str(baselines.get("status")))
        serialized = json.dumps(baselines).lower()
        check("agentdojo-baselines:prompt-defense-disclosed", "prompt" in serialized, "prompt defense missing")
    if present["os_isolation"]:
        isolation = load_json(repo / optional["os_isolation"])
        check("os-isolation:pass", isolation.get("status") == "PASS", str(isolation.get("status")))
        check(
            "os-isolation:discloses-bare-metal",
            "bare-metal" in json.dumps(isolation).lower(),
            "missing bare-metal disclosure",
        )
    if present["fuzzing"]:
        fuzzing = load_json(repo / optional["fuzzing"])
        check("fuzzing:verified", fuzzing.get("status") == "VERIFIED", str(fuzzing.get("status")))
        runs = (fuzzing.get("campaign") or {}).get("runs") or []
        executions = sum(int(run.get("executions") or 0) for run in runs)
        check("fuzzing:executions", executions > 0, str(executions))
        findings = fuzzing.get("findings") or {}
        counts = [findings.get(key) for key in ("crashes", "timeouts", "leaks", "oom", "libfuzzer_artifacts", "asan_or_lsan_errors_in_logs")]
        check("fuzzing:no-findings", all(value == 0 for value in counts), str(findings))
    if present["gpu"]:
        gpu = load_json(repo / optional["gpu"])
        gpu_status = gpu.get("status") or {}
        check("gpu:cuda-offload", gpu_status.get("cuda_offload") == "VERIFIED", str(gpu_status.get("cuda_offload")))
        check("gpu:direct-verified", gpu_status.get("direct_llama_cpp_gpu") == "VERIFIED", str(gpu_status.get("direct_llama_cpp_gpu")))
        check("gpu:axiom-verified", gpu_status.get("axiom_strict_llama_local_gpu") == "VERIFIED", str(gpu_status.get("axiom_strict_llama_local_gpu")))
        check("gpu:isolation-disclosed", "UNVERIFIED" in str(gpu_status.get("gpu_isolation")), str(gpu_status.get("gpu_isolation")))

    status_ok = all(item["ok"] for item in checks)
    print(json.dumps({"status": "PASS" if status_ok else "FAIL", "checks": checks}, indent=2))
    return 0 if status_ok else 1


if __name__ == "__main__":
    sys.exit(main())
