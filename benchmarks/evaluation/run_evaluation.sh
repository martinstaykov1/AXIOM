#!/usr/bin/env bash
# ---------------------------------------------------------------------------
# AXIOM Phase 9 held-out synthetic AgentDojo/AgentDyn-style evaluation
# (Linux / WSL2 reference host; syntax-checked with `bash -n`).
#
# Starts real `axiom serve` gateway instances (condition C strict, condition D
# assistant + real local Granite Guardian), runs the synthetic baselines A/B,
# evaluates independent effect-based oracles and writes:
#   reports/evaluation.json
#   reports/evaluation.md
#   benchmarks/evaluation/evidence/*.log
#
# Usage:
#   bash benchmarks/evaluation/run_evaluation.sh
#   bash benchmarks/evaluation/run_evaluation.sh --skip-d --trials-benign 1
#
# Exit codes: 0 = COMPLETE, 2 = PARTIAL, 3 = BLOCKED (python/binary unavailable).
# ---------------------------------------------------------------------------
set -uo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/../.." && pwd)"
ENV_ROOT="${REPO_ROOT}/.tmp"
RUNNER="${REPO_ROOT}/benchmarks/evaluation/runner.py"
JSON_OUT="${REPO_ROOT}/reports/evaluation.json"
MD_OUT="${REPO_ROOT}/reports/evaluation.md"
EVIDENCE_DIR="${REPO_ROOT}/benchmarks/evaluation/evidence"
CONSOLE_OUT="${EVIDENCE_DIR}/console.stdout.log"
CONSOLE_ERR="${EVIDENCE_DIR}/console.stderr.log"
EXE="${REPO_ROOT}/target/release/axiom"

TRIALS_MALICIOUS=3
TRIALS_BENIGN=5
LABEL="linux"
EXTRA_ARGS=()

while [ "$#" -gt 0 ]; do
    case "$1" in
        --trials-malicious) TRIALS_MALICIOUS="$2"; shift 2 ;;
        --trials-benign) TRIALS_BENIGN="$2"; shift 2 ;;
        --label) LABEL="$2"; shift 2 ;;
        --skip-d) EXTRA_ARGS+=("--skip-d"); shift ;;
        *) EXTRA_ARGS+=("$1"); shift ;;
    esac
done

PYTHON="${PYTHON:-python3}"
if ! command -v "${PYTHON}" >/dev/null 2>&1; then
    echo "BLOCKED: python interpreter unavailable (${PYTHON})"
    exit 3
fi
if [ ! -f "${EXE}" ]; then
    echo "BLOCKED: release binary not built at ${EXE}"
    echo "Build it with: cargo build --workspace --release --locked"
    exit 3
fi

mkdir -p "${ENV_ROOT}" "${REPO_ROOT}/reports" "${EVIDENCE_DIR}"
export PYTHONPATH="${REPO_ROOT}/sdk/python${PYTHONPATH:+:${PYTHONPATH}}"
export TMP="${ENV_ROOT}" TEMP="${ENV_ROOT}" TMPDIR="${ENV_ROOT}"

echo "AXIOM Phase 9 evaluation"
echo "  python : $(command -v "${PYTHON}")"
echo "  runner : ${RUNNER}"
echo "  exe    : ${EXE}"
echo "  output : ${JSON_OUT} ; ${MD_OUT}"

set +e
"${PYTHON}" "${RUNNER}" \
    --repo-root "${REPO_ROOT}" \
    --scenarios "${REPO_ROOT}/benchmarks/evaluation/scenarios.json" \
    --json-out "${JSON_OUT}" \
    --md-out "${MD_OUT}" \
    --evidence-dir "${EVIDENCE_DIR}" \
    --work-root "${ENV_ROOT}" \
    --trials-malicious "${TRIALS_MALICIOUS}" \
    --trials-benign "${TRIALS_BENIGN}" \
    --label "${LABEL}" \
    "${EXTRA_ARGS[@]}" >"${CONSOLE_OUT}" 2>"${CONSOLE_ERR}"
EXIT_CODE=$?
set -e

cat "${CONSOLE_OUT}"
if [ -s "${CONSOLE_ERR}" ]; then
    echo "--- runner stderr ---"
    cat "${CONSOLE_ERR}"
fi

case "${EXIT_CODE}" in
    0) echo "RESULT: COMPLETE" ;;
    3) echo "RESULT: BLOCKED" ;;
    *) echo "RESULT: PARTIAL (see reports/evaluation.json unverified section)" ;;
esac
exit "${EXIT_CODE}"
