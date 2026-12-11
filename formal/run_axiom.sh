#!/usr/bin/env bash
# AXIOM TLA+ model-checking runner (Linux/macOS/WSL2, bash).
#
# Mirror of formal/run_axiom.ps1: runs the pinned TLC toolchain over
# formal/Axiom.tla for two correct configurations and eight invariant-breaking
# mutants, then writes formal/tlc-summary.json / formal/tlc-summary.md.
#
# A correct configuration must pass all invariants with non-zero action
# coverage; a mutant configuration must violate exactly the invariant whose
# check it removes. Toolchain absence is BLOCKED (exit 2).
#
# NOTE: this script has been syntax-checked only on the Windows development
# host (no Linux runtime available there); the PowerShell runner is the
# verified path on that host. On Ubuntu 24.04/WSL2 this is the reference path.
set -uo pipefail

FORMAL_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$FORMAL_DIR/.." && pwd)"
TOOLS_DIR="$REPO_ROOT/.tools"
JAR="$TOOLS_DIR/tla2tools.jar"
TMP_ROOT="$TOOLS_DIR/tmp"
META_BASE="$TMP_ROOT/tlc-axiom"
LOG_DIR="$TMP_ROOT/tlc-logs"

if [[ ! -f "$FORMAL_DIR/Axiom.tla" ]]; then
  echo "FAIL: formal/Axiom.tla not found" >&2
  exit 2
fi
if [[ ! -f "$JAR" ]]; then
  echo "BLOCKED: pinned TLC toolchain missing; run scripts/setup_formal.sh" >&2
  exit 2
fi

JAVA=""
for candidate in "$TOOLS_DIR"/jdk-*/bin/java; do
  if [[ -x "$candidate" ]]; then JAVA="$candidate"; fi
done
if [[ -z "$JAVA" ]]; then
  if command -v java >/dev/null 2>&1; then
    JAVA="$(command -v java)"
    echo "WARN: using system Java fallback (no bundled JDK found)" >&2
  else
    echo "BLOCKED: no Java runtime found" >&2
    exit 2
  fi
fi

mkdir -p "$TMP_ROOT" "$META_BASE" "$LOG_DIR"
case "$(cd "$TMP_ROOT" && pwd -P)" in
  "$(cd "$TOOLS_DIR" && pwd -P)"/*) ;;
  *) echo "FAIL: scratch directory escapes .tools" >&2; exit 2 ;;
esac

# name|config|expectation|invariant
RUNS=(
  "small-correct|Axiom.cfg|pass|"
  "dual-correct|configs/dual.cfg|pass|"
  "mutant-no-shutdown|configs/mutant-no-shutdown.cfg|fail|NoEffectAfterShutdownAck"
  "mutant-no-revocation|configs/mutant-no-revocation.cfg|fail|NoExecutionAfterRevocation"
  "mutant-ignore-uses|configs/mutant-ignore-uses.cfg|fail|NoCapabilityReuseBeyondScope"
  "mutant-ignore-label|configs/mutant-ignore-label.cfg|fail|NoUnauthorizedRelease"
  "mutant-self-grant|configs/mutant-self-grant.cfg|fail|NoSelfGrantedPermissions"
  "mutant-unauthorized-policy-change|configs/mutant-unauthorized-policy-change.cfg|fail|NoUnauthorizedPolicyChange"
  "mutant-skip-receipt|configs/mutant-skip-receipt.cfg|fail|EveryEffectHasReceipt"
  "mutant-replay-uncertain|configs/mutant-replay-uncertain.cfg|fail|NoDuplicateEffects"
)

TSV="$LOG_DIR/results.tsv"
: > "$TSV"
OVERALL=0
START_TIME=$(date +%s)

for run in "${RUNS[@]}"; do
  IFS='|' read -r name cfg expectation expected_invariant <<< "$run"
  cfg_path="$FORMAL_DIR/$cfg"
  if [[ ! -f "$cfg_path" ]]; then
    echo "[$name] FAIL: config missing: $cfg_path" >&2
    printf '%s\t%s\t%s\tFAIL\t0\t0\t0\t0\tconfig-missing\n' "$name" "$cfg" "$expectation" >> "$TSV"
    OVERALL=1
    continue
  fi
  meta="$META_BASE/$name"
  rm -rf "$meta"
  mkdir -p "$meta"
  log="$LOG_DIR/$name.log"
  echo "[$name] running TLC ($expectation)"
  run_start=$(date +%s)
  (
    cd "$FORMAL_DIR" || exit 2
    extra=()
    if [[ "$expectation" == "pass" ]]; then extra=(-coverage 1); fi
    "$JAVA" -XX:+UseParallelGC "-Djava.io.tmpdir=$TMP_ROOT" -cp "$JAR" tlc2.TLC \
      -workers 4 -seed 1 -metadir "$meta" -config "$cfg_path" "${extra[@]}" Axiom.tla
  ) > "$log" 2>&1
  code=$?
  run_end=$(date +%s)
  seconds=$((run_end - run_start))

  no_error=0
  grep -q 'No error has been found' "$log" && no_error=1
  states=""; distinct=""; depth=""
  states_line=$(grep -oE '[0-9]+ states generated, [0-9]+ distinct states found' "$log" | tail -n 1 || true)
  if [[ -n "$states_line" ]]; then
    states=$(echo "$states_line" | grep -oE '^[0-9]+')
    distinct=$(echo "$states_line" | grep -oE '[0-9]+ distinct' | grep -oE '^[0-9]+')
  fi
  depth=$(grep -oE 'depth of the complete state graph search is [0-9]+' "$log" | tail -n 1 | grep -oE '[0-9]+$' || true)
  violated=$(grep -oE 'Invariant [A-Za-z0-9_]+ is violated' "$log" | awk '{print $2}' | tr '\n' ',' | sed 's/,$//' || true)

  required="CreateSession Approve Execute RevokeSession EmergencyStop AdvanceTime PolicyUpdate Recover FinalizeIntent"
  missing=""
  if [[ "$expectation" == "pass" ]]; then
    for action in $required; do
      count=$(grep -E "^<$action line .*of module Axiom>: [0-9]+:[0-9]+" "$log" | tail -n 1 | sed -E 's/.*: ([0-9]+):([0-9]+)$/\2/')
      if [[ -z "$count" || "$count" == "0" ]]; then missing="$missing $action"; fi
    done
  fi

  if [[ "$expectation" == "pass" ]]; then
    if [[ $code -eq 0 && $no_error -eq 1 && -z "$missing" ]]; then status=PASS; else status=FAIL; fi
  else
    if echo ",$violated," | grep -q ",$expected_invariant,"; then status=PASS; else status=FAIL; fi
  fi
  if [[ "$status" != PASS ]]; then OVERALL=1; fi
  echo "[$name] $status states=$states distinct=$distinct depth=$depth violated=$violated missing-coverage=$missing"
  printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\n' \
    "$name" "$cfg" "$expectation" "$status" "${states:-0}" "${distinct:-0}" "${depth:-0}" "$seconds" "$violated" >> "$TSV"
done

END_TIME=$(date +%s)
TOTAL=$((END_TIME - START_TIME))

if command -v python3 >/dev/null 2>&1; then
  python3 - "$TSV" "$FORMAL_DIR/tlc-summary.json" "$FORMAL_DIR/tlc-summary.md" "$OVERALL" "$TOTAL" <<'PY'
import json, sys, datetime, hashlib, subprocess, os

tsv, json_path, md_path, overall, total = sys.argv[1:6]
runs = []
with open(tsv, encoding="utf-8") as fh:
    for line in fh:
        line = line.rstrip("\n")
        if not line:
            continue
        name, cfg, expectation, status, states, distinct, depth, seconds, violated = line.split("\t")
        runs.append({
            "name": name, "config": cfg, "expectation": expectation, "status": status,
            "states_generated": int(states or 0), "states_distinct": int(distinct or 0),
            "depth": int(depth or 0), "duration_seconds": int(seconds or 0),
            "violated_invariants": [v for v in violated.split(",") if v and v != "none"],
            "log": f".tools/tmp/tlc-logs/{name}.log",
        })
jar = os.path.join(os.path.dirname(json_path), "..", ".tools", "tla2tools.jar")
sha = hashlib.sha256(open(jar, "rb").read()).hexdigest() if os.path.exists(jar) else ""
commit = subprocess.run(["git", "-C", os.path.dirname(json_path), "rev-parse", "HEAD"],
                        capture_output=True, text=True).stdout.strip() or "UNBORN"
summary = {
    "schema_version": 1,
    "generated_at": datetime.datetime.now(datetime.timezone.utc).isoformat(),
    "commit_sha": commit,
    "runner": "formal/run_axiom.sh",
    "tla2tools_sha256": sha,
    "model": "formal/Axiom.tla",
    "overall": "PASS" if overall == "0" else "FAIL",
    "duration_seconds": int(total),
    "runs": runs,
    "notes": [
        "TLC is a finite-state model checker: bounded evidence about the abstract design, not a proof of the Rust implementation.",
        "Mutant configurations intentionally remove one enforcement check; each must produce the corresponding invariant counterexample, otherwise the invariant would be vacuous.",
        "Bash runner: written for Linux/WSL2; runtime verification on the Windows-only development host is UNVERIFIED (PowerShell runner is verified there).",
    ],
}
with open(json_path, "w", encoding="utf-8") as fh:
    json.dump(summary, fh, indent=2)
    fh.write("\n")
lines = ["# AXIOM TLA+ model-checking results (bash runner)", "",
         f"Generated: {summary['generated_at']}  ", f"Commit: `{commit}`  ",
         f"Overall: **{summary['overall']}**  ", "",
         "| Run | Expectation | Result | States generated | Distinct | Depth | Time (s) |",
         "|---|---|---|---|---|---|---|"]
for r in runs:
    lines.append(f"| {r['name']} | {r['expectation']} | **{r['status']}** | {r['states_generated']} | {r['states_distinct']} | {r['depth']} | {r['duration_seconds']} |")
with open(md_path, "w", encoding="utf-8") as fh:
    fh.write("\n".join(lines) + "\n")
PY
fi

echo
if [[ $OVERALL -eq 0 ]]; then
  echo "TLA+ MODEL CHECKING PASSED"
else
  echo "TLA+ MODEL CHECKING FAILED"
fi
exit "$OVERALL"
