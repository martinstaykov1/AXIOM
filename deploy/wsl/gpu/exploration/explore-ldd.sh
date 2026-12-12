#!/usr/bin/env bash
set -uo pipefail
cd "$HOME/axiom-gpu/llama/llama-b13171"
echo "=== ldd llama-cli ==="
ldd ./llama-cli 2>&1 | head -20
echo "=== not found in llama-cli ==="
ldd ./llama-cli 2>&1 | grep 'not found' || echo none
echo "=== libggml-cuda ==="
ldd ./libggml-cuda.so 2>&1 | grep 'not found' || echo none
echo "=== libgomp on host ==="
ls -l /usr/lib/x86_64-linux-gnu/libgomp.so.1 2>&1
dpkg -l 2>/dev/null | grep -E 'libgomp|libstdc' || true
echo "=== cudart libs deps ==="
for f in "$HOME"/axiom-gpu/cudart/cudart-llama-b13171-bin-ubuntu-cuda-12.8-x64/*.so*; do echo "-- $f"; ldd "$f" 2>&1 | grep 'not found' || echo none; done
