#!/usr/bin/env bash
# Syntax-check every shell script in the GPU-isolation harness.
set -uo pipefail
cd "$(dirname "$0")"
rc=0
for f in ./*.sh ./exploration/*.sh; do
  if bash -n "$f" 2>/tmp/syn.err; then
    echo "syntax OK: $f"
  else
    echo "SYNTAX FAIL: $f"
    cat /tmp/syn.err
    rc=1
  fi
done
echo "syntax_check_rc=$rc"
exit "$rc"
