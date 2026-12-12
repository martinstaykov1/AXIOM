#!/usr/bin/env bash
# AXIOM coverage-guided fuzzing wrapper (Linux / WSL2 Ubuntu 24.04, x86_64).
#
# Builds the two committed cargo-fuzz targets of `fuzz/` with a pinned nightly
# toolchain and AddressSanitizer, then executes each target's libFuzzer binary
# for a bounded wall-clock time. This provides the coverage-guided fuzzing
# execution that the Windows-GNU host cannot provide (see fuzz/README.md).
#
# Engineering choices (documented, deliberate):
#  * `cargo +<pin> fuzz build` builds the committed targets unchanged (no source
#    edits, no target edits, no Cargo.toml/lock edits).
#  * The libFuzzer binary is executed directly rather than via `cargo fuzz run`.
#    `cargo fuzz run` unconditionally creates `<repo>/fuzz/artifacts/<target>/`
#    inside the checkout; this wrapper must not write into `fuzz/`. Direct
#    execution is the same binary with the same flags cargo-fuzz would pass
#    (cargo-fuzz only adds ASAN_OPTIONS=detect_odr_violation=0 and its own
#    artifact prefix), with all state under $AXIOM_FUZZ_WORKDIR.
#  * Corpus, build dir, artifacts and logs live outside the repository
#    (defaults: $HOME/axiom-fuzz-work, $HOME/axiom-fuzz-target); the only repo
#    writes are the evidence logs under deploy/wsl/fuzz/evidence/.
#
# Exit codes:
#   0  every requested run completed and no crash/timeout/leak/OOM was reported
#   1  a crash/timeout/leak/OOM was found (artifact preserved under evidence/)
#   2  tooling or setup failure (missing pinned toolchain/cargo-fuzz, build
#      failure, bad plan, repo write guard tripped)
#
# Usage (from Windows):
#   wsl.exe -d Ubuntu-24.04 -u axiom -- bash /mnt/c/Users/marti/Downloads/dfg/deploy/wsl/fuzz/run-fuzz.sh
#
# Environment overrides (all optional):
#   AXIOM_REPO                 repo root (default: derived from script location)
#   AXIOM_FUZZ_PLAN            "target=seconds ..." pairs; default
#                              "action_proposal=60 policy_toml=60"
#                              Example extended: "action_proposal=60 policy_toml=60 action_proposal=120"
#   AXIOM_FUZZ_TOOLCHAIN       pinned nightly (default nightly-2026-12-12)
#   AXIOM_FUZZ_WORKDIR         corpus/artifacts root (default $HOME/axiom-fuzz-work)
#   AXIOM_FUZZ_TARGET_DIR      CARGO_TARGET_DIR (default $HOME/axiom-fuzz-target)
#   AXIOM_FUZZ_EVIDENCE_DIR    log directory (default <this script dir>/evidence)
#   AXIOM_FUZZ_BUILD_JOBS      cargo build parallelism (default 8)
#   AXIOM_FUZZ_MAX_LEN_DEFAULT / _ACTION_PROPOSAL / _POLICY_TOML   libFuzzer -max_len
#
# Non-claims: bounded time and bounded max_len; not a proof of absence, not a
# bare-metal claim (WSL2 virtualized kernel), and not a substitute for
# long-running OSS-Fuzz-style campaigns.
set -uo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO="${AXIOM_REPO:-$(cd "$SCRIPT_DIR/../../.." && pwd)}"
FUZZ_DIR="$REPO/fuzz"
EVIDENCE_DIR="${AXIOM_FUZZ_EVIDENCE_DIR:-$SCRIPT_DIR/evidence}"
WORK="${AXIOM_FUZZ_WORKDIR:-$HOME/axiom-fuzz-work}"
export CARGO_TARGET_DIR="${AXIOM_FUZZ_TARGET_DIR:-$HOME/axiom-fuzz-target}"
export CARGO_HOME="${CARGO_HOME:-$HOME/.cargo}"
export PATH="$CARGO_HOME/bin:$PATH"
TOOLCHAIN="${AXIOM_FUZZ_TOOLCHAIN:-nightly-2026-12-12}"
CARGO_FUZZ_PIN="0.13.2"
PLAN="${AXIOM_FUZZ_PLAN:-action_proposal=60 policy_toml=60}"
BUILD_JOBS="${AXIOM_FUZZ_BUILD_JOBS:-8}"
export CARGO_BUILD_JOBS="$BUILD_JOBS"
MAX_LEN_DEFAULT="${AXIOM_FUZZ_MAX_LEN_DEFAULT:-4096}"
MAX_LEN_ACTION_PROPOSAL="${AXIOM_FUZZ_MAX_LEN_ACTION_PROPOSAL:-8192}"
MAX_LEN_POLICY_TOML="${AXIOM_FUZZ_MAX_LEN_POLICY_TOML:-16384}"
HOST_TRIPLE="$(rustc -vV 2>/dev/null | awk '/^host: /{print $2}')"
STARTED_UTC="$(date -u +%Y-%m-%dT%H:%M:%SZ)"
SUMMARY_LOG="$EVIDENCE_DIR/summary.log"
SUMMARY_JSON="$EVIDENCE_DIR/summary.json"
CRASH_DIR="$EVIDENCE_DIR/crashes"

mkdir -p "$EVIDENCE_DIR" "$WORK/corpus" "$WORK/artifacts" "$WORK/logs" || {
  echo "SETUP FAILURE: cannot create evidence/work directories" >&2
  exit 2
}
: >"$SUMMARY_LOG"

say() { echo "$@" | tee -a "$SUMMARY_LOG"; }
tooling_fail() {
  echo "TOOLING/SETUP FAILURE: $*" | tee -a "$SUMMARY_LOG" >&2
  say "STATUS: BLOCKED (tooling)"
  say "RESULT: FAIL"
  exit 2
}
repo_tree_snapshot() {
  # Non-target/non-artifacts files under fuzz/ only; detects accidental repo writes.
  ( cd "$FUZZ_DIR" 2>/dev/null && find . -maxdepth 2 \( -name target -o -name artifacts \) -prune -o -type f -print0 | sort -z | xargs -0 -r sha256sum 2>/dev/null ) || true
}

say "=== AXIOM coverage-guided fuzzing (WSL2/Linux) ==="
say "started_utc:   $STARTED_UTC"
say "repo:          $REPO"
say "fuzz project:  $FUZZ_DIR"
say "toolchain:     $TOOLCHAIN"
say "cargo-fuzz:    $CARGO_FUZZ_PIN (pinned)"
say "plan:          $PLAN"
say "workdir:       $WORK"
say "target dir:    $CARGO_TARGET_DIR"
say "evidence:      $EVIDENCE_DIR"

# --- preflight: pinned tooling -------------------------------------------------
command -v cargo >/dev/null 2>&1 || tooling_fail "cargo not on PATH ($PATH)"
command -v rustup >/dev/null 2>&1 || tooling_fail "rustup not on PATH ($PATH)"
command -v cargo-fuzz >/dev/null 2>&1 || tooling_fail \
  "cargo-fuzz not installed for user $(id -un); install: cargo +$TOOLCHAIN install cargo-fuzz --version $CARGO_FUZZ_PIN --locked"
rustup toolchain list 2>/dev/null | grep -qE "^${TOOLCHAIN}(-x86_64-unknown-linux-gnu)?( |$)" || tooling_fail \
  "pinned toolchain $TOOLCHAIN not installed; install: rustup toolchain install $TOOLCHAIN --profile minimal"
cfuzz_ver="$(cargo-fuzz --version 2>/dev/null | awk '{print $2}')"
[[ "$cfuzz_ver" == "$CARGO_FUZZ_PIN" ]] || tooling_fail \
  "cargo-fuzz version is '${cfuzz_ver:-unknown}', pinned '$CARGO_FUZZ_PIN'"
[[ -f "$FUZZ_DIR/Cargo.toml" ]] || tooling_fail "missing $FUZZ_DIR/Cargo.toml"
[[ -f "$FUZZ_DIR/fuzz_targets/action_proposal.rs" ]] || tooling_fail "missing fuzz target action_proposal.rs"
[[ -f "$FUZZ_DIR/fuzz_targets/policy_toml.rs" ]] || tooling_fail "missing fuzz target policy_toml.rs"
[[ -n "$HOST_TRIPLE" ]] || tooling_fail "cannot determine rustc host triple"

{
  echo "captured_utc: $STARTED_UTC"
  echo "os: $(grep -E '^PRETTY_NAME=' /etc/os-release 2>/dev/null | cut -d= -f2- | tr -d '"')"
  echo "kernel: $(uname -srmo 2>/dev/null)"
  echo "cpus: $(nproc 2>/dev/null)"
  echo "memory: $(free -h 2>/dev/null | awk '/^Mem:/{print $2}')"
  echo "host_triple: $HOST_TRIPLE"
  echo "user: $(id -un) (uid $(id -u))"
  echo "rustc (+$TOOLCHAIN): $(rustc +"$TOOLCHAIN" --version 2>&1)"
  echo "cargo (+$TOOLCHAIN): $(cargo +"$TOOLCHAIN" --version 2>&1)"
  echo "rustup: $(rustup --version 2>&1 | head -1)"
  echo "cargo-fuzz: $(cargo-fuzz --version 2>&1 | head -1)"
  echo "toolchain_pin: $TOOLCHAIN"
  echo "cargo_fuzz_pin: $CARGO_FUZZ_PIN"
} >"$EVIDENCE_DIR/tooling.log" 2>&1
say "tooling ok: $(grep -E '^(rustc|cargo-fuzz)' "$EVIDENCE_DIR/tooling.log" | tr '\n' ' ')"

# --- guard: repo must be unchanged by the harness ------------------------------
REPO_SNAPSHOT_BEFORE="$(repo_tree_snapshot)"
[[ -n "$REPO_SNAPSHOT_BEFORE" ]] || tooling_fail "cannot snapshot $FUZZ_DIR for repo write guard"

# --- build (committed targets, unmodified) ------------------------------------
say "--- build: cargo +$TOOLCHAIN fuzz build ---"
( cd "$FUZZ_DIR" && cargo +"$TOOLCHAIN" fuzz build ) >"$EVIDENCE_DIR/build.log" 2>&1
build_rc=$?
if [[ $build_rc -ne 0 ]]; then
  tail -20 "$EVIDENCE_DIR/build.log" | tee -a "$SUMMARY_LOG" >&2
  tooling_fail "cargo fuzz build failed (rc=$build_rc); full log: $EVIDENCE_DIR/build.log"
fi
say "build ok (rc=0, log: evidence/build.log)"
grep -cE '^warning' "$EVIDENCE_DIR/build.log" >/dev/null 2>&1
warnings="$(grep -E '^warning' "$EVIDENCE_DIR/build.log" | wc -l | tr -d ' ')"
say "build warnings: $warnings"

TARGETS_LIST="$( cd "$FUZZ_DIR" && cargo +"$TOOLCHAIN" fuzz list 2>/dev/null )" || tooling_fail "cargo fuzz list failed"
say "targets from cargo fuzz list: $(echo "$TARGETS_LIST" | tr '\n' ' ')"
say "cargo fuzz list changed repo: $( [[ "$(repo_tree_snapshot)" == "$REPO_SNAPSHOT_BEFORE" ]] && echo no || echo YES )"

BIN_DIR="$CARGO_TARGET_DIR/$HOST_TRIPLE/release"
for t in $TARGETS_LIST; do
  [[ -x "$BIN_DIR/$t" ]] || tooling_fail "expected fuzz binary not found: $BIN_DIR/$t"
done

# --- plan validation ----------------------------------------------------------
read -r -a PLAN_ITEMS <<<"$PLAN"
[[ ${#PLAN_ITEMS[@]} -gt 0 ]] || tooling_fail "empty fuzz plan"
for item in "${PLAN_ITEMS[@]}"; do
  [[ "$item" =~ ^([a-z_][a-z0-9_]*)=([0-9]{1,5})$ ]] || tooling_fail "bad plan item '$item' (expected target=seconds)"
  t="${BASH_REMATCH[1]}"; secs="${BASH_REMATCH[2]}"
  echo "$TARGETS_LIST" | grep -qx "$t" || tooling_fail "plan target '$t' is not a committed cargo-fuzz target"
  (( secs >= 1 && secs <= 3600 )) || tooling_fail "plan seconds $secs out of bounds [1,3600]"
done

# --- runs ---------------------------------------------------------------------
say "--- runs ---"
seq=0
crashes=0
entries=()
run_plan=("${PLAN_ITEMS[@]}")
for item in "${run_plan[@]}"; do
  [[ "$item" =~ ^([a-z_][a-z0-9_]*)=([0-9]{1,5})$ ]] || tooling_fail "bad plan item '$item'"
  target="${BASH_REMATCH[1]}"; secs="${BASH_REMATCH[2]}"
  seq=$((seq + 1))
  case "$target" in
    action_proposal) max_len="$MAX_LEN_ACTION_PROPOSAL" ;;
    policy_toml)     max_len="$MAX_LEN_POLICY_TOML" ;;
    *)               max_len="$MAX_LEN_DEFAULT" ;;
  esac
  corpus="$WORK/corpus/$target"
  artifacts="$WORK/artifacts/$target/run$seq-${secs}s"
  mkdir -p "$corpus" "$artifacts"
  if [[ -d "$FUZZ_DIR/corpus/$target" ]]; then
    cp -n "$FUZZ_DIR"/corpus/"$target"/* "$corpus"/ 2>/dev/null || true
  fi
  log="$EVIDENCE_DIR/run-$seq-$target-${secs}s.log"
  bin="$BIN_DIR/$target"
  say "[$seq] target=$target seconds=$secs max_len=$max_len corpus=$corpus artifact_prefix=$artifacts/"
  {
    echo "CMD: ASAN_OPTIONS=detect_odr_violation=0:allocator_may_return_null=1 $bin $corpus -max_total_time=$secs -timeout=10 -rss_limit_mb=2048 -max_len=$max_len -use_value_profile=1 -print_final_stats=1 -artifact_prefix=$artifacts/"
    echo "START_UTC: $(date -u +%Y-%m-%dT%H:%M:%SZ)"
  } >"$log"
  ASAN_OPTIONS="detect_odr_violation=0:allocator_may_return_null=1" \
    "$bin" "$corpus" \
    -max_total_time="$secs" -timeout=10 -rss_limit_mb=2048 -max_len="$max_len" \
    -use_value_profile=1 -print_final_stats=1 -artifact_prefix="$artifacts/" \
    >>"$log" 2>&1
  rc=$?
  echo "EXIT_CODE: $rc" >>"$log"
  echo "END_UTC: $(date -u +%Y-%m-%dT%H:%M:%SZ)" >>"$log"

  execs="$(grep -oE 'number_of_executed_units: *[0-9]+' "$log" | tail -1 | grep -oE '[0-9]+$' || true)"
  eps="$(grep -oE 'average_exec_per_sec: *[0-9]+' "$log" | tail -1 | grep -oE '[0-9]+$' || true)"
  rss="$(grep -oE 'peak_rss_mb: *[0-9]+' "$log" | tail -1 | grep -oE '[0-9]+$' || true)"
  newunits="$(grep -oE 'new_units_added: *[0-9]+' "$log" | tail -1 | grep -oE '[0-9]+$' || true)"
  cov="$(grep -oE 'cov: [0-9]+' "$log" | tail -1 | grep -oE '[0-9]+$' || true)"
  ft="$(grep -oE 'ft: [0-9]+' "$log" | tail -1 | grep -oE '[0-9]+$' || true)"
  done_line="$(grep -E '^Done [0-9]+ runs in ' "$log" | tail -1 || true)"
  result="clean_bounded_run"
  if [[ $rc -ne 0 ]]; then
    result="CRASH_OR_RUN_ERROR"
    crashes=$((crashes + 1))
    mkdir -p "$CRASH_DIR/$target"
    shopt -s nullglob
    newarts=("$artifacts"/*)
    shopt -u nullglob
    for a in "${newarts[@]}"; do
      cp -f "$a" "$CRASH_DIR/$target/" 2>/dev/null || true
    done
    say "[$seq] RESULT=FAIL rc=$rc (libFuzzer error/crash; artifact dir $artifacts)"
  else
    say "[$seq] RESULT=PASS rc=0 executions=${execs:-n/a} exec_per_sec=${eps:-n/a} cov=${cov:-n/a} ft=${ft:-n/a} peak_rss_mb=${rss:-n/a} new_units=${newunits:-n/a} (${done_line:-no Done line})"
  fi
  entries+=("$(printf '{"sequence": %d, "target": "%s", "seconds": %d, "max_len": %d, "exit_code": %d, "result": "%s", "executions": %s, "exec_per_sec": %s, "peak_rss_mb": %s, "new_units_added": %s, "coverage_edges": %s, "coverage_features": %s, "log": "evidence/%s"}' \
    "$seq" "$target" "$secs" "$max_len" "$rc" "$result" "${execs:-null}" "${eps:-null}" "${rss:-null}" "${newunits:-null}" "${cov:-null}" "${ft:-null}" "$(basename "$log")")")
done

# --- guard: repo write check --------------------------------------------------
REPO_SNAPSHOT_AFTER="$(repo_tree_snapshot)"
if [[ "$REPO_SNAPSHOT_AFTER" == "$REPO_SNAPSHOT_BEFORE" ]]; then
  say "repo write guard: UNCHANGED (fuzz/ sources, corpus and lock files not modified)"
  repo_guard="unchanged"
else
  say "repo write guard: FAIL (fuzz/ changed during harness run; see diff below)"
  diff <(printf '%s\n' "$REPO_SNAPSHOT_BEFORE") <(printf '%s\n' "$REPO_SNAPSHOT_AFTER") | tee -a "$SUMMARY_LOG" || true
  repo_guard="CHANGED"
fi

# --- leftover process check ---------------------------------------------------
leftovers="$(pgrep -af "$BIN_DIR/" 2>/dev/null || true)"
if [[ -n "$leftovers" ]]; then
  say "leftover fuzz processes: PRESENT"
  say "$leftovers"
else
  say "leftover fuzz processes: none"
fi

# --- summary ------------------------------------------------------------------
finished_utc="$(date -u +%Y-%m-%dT%H:%M:%SZ)"
if [[ $crashes -eq 0 && "$repo_guard" == "unchanged" ]]; then
  status="PASS"; result="clean_bounded_run"; exit_code=0
elif [[ $crashes -gt 0 ]]; then
  status="FINDING"; result="crash_or_timeout_found"; exit_code=1
else
  status="TOOLING_FAILURE"; result="repo_write_guard_tripped"; exit_code=2
fi
os_name="$(grep -E '^PRETTY_NAME=' /etc/os-release 2>/dev/null | cut -d= -f2- | tr -d '"')"
rustc_ver="$(rustc +"$TOOLCHAIN" --version 2>&1)"
{
  printf '{\n'
  printf '  "report": "fuzzing",\n'
  printf '  "generated_utc": "%s",\n' "$finished_utc"
  printf '  "subagent": "fuzz-wsl",\n'
  printf '  "status": "%s",\n' "$result"
  printf '  "exit_code": %d,\n' "$exit_code"
  printf '  "environment": {"os": "%s", "kernel": "%s", "host_triple": "%s", "virtualized": "WSL2 (not bare metal)", "cpus": %s, "memory": "%s", "user": "%s"},\n' \
    "$os_name" "$(uname -srmo)" "$HOST_TRIPLE" "$(nproc)" "$(free -h | awk '/^Mem:/{print $2}')" "$(id -un)"
  printf '  "tooling": {"toolchain_pin": "%s", "rustc": "%s", "cargo_fuzz_pin": "%s", "sanitizer": "address", "build_flags": "cargo fuzz build (release + ASan + sancov)"},\n' \
    "$TOOLCHAIN" "$rustc_ver" "$CARGO_FUZZ_PIN"
  printf '  "plan": "%s",\n' "$PLAN"
  printf '  "repo_write_guard": "%s",\n' "$repo_guard"
  printf '  "runs": [\n    %s\n  ]\n' "$(IFS=$',\n    '; echo "${entries[*]}")"
  printf '}\n'
} >"$SUMMARY_JSON"

say ""
say "=== SUMMARY ==="
say "runs:      ${#entries[@]}"
say "crashes:   $crashes"
say "status:    $status ($result)"
say "evidence:  $EVIDENCE_DIR"
say "finished:  $finished_utc"
say "RESULT: $result"
exit "$exit_code"
