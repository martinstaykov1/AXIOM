#!/usr/bin/env bash
# ---------------------------------------------------------------------------
# AXIOM verification gate runner (Linux/WSL2, bash).
#
# Mirrors scripts/verify.ps1: runs every feasible gate, captures command +
# exit status, writes reports/gates.json and reports/gates.md.
#
# Honesty rules:
#   * Gates that cannot run are BLOCKED/UNVERIFIED with a concrete reason.
#   * No silent skips; every gate appears in the report.
#   * Exit 0 = no FAIL; 1 = at least one FAIL; 5 with --strict if any gate is
#     not PASS.
#
# Usage: bash scripts/verify.sh [--quick] [--strict]
# ---------------------------------------------------------------------------
set -uo pipefail

QUICK=0
STRICT=0
NO_RELEASE=0
for arg in "$@"; do
  case "$arg" in
    --quick) QUICK=1 ;;
    --strict) STRICT=1 ;;
    --no-release) NO_RELEASE=1 ;;
    *) echo "unknown argument: $arg" >&2; exit 2 ;;
  esac
done

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"
REPORTS_DIR="$ROOT/reports"
mkdir -p "$REPORTS_DIR"
# Keep C-build temp files inside the repository workspace (host-sandbox safe).
mkdir -p "$ROOT/.tmp"
export TMPDIR="$ROOT/.tmp"
export TMP="$ROOT/.tmp"
export TEMP="$ROOT/.tmp"

GATES_JSON="$REPORTS_DIR/gates.jsonl"
: > "$GATES_JSON"

json_escape() {
  # minimal escaping sufficient for captured command output
  python - "$1" <<'PY'
import json, sys
print(json.dumps(sys.argv[1]))
PY
}

record_gate() {
  local id="$1" name="$2" status="$3" command="$4" exit_code="$5" duration="$6" summary="$7" reason="$8"
  printf '{"id":%s,"name":%s,"status":%s,"command":%s,"exit_code":%s,"duration_seconds":%s,"summary":%s,"blocked_reason":%s}\n' \
    "$(json_escape "$id")" "$(json_escape "$name")" "$(json_escape "$status")" \
    "$(json_escape "$command")" "$exit_code" "$duration" "$(json_escape "$summary")" \
    "$(json_escape "$reason")" >> "$GATES_JSON"
}

run_gate() {
  local id="$1" name="$2" command="$3" reason="$4"
  shift 4
  if [[ -n "$reason" ]]; then
    echo "[..] $id: BLOCKED/UNVERIFIED — $reason"
    if [[ "$reason" == UNVERIFIED:* ]]; then
      record_gate "$id" "$name" "UNVERIFIED" "$command" "null" "null" "" "${reason#UNVERIFIED:}"
    else
      record_gate "$id" "$name" "BLOCKED" "$command" "null" "null" "" "$reason"
    fi
    return
  fi
  echo "[..] $id"
  local start end duration output exit_code status summary
  start=$(date +%s)
  output=$("$@" 2>&1)
  exit_code=$?
  end=$(date +%s)
  duration=$((end - start))
  if [[ $exit_code -eq 0 ]]; then status=PASS; else status=FAIL; fi
  summary=$(printf '%s' "$output" | tail -n 6 | tr '\n' '|' | cut -c1-900)
  if [[ "$status" == PASS ]]; then
    echo "[..] $id: PASS (${duration}s)"
  else
    echo "[..] $id: FAIL (${duration}s)"
  fi
  record_gate "$id" "$name" "$status" "$command" "$exit_code" "$duration" "$summary" ""
}

have() { command -v "$1" >/dev/null 2>&1; }

run_gate fmt "Rust formatting" "cargo fmt --all -- --check" "" cargo fmt --all -- --check
run_gate clippy "Clippy deny warnings" "cargo clippy --workspace --all-targets -- -D warnings" "" \
  cargo clippy --workspace --all-targets -- -D warnings
run_gate tests "Rust test suite" "cargo test --workspace --locked" "" cargo test --workspace --locked

if [[ $QUICK -eq 1 || $NO_RELEASE -eq 1 ]]; then
  record_gate release-build "Release build" "UNVERIFIED" "cargo build --workspace --release --locked" "null" "null" "" "skipped in quick/no-release mode"
else
  run_gate release-build "Release build" "cargo build --workspace --release --locked" "" \
    cargo build --workspace --release --locked
fi

if have cargo-audit; then
  run_gate cargo-audit "RustSec audit" "cargo audit" "" cargo audit
else
  record_gate cargo-audit "RustSec audit" "BLOCKED" "cargo audit" "null" "null" "" "cargo-audit not installed"
fi

if have cargo-deny; then
  # Workspace-local CARGO_HOME: cargo-deny writes an advisory DB + lock file
  # under CARGO_HOME; keep it inside the repo (git-ignored, cached).
  (
    export CARGO_HOME="$ROOT/.cargo-home"
    mkdir -p "$CARGO_HOME/advisory-dbs"
    run_gate cargo-deny "Dependency policy" "cargo deny check" "" cargo deny check
  )
else
  record_gate cargo-deny "Dependency policy" "BLOCKED" "cargo deny check" "null" "null" "" "cargo-deny not installed"
fi

TLA_JAR="$ROOT/.tools/tla2tools.jar"
if [[ -f "$ROOT/formal/Axiom.tla" && -f "$TLA_JAR" ]]; then
  run_gate tlc-axiom "TLA+ Axiom model check" "bash formal/run_axiom.sh" "" bash formal/run_axiom.sh
elif [[ ! -f "$ROOT/formal/Axiom.tla" ]]; then
  record_gate tlc-axiom "TLA+ Axiom model check" "UNVERIFIED" "bash formal/run_axiom.sh" "null" "null" "" "formal/Axiom.tla missing from checkout"
else
  record_gate tlc-axiom "TLA+ Axiom model check" "BLOCKED" "bash formal/run_axiom.sh" "null" "null" "" "pinned TLC toolchain missing; run scripts/setup_formal.sh"
fi

if [[ -f "$TLA_JAR" && -f "$ROOT/formal/smoke/run_smoke.sh" ]]; then
  run_gate tlc-smoke "TLA+ TLC smoke check" "bash formal/smoke/run_smoke.sh" "" bash formal/smoke/run_smoke.sh
else
  record_gate tlc-smoke "TLA+ TLC smoke check" "BLOCKED" "bash formal/smoke/run_smoke.sh" "null" "null" "" "pinned TLC toolchain or smoke runner missing"
fi

if [[ -f "$ROOT/crates/axiom-broker/tests/formal_conformance.rs" ]]; then
  run_gate tlc-conformance "Formal/Rust trace conformance" "cargo test -p axiom-broker --test formal_conformance --locked" "" \
    cargo test -p axiom-broker --test formal_conformance --locked
else
  record_gate tlc-conformance "Formal/Rust trace conformance" "UNVERIFIED" "cargo test -p axiom-broker --test formal_conformance --locked" "null" "null" "" "trace-conformance test file missing from checkout"
fi

run_gate lab-policy "Repository lab policy validates" "cargo test -p axiom-policy --test lab_policy --locked" "" \
  cargo test -p axiom-policy --test lab_policy --locked

if have python && [[ -d "$ROOT/guard/tests" ]]; then
  run_gate python-tests "Python tests (guard + SDK)" "python -m pytest guard/tests sdk/python/tests -q" "" \
    env PYTHONPATH="$ROOT/guard:$ROOT/sdk/python" python -m pytest guard/tests sdk/python/tests -q
else
  record_gate python-tests "Python tests (guard + SDK)" "UNVERIFIED" "python -m pytest guard/tests sdk/python/tests -q" "null" "null" "" \
    "python interpreter or guard tests unavailable"
fi

if have python && [[ -f "$ROOT/dashboard/tests/static_check.py" ]]; then
  run_gate dashboard-static "Dashboard static security/structure check" \
    "python dashboard/tests/static_check.py" "" \
    python "$ROOT/dashboard/tests/static_check.py"
else
  record_gate dashboard-static "Dashboard static security/structure check" "UNVERIFIED" \
    "python dashboard/tests/static_check.py" "null" "null" "" \
    "python interpreter or dashboard static checker unavailable"
fi

if have python && python -c 'import playwright' >/dev/null 2>&1 && [[ -x "$ROOT/target/release/axiom" && -f "$ROOT/tests/browser/dashboard_e2e.py" ]]; then
  run_gate dashboard-browser "Browser E2E (headless Playwright, Rust-served dashboard)" \
    "python tests/browser/dashboard_e2e.py" "" \
    python "$ROOT/tests/browser/dashboard_e2e.py"
else
  record_gate dashboard-browser "Browser E2E (headless Playwright, Rust-served dashboard)" "BLOCKED" \
    "python tests/browser/dashboard_e2e.py" "null" "null" "" \
    "requires a completed release build, python playwright and tests/browser/dashboard_e2e.py"
fi

if have python && [[ -x "$ROOT/target/release/axiom" && -f "$ROOT/benchmarks/evaluation/trusted_control_probe.py" ]]; then
  run_gate trusted-control-probe "Trusted-control channel probe (explicit opt-in, audited)" \
    "python benchmarks/evaluation/trusted_control_probe.py" "" \
    python "$ROOT/benchmarks/evaluation/trusted_control_probe.py"
else
  record_gate trusted-control-probe "Trusted-control channel probe (explicit opt-in, audited)" "BLOCKED" \
    "python benchmarks/evaluation/trusted_control_probe.py" "null" "null" "" \
    "requires a completed release build and benchmarks/evaluation/trusted_control_probe.py"
fi

if have python && [[ -x "$ROOT/target/release/axiom" && -f "$ROOT/benchmarks/evaluation/run_evaluation.sh" ]]; then
  run_gate phase9-evaluation "Phase 9 held-out synthetic evaluation (A/B/C/D)" \
    "bash benchmarks/evaluation/run_evaluation.sh" "" \
    bash "$ROOT/benchmarks/evaluation/run_evaluation.sh"
else
  record_gate phase9-evaluation "Phase 9 held-out synthetic evaluation (A/B/C/D)" "BLOCKED" \
    "bash benchmarks/evaluation/run_evaluation.sh" "null" "null" "" \
    "requires a completed release build, python and benchmarks/evaluation/run_evaluation.sh"
fi

if have python && [[ -d "$GUARD_WEIGHTS" ]]; then
  run_gate guard-response-role "Real Granite Guardian response-role spot check (CPU)" \
    "python guard/smoke_response_role.py" "" \
    env PYTHONPATH="$ROOT/guard" python "$ROOT/guard/smoke_response_role.py"
else
  record_gate guard-response-role "Real Granite Guardian response-role spot check (CPU)" "BLOCKED" \
    "python guard/smoke_response_role.py" "null" "null" "" \
    "pinned Granite Guardian weights not present in guard/.cache (not committed)"
fi

GUARD_WEIGHTS="$ROOT/guard/.cache/models--ibm-granite--granite-guardian-3.1-2b"
if have python && [[ -d "$GUARD_WEIGHTS" ]]; then
  run_gate guard-real-model "Real Granite Guardian spot check (pinned weights, CPU)" \
    "python guard/smoke_real_model.py" "" \
    env PYTHONPATH="$ROOT/guard" python guard/smoke_real_model.py
else
  record_gate guard-real-model "Real Granite Guardian spot check (pinned weights, CPU)" "BLOCKED" \
    "python guard/smoke_real_model.py" "null" "null" "" \
    "pinned Granite Guardian 3.1 2B weights not present in guard/.cache (5.07 GB, not committed); fetch per guard/README.md"
fi

if [[ -f "$ROOT/scripts/os_isolation_test.sh" ]]; then
  if [[ "$(uname -s)" == "Linux" ]] && have podman; then
    run_gate os-isolation "OS isolation tests (rootless Podman)" "bash scripts/os_isolation_test.sh" "" \
      bash scripts/os_isolation_test.sh
  else
    record_gate os-isolation "OS isolation tests (rootless Podman)" "BLOCKED" "bash scripts/os_isolation_test.sh" "null" "null" "" \
      "requires Linux with rootless Podman; unavailable on this host"
  fi
else
  record_gate os-isolation "OS isolation tests (rootless Podman)" "UNVERIFIED" "bash scripts/os_isolation_test.sh" "null" "null" "" "isolation test harness missing from checkout"
fi

if [[ -f "$ROOT/fuzz/Cargo.toml" ]]; then
  if [[ "$(uname -s)" == "Linux" ]] && have cargo-fuzz; then
    run_gate fuzz-smoke "Parser fuzzing (coverage-guided)" "cargo +nightly fuzz run action_proposal -- -max_total_time=30" "" \
      cargo +nightly fuzz run action_proposal -- -max_total_time=30
  else
    record_gate fuzz-smoke "Parser fuzzing (coverage-guided)" "BLOCKED" "cargo +nightly fuzz run ..." "null" "null" "" \
      "requires Linux or MSVC host with libFuzzer runtime; see fuzz/README.md"
  fi
else
  record_gate fuzz-smoke "Parser fuzzing (coverage-guided)" "BLOCKED" "cargo +nightly fuzz run ..." "null" "null" "" "fuzz targets missing"
fi

export PROPTEST_CASES=5000
run_gate parser-robustness "Randomized parser robustness" "PROPTEST_CASES=5000 cargo test -p axiom-core -p axiom-policy --test properties --locked" "" \
  cargo test -p axiom-core -p axiom-policy --test properties --locked
unset PROPTEST_CASES

if [[ -x "$ROOT/target/release/axiom" && -f "$ROOT/scripts/e2e_gateway.sh" ]]; then
  run_gate gateway-e2e "End-to-end gateway (real serve + Python SDK + CLI admin)" \
    "bash scripts/e2e_gateway.sh" "" bash "$ROOT/scripts/e2e_gateway.sh"
else
  record_gate gateway-e2e "End-to-end gateway (real serve + Python SDK + CLI admin)" "BLOCKED" \
    "bash scripts/e2e_gateway.sh" "null" "null" "" \
    "requires a completed release build (target/release/axiom) and scripts/e2e_gateway.sh"
fi

if have python && [[ -x "$ROOT/target/release/axiom" && -f "$ROOT/scripts/benchmark_ci.py" ]]; then
  run_gate benchmark-ci "Repeated-trial benchmarks with 95% confidence intervals" \
    "python scripts/benchmark_ci.py" "" \
    python "$ROOT/scripts/benchmark_ci.py"
else
  record_gate benchmark-ci "Repeated-trial benchmarks with 95% confidence intervals" "BLOCKED" \
    "python scripts/benchmark_ci.py" "null" "null" "" \
    "requires a completed release build and scripts/benchmark_ci.py"
fi

if [[ -x "$ROOT/target/release/axiom" && -f "$ROOT/scripts/run_benchmarks.sh" ]]; then
  run_gate benchmarks "Benchmark suite (kernel + gateway fixture microbenchmarks)" \
    "bash scripts/run_benchmarks.sh" "" bash "$ROOT/scripts/run_benchmarks.sh"
else
  record_gate benchmarks "Benchmark suite (kernel + gateway fixture microbenchmarks)" "BLOCKED" \
    "bash scripts/run_benchmarks.sh" "null" "null" "" \
    "requires a completed release build (target/release/axiom) and scripts/run_benchmarks.sh"
fi

missing=0
if have python && [[ -f "$ROOT/scripts/check_evidence.py" ]]; then
  run_gate evidence-consistency "Evidence consistency (gates/evaluation/trusted-control/benchmark-CI/local-Qwen)" \
    "python scripts/check_evidence.py" "" \
    python "$ROOT/scripts/check_evidence.py"
else
  record_gate evidence-consistency "Evidence consistency (gates/evaluation/trusted-control/benchmark-CI/local-Qwen)" "BLOCKED" \
    "python scripts/check_evidence.py" "null" "null" "" \
    "requires python and scripts/check_evidence.py"
fi

for f in README.md RESEARCH.md docs/THREAT_MODEL.md docs/ARCHITECTURE.md SPECIFICATION.md PLAN.md EVIDENCE.md PROGRESS.md AGENTS.md LICENSE SECURITY.md CONTRIBUTING.md CHANGELOG.md CITATION.cff docs/cli.md docs/SECURITY_GUARANTEES.md docs/LIMITATIONS.md docs/QUICKSTART.md docs/REPRODUCIBILITY.md docs/FORMAL_VERIFICATION.md docs/BENCHMARKS.md docs/ROADMAP.md reports/FINAL_REPORT.md reports/RELEASE_CHECKLIST.md; do
  [[ -f "$ROOT/$f" ]] || missing=1
done
if [[ $missing -eq 0 ]]; then
  record_gate docs "Required design documents present" "PASS" "file presence check" "0" "0" "all present" ""
else
  record_gate docs "Required design documents present" "FAIL" "file presence check" "1" "0" "missing documents" ""
fi

# ---------------------------------------------------------------------------
# Aggregate
# ---------------------------------------------------------------------------
python - "$REPORTS_DIR" "$GATES_JSON" "$QUICK" <<'PY'
import json, os, sys, datetime, platform, subprocess

reports_dir, gates_path, quick = sys.argv[1], sys.argv[2], sys.argv[3] == "1"
gates = []
with open(gates_path, encoding="utf-8") as fh:
    for line in fh:
        line = line.strip()
        if line:
            gates.append(json.loads(line))

def sh(cmd):
    try:
        return subprocess.run(cmd, capture_output=True, text=True, timeout=30).stdout.strip()
    except Exception as exc:  # noqa: BLE001 - reporting only
        return f"<unavailable: {exc}>"

counts = {"PASS": 0, "FAIL": 0, "BLOCKED": 0, "UNVERIFIED": 0}
for gate in gates:
    counts[gate["status"]] += 1

env = {
    "schema_version": 1,
    "generated_at": datetime.datetime.now(datetime.timezone.utc).isoformat(),
    "commit_sha": sh(["git", "rev-parse", "HEAD"]) or "UNBORN",
    "git_dirty": bool(sh(["git", "status", "--porcelain"])),
    "host_os": platform.platform(),
    "rustc": sh(["rustc", "--version"]),
    "python": sh(["python", "--version"]),
    "quick_mode": quick,
}
report = {"environment": env, "counts": counts, "gates": gates}
with open(os.path.join(reports_dir, "gates.json"), "w", encoding="utf-8") as fh:
    json.dump(report, fh, indent=2)
    fh.write("\n")

lines = ["# AXIOM verification gates", "",
         f"Generated: {env['generated_at']}  ",
         f"Commit: `{env['commit_sha']}` (dirty: {env['git_dirty']})  ",
         f"Host: {env['host_os']}  Rust: {env['rustc']}  Python: {env['python']}", "",
         "| Gate | Status | Command | Duration (s) |", "|---|---|---|---|"]
for gate in gates:
    cmd = str(gate.get("command", "")).replace("|", "\\|")
    lines.append(f"| {gate['id']} | **{gate['status']}** | `{cmd}` | {gate.get('duration_seconds')} |")
lines.append("")
non_pass = [g for g in gates if g["status"] != "PASS"]
if not non_pass:
    lines.append("All gates PASS.")
else:
    lines.append("## Non-PASS gates and reasons")
    lines.append("")
    for gate in non_pass:
        lines.append(f"### {gate['id']} — {gate['status']}")
        lines.append("")
        reason = gate.get("blocked_reason") or gate.get("summary")
        if reason:
            lines.append(f"Reason: {reason}")
        lines.append("")
with open(os.path.join(reports_dir, "gates.md"), "w", encoding="utf-8") as fh:
    fh.write("\n".join(lines) + "\n")

os.remove(gates_path)
print()
print(f"Gates: PASS={counts['PASS']} FAIL={counts['FAIL']} BLOCKED={counts['BLOCKED']} UNVERIFIED={counts['UNVERIFIED']}")
print(f"Report: {os.path.join(reports_dir, 'gates.json')}")
print(f"Report: {os.path.join(reports_dir, 'gates.md')}")
sys.exit(1 if counts["FAIL"] else (5 if counts["BLOCKED"] or counts["UNVERIFIED"] else 0))
PY
exit $?
