#!/usr/bin/env bash
# Run the AXIOM TLC smoke test with the repository-local toolchain (Linux/macOS/WSL).
#
# Model-checks formal/smoke/Smoke.tla with TLC from .tools/tla2tools.jar and
# writes the full TLC output to formal/smoke/last_run.txt.
#
# Java is taken from the bundled JDK under .tools/ (installed by
# scripts/setup_formal.sh).  If and only if .tools/ does not exist at all, the
# script falls back to a system `java` and says so.  It never downloads
# anything.
#
# Exits 0 only when TLC exits 0 and its output contains
# "Model checking completed" and "No error has been found".
#
# Windows PowerShell hosts use formal/smoke/run_smoke.ps1 instead.
# WSL reports Linux and uses this script.
#
# Verification status: this script was syntax-checked with Git Bash but not
# executed on Linux/macOS by the repository owner's verification host (Windows
# only). See formal/README.md.
set -euo pipefail

SCRIPT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd -P)"
REPO_ROOT="$(cd -- "$SCRIPT_DIR/../.." && pwd -P)"
TOOLS_DIR="$REPO_ROOT/.tools"
JAR_PATH="$TOOLS_DIR/tla2tools.jar"
TMP_DIR="$TOOLS_DIR/tmp"
META_DIR="$TMP_DIR/tlc-smoke"
LOG_PATH="$SCRIPT_DIR/last_run.txt"
CONFIG_NAME='Smoke.cfg'
MODULE_NAME='Smoke.tla'

die() {
    printf '\nSMOKE TEST FAILED: %s\n' "$1" >&2
    exit 1
}

case "$(uname -s)" in
    MINGW*|MSYS*|CYGWIN*)
        die "Windows detected ($(uname -s)). Use: pwsh -File formal/smoke/run_smoke.ps1" ;;
esac

# --- Locate Java ------------------------------------------------------------
JAVA_BIN=""
JAVA_SOURCE=""
if [ -d "$TOOLS_DIR" ]; then
    shopt -s nullglob
    candidates=("$TOOLS_DIR"/jdk-*/bin/java "$TOOLS_DIR"/jdk-*/Contents/Home/bin/java)
    shopt -u nullglob
    if [ "${#candidates[@]}" -gt 0 ]; then
        for candidate in "${candidates[@]}"; do
            if [ -x "$candidate" ]; then
                JAVA_BIN="$candidate"
            fi
        done
    fi
    if [ -n "$JAVA_BIN" ]; then
        JAVA_SOURCE='bundled .tools JDK (installed by scripts/setup_formal.sh)'
    fi
else
    if command -v java >/dev/null 2>&1; then
        JAVA_BIN="$(command -v java)"
        JAVA_SOURCE='system Java fallback (no .tools/ directory found)'
    fi
fi
if [ -z "$JAVA_BIN" ]; then
    die "No Java runtime found. .tools/ exists but contains no bundled JDK. Run: bash scripts/setup_formal.sh"
fi
if [ ! -f "$JAR_PATH" ]; then
    die "tla2tools.jar not found at $JAR_PATH. Run: bash scripts/setup_formal.sh"
fi

JAVA_VERSION_LINE="$("$JAVA_BIN" -version 2>&1 | head -n 1 || true)"

echo "AXIOM TLC smoke test (formal/smoke)"
echo "  java:      $JAVA_BIN"
echo "             $JAVA_VERSION_LINE"
echo "             source: $JAVA_SOURCE"
echo "  tla2tools: $JAR_PATH"
echo "  spec:      $SCRIPT_DIR/$MODULE_NAME"
echo "  scratch:   $TMP_DIR (git-ignored; keeps TLC metadata out of formal/smoke)"
echo

# --- Scratch directories ----------------------------------------------------
# TLC extracts the TLA+ standard modules into java.io.tmpdir and writes its
# state-queue / fingerprint metadata into -metadir.  Both are redirected into
# the git-ignored .tools/tmp tree to keep runtime files inside the repo.
mkdir -p -- "$TMP_DIR"
rm -rf -- "$META_DIR"
mkdir -p -- "$META_DIR"

# --- Run TLC ----------------------------------------------------------------
# -XX:+UseParallelGC is TLC's recommended JVM garbage collector.
# A fixed -seed makes the startup banner reproducible; this smoke spec does not
# use randomized values, so model-checking results are unaffected.
START_EPOCH="$(date +%s)"
set +e
( cd -- "$SCRIPT_DIR" && exec "$JAVA_BIN" -XX:+UseParallelGC "-Djava.io.tmpdir=$TMP_DIR" \
    -cp "$JAR_PATH" tlc2.TLC -workers 1 -seed 12345 -metadir "$META_DIR" \
    -config "$CONFIG_NAME" "$MODULE_NAME" ) 2>&1 | tee "$LOG_PATH"
EXIT_CODE=${PIPESTATUS[0]}
set -e
END_EPOCH="$(date +%s)"
WALL_SECONDS=$((END_EPOCH - START_EPOCH))

echo
echo "TLC output written to $LOG_PATH"

# --- Verdict ----------------------------------------------------------------
TLC_VERSION_LINE="$(grep -m 1 '^TLC2 Version' "$LOG_PATH" || true)"
STATES_LINE="$(grep -m 1 -E '[0-9]+ states generated, [0-9]+ distinct states found' "$LOG_PATH" || true)"
TLC_TIME_LINE="$(grep -m 1 'Finished in' "$LOG_PATH" || true)"

if [ "$EXIT_CODE" -eq 0 ] \
    && grep -q 'Model checking completed' "$LOG_PATH" \
    && grep -q 'No error has been found' "$LOG_PATH"; then
    echo
    echo 'SMOKE TEST PASSED'
    [ -n "$TLC_VERSION_LINE" ] && echo "  $TLC_VERSION_LINE"
    [ -n "$STATES_LINE" ] && echo "  $STATES_LINE"
    [ -n "$TLC_TIME_LINE" ] && echo "  $TLC_TIME_LINE"
    echo "  wall time: ${WALL_SECONDS} s"
    exit 0
fi

echo
echo "SMOKE TEST FAILED (TLC exit code: $EXIT_CODE)" >&2
echo "  expected 'Model checking completed' and 'No error has been found' in $LOG_PATH" >&2
[ -n "$TLC_VERSION_LINE" ] && echo "  $TLC_VERSION_LINE" >&2
[ -n "$STATES_LINE" ] && echo "  $STATES_LINE" >&2
exit 1
