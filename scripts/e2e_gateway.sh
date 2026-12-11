#!/usr/bin/env bash
# ---------------------------------------------------------------------------
# AXIOM end-to-end gateway test (Linux/WSL2 reference host).
#
# Mirrors scripts/e2e_gateway.ps1: real `axiom serve`, admin-plane token issuance,
# Python SDK E2E (chat/session/action/receipt/audit/stop), CLI status/stop,
# secret-log check, clean shutdown. Exit 3 = BLOCKED (missing release binary or
# python); exit 1 = FAIL; exit 0 = PASS.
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
  echo "BLOCKED: release binary not built at $EXE (run cargo build --workspace --release --locked)"
  exit 3
fi

mkdir -p "$ROOT/.tmp"
WORK="$(mktemp -d "$ROOT/.tmp/e2e-gw-XXXXXX")"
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
TOKEN_FILE="$WORK/.axiom/api.token"
ADMIN_TOKEN_FILE="$WORK/.axiom/admin.token"
POLICY="$ROOT/policies/lab.toml"
FIXTURES="$ROOT/fixtures/documents"

"$EXE" --json init --config "$CONFIG" --fixtures-dir "$FIXTURES" --policy "$POLICY" \
  --public-bind 127.0.0.1:0 --admin-bind 127.0.0.1:0 --force >/dev/null
export PYTHONPATH="$ROOT/sdk/python"
"$EXE" serve --config "$CONFIG" --ready-file "$READY" >"$WORK/server.out.log" 2>"$WORK/server.err.log" &
SERVER_PID=$!

for _ in $(seq 1 150); do
  [[ -f "$READY" ]] && break
  if ! kill -0 "$SERVER_PID" >/dev/null 2>&1; then
    echo "FAIL: axiom serve exited early: $(tail -c 800 "$WORK/server.err.log" 2>/dev/null)"
    exit 1
  fi
  sleep 0.2
done
if [[ ! -f "$READY" ]]; then
  echo "FAIL: timeout waiting for gateway ready file"
  exit 1
fi

PUBLIC_URL="$("$PYTHON" -c 'import json,sys; print(json.load(open(sys.argv[1]))["public_url"])' "$READY")"
ADMIN_URL="$("$PYTHON" -c 'import json,sys; print(json.load(open(sys.argv[1]))["admin_url"])' "$READY")"
echo "gateway ready: public=$PUBLIC_URL admin=$ADMIN_URL"

"$PYTHON" -c 'import urllib.request,sys; print(urllib.request.urlopen(sys.argv[1]+"/healthz", timeout=5).status)' "$PUBLIC_URL" >/dev/null

TOKEN="$("$EXE" --json token issue --tenant acme --principal alice --scope chat --scope actions --scope audit \
  --admin-url "$ADMIN_URL" --admin-token-file "$ADMIN_TOKEN_FILE" \
  | "$PYTHON" -c 'import json,sys; print(json.load(sys.stdin)["token"])')"
if [[ ${#TOKEN} -ne 64 ]]; then
  echo "FAIL: issued token has unexpected shape"
  exit 1
fi
printf '%s\n' "$TOKEN" > "$TOKEN_FILE"

"$PYTHON" "$ROOT/scripts/e2e_gateway.py" --public-url "$PUBLIC_URL" --admin-url "$ADMIN_URL" --api-token-file "$TOKEN_FILE"

"$EXE" --json status --admin-url "$ADMIN_URL" --admin-token-file "$ADMIN_TOKEN_FILE" --public-url "$PUBLIC_URL" > "$WORK/status.json"
"$PYTHON" -c 'import json,sys; data=json.load(open(sys.argv[1])); assert data["admin"]["broker"]["policy_version"], "missing policy version"' "$WORK/status.json"

"$EXE" --json stop --yes --admin-url "$ADMIN_URL" --admin-token-file "$ADMIN_TOKEN_FILE" > "$WORK/stop.json"
"$PYTHON" -c 'import json,sys; data=json.load(open(sys.argv[1])); assert data["shutdown"]=="acknowledged", data' "$WORK/stop.json"

ADMIN_TOKEN="$(tr -d '\n' < "$ADMIN_TOKEN_FILE")"
if "$PYTHON" - "$WORK/server.out.log" "$WORK/server.err.log" "$TOKEN" "$ADMIN_TOKEN" <<'PY'
import sys
logs = ""
for path in sys.argv[1:3]:
    try:
        logs += open(path, encoding="utf-8", errors="replace").read()
    except OSError:
        pass
for token in sys.argv[3:5]:
    if token and token in logs:
        raise SystemExit(1)
raise SystemExit(0)
PY
then
  echo "no bearer token in server logs"
else
  echo "FAIL: bearer token found in server logs"
  exit 1
fi

kill -9 "$SERVER_PID" >/dev/null 2>&1 || true
wait "$SERVER_PID" 2>/dev/null || true
SERVER_PID=""

echo '{"status":"PASS","checks":["init","serve-ready","healthz","token-issued","python-sdk-e2e","cli-status","cli-emergency-stop","no-token-in-logs","shutdown"]}'
exit 0
