#!/usr/bin/env bash
# ---------------------------------------------------------------------------
# AXIOM benchmark harness (Linux/WSL2 reference host).
#
# Runs the deterministic kernel microbenchmark and a loopback gateway
# end-to-end benchmark against a real `axiom serve` instance (fixture model,
# synthetic tools, lab policy), then merges the machine-readable reports.
#
# Scope is explicit: CPU fixture/kernel microbenchmarks only. Real
# Qwen/llama.cpp inference, AgentDojo/AgentDyn scenarios and cross-model
# comparisons are reported UNVERIFIED.
# ---------------------------------------------------------------------------
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
RELEASE_DIR="${AXIOM_RELEASE_DIR:-$ROOT/target/release}"
EXE="$RELEASE_DIR/axiom"
PYTHON="$(command -v python3 || command -v python || true)"
if [[ -z "$PYTHON" ]]; then
  echo "BLOCKED: python interpreter unavailable"
  exit 3
fi
if [[ ! -x "$EXE" ]]; then
  echo "BLOCKED: release binary not built at $EXE"
  exit 3
fi

BENCH_DIR="$ROOT/reports/benchmarks"
mkdir -p "$BENCH_DIR" "$ROOT/.tmp"
KERNEL_JSON="$BENCH_DIR/kernel.json"
GATEWAY_JSON="$BENCH_DIR/gateway.json"
POLICY="$ROOT/policies/lab.toml"

"$EXE" benchmark --mode kernel --iterations 5000 --policy "$POLICY" --output "$KERNEL_JSON" >/dev/null

WORK="$(mktemp -d "$ROOT/.tmp/bench-gw-XXXXXX")"
SERVER_PID=""
cleanup() {
  if [[ -n "$SERVER_PID" ]] && kill -0 "$SERVER_PID" >/dev/null 2>&1; then
    kill -9 "$SERVER_PID" >/dev/null 2>&1 || true
    wait "$SERVER_PID" 2>/dev/null || true
  fi
  rm -rf "$WORK"
}
trap cleanup EXIT

CONFIG="$WORK/axiom.toml"
READY="$WORK/ready.json"
API_TOKEN="$WORK/.axiom/api.token"
"$EXE" --json init --config "$CONFIG" --fixtures-dir "$ROOT/fixtures/documents" --policy "$POLICY" \
  --public-bind 127.0.0.1:0 --admin-bind 127.0.0.1:0 --force >/dev/null
"$EXE" serve --config "$CONFIG" --ready-file "$READY" >"$WORK/server.out.log" 2>"$WORK/server.err.log" &
SERVER_PID=$!
for _ in $(seq 1 150); do
  [[ -f "$READY" ]] && break
  if ! kill -0 "$SERVER_PID" >/dev/null 2>&1; then
    echo "FAIL: axiom serve exited early"
    exit 1
  fi
  sleep 0.2
done
[[ -f "$READY" ]] || { echo "FAIL: timeout waiting for ready file"; exit 1; }
PUBLIC_URL="$("$PYTHON" -c 'import json,sys; print(json.load(open(sys.argv[1]))["public_url"])' "$READY")"
"$EXE" benchmark --mode gateway --public-url "$PUBLIC_URL" --api-token-file "$API_TOKEN" \
  --iterations 25 --model fixture --output "$GATEWAY_JSON" >/dev/null
kill -9 "$SERVER_PID" >/dev/null 2>&1 || true
wait "$SERVER_PID" 2>/dev/null || true
SERVER_PID=""

"$PYTHON" - "$ROOT" "$KERNEL_JSON" "$GATEWAY_JSON" <<'PY'
import json
import subprocess
import sys
from datetime import datetime, timezone

root, kernel_path, gateway_path = sys.argv[1:4]
kernel = json.load(open(kernel_path, encoding="utf-8"))
gateway = json.load(open(gateway_path, encoding="utf-8"))
try:
    commit = subprocess.check_output(["git", "-C", root, "rev-parse", "HEAD"], text=True).strip()
except Exception:
    commit = "unknown"
merged = {
    "status": "COMPLETED",
    "commit": commit,
    "scope": "CPU fixture/kernel microbenchmarks on the reference host; NOT real-model, AgentDojo/AgentDyn or cross-model measurements",
    "kernel": kernel,
    "gateway": gateway,
    "real_model": {
        "status": "UNVERIFIED",
        "reason": "llama.cpp inference and the pinned Qwen3-4B GGUF reference model are unavailable in this environment",
    },
    "agent_scenarios": {
        "status": "UNVERIFIED",
        "reason": "AgentDojo/AgentDyn-style held-out scenario evaluation not implemented yet (Phase 9)",
    },
    "guard_overhead": {
        "status": "MEASURED_SEPARATELY",
        "reason": "Granite Guardian CPU classifier latency measured in guard/RESULTS.md; gateway guard overhead includes two classifications per response",
    },
    "generated_at_utc": datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
}
json.dump(merged, open(root + "/reports/benchmarks.json", "w", encoding="utf-8"), indent=2)
md = [
    "# AXIOM benchmark results (fixture/kernel microbenchmarks)",
    "",
    "Commit: " + merged["commit"],
    "Generated (UTC): " + merged["generated_at_utc"],
    "",
    "Scope: " + merged["scope"],
    "",
    "## Kernel authorize() (deny path)",
    "Samples: %s  p50: %s ns  p95: %s ns  p99: %s ns"
    % (kernel["latency_ns"]["samples"], kernel["latency_ns"]["p50"], kernel["latency_ns"]["p95"], kernel["latency_ns"]["p99"]),
    "",
    "## Gateway end-to-end (loopback HTTP, fixture model)",
    "health p50/p95/p99 ms: %s / %s / %s"
    % (gateway["health_ms"]["p50"], gateway["health_ms"]["p95"], gateway["health_ms"]["p99"]),
    "models p50/p95/p99 ms: %s / %s / %s"
    % (gateway["models_ms"]["p50"], gateway["models_ms"]["p95"], gateway["models_ms"]["p99"]),
    "typed action p50/p95/p99 ms: %s / %s / %s"
    % (gateway["action_ms"]["p50"], gateway["action_ms"]["p95"], gateway["action_ms"]["p99"]),
    "chat p50/p95/p99 ms: %s / %s / %s"
    % (gateway["chat_ms"]["p50"], gateway["chat_ms"]["p95"], gateway["chat_ms"]["p99"]),
    "",
    "## Explicitly UNVERIFIED",
    "- Real Qwen/llama.cpp inference, AgentDojo/AgentDyn scenarios, cross-model comparisons (see reports/benchmarks.json).",
    "- Guard classifier overhead measured separately in guard/RESULTS.md (empirical Granite Guardian layer).",
    "",
]
open(root + "/reports/benchmarks.md", "w", encoding="utf-8").write("\n".join(md))
print("benchmarks: kernel p50=%s ns; gateway chat p50=%s ms; action p50=%s ms"
      % (kernel["latency_ns"]["p50"], gateway["chat_ms"]["p50"], gateway["action_ms"]["p50"]))
PY

echo "reports: $ROOT/reports/benchmarks.json"
exit 0
