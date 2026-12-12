#!/usr/bin/env bash
# Probe 8: run the pinned llama.cpp CUDA binary + pinned model with GPU offload
# inside a rootless, CDI-exposed, read-only, network-none, cap-free container.
set -uo pipefail
IMG=docker.io/library/ubuntu@sha256:168a88cc61bdd95c8f871e3903d4e0a525e340c2b28a70dadd6d1503ecc7c391
L="$HOME/axiom-gpu/llama/llama-b13171"
C="$HOME/axiom-gpu/cudart/cudart-llama-b13171-bin-ubuntu-cuda-12.8-x64"
M="$HOME/axiom-gpu/models/Qwen3-4B-Q4_K_M.gguf"

echo '=== base image lib inventory ==='
podman run --rm "$IMG" sh -c 'for f in libssl.so.3 libcrypto.so.3 libgomp.so.1 libstdc++.so.6 libgcc_s.so.1; do ls -l /lib/x86_64-linux-gnu/$f 2>&1; done' 2>&1

echo '=== inference with strict isolation ==='
podman run --rm --device nvidia.com/gpu=all \
  --mount type=bind,src="$L",dst=/opt/llama,ro \
  --mount type=bind,src="$C",dst=/opt/cudart,ro \
  --mount type=bind,src="$M",dst=/models/model.gguf,ro \
  --mount type=bind,src=/usr/lib/wsl/lib,dst=/usr/lib/wsl/lib,ro \
  --mount type=bind,src=/usr/lib/wsl/drivers,dst=/usr/lib/wsl/drivers,ro \
  --mount type=bind,src=/usr/lib/x86_64-linux-gnu/libgomp.so.1,dst=/lib/x86_64-linux-gnu/libgomp.so.1,ro \
  --mount type=bind,src=/usr/lib/x86_64-linux-gnu/libssl.so.3,dst=/lib/x86_64-linux-gnu/libssl.so.3,ro \
  --mount type=bind,src=/usr/lib/x86_64-linux-gnu/libcrypto.so.3,dst=/lib/x86_64-linux-gnu/libcrypto.so.3,ro \
  --read-only --network none --cap-drop ALL \
  --security-opt no-new-privileges \
  --pids-limit 63 --memory 8589934592 --memory-swap 8589934592 \
  --user 65534:65534 \
  --tmpfs /tmp:rw,noexec,nosuid,nodev,size=64m \
  --env LD_LIBRARY_PATH=/opt/cudart:/opt/llama:/usr/lib/wsl/lib \
  --env HOME=/tmp \
  "$IMG" sh -c 'id -u; /opt/llama/llama-cli -m /models/model.gguf -ngl 99 -c 1024 -t 8 -n 32 -p "The capital of France is" --no-display-prompt -lv 4 2>/tmp/llama.log >/tmp/llama.out; echo "LLAMA_RC=$?"; echo "=== stderr (CUDA lines) ==="; grep -E "build|device_info|using device|offload|buffer size|CUDA|n_gpu_layers" /tmp/llama.log | head -25; echo "=== stdout tail ==="; tail -12 /tmp/llama.out' 2>&1
echo "[exit=$?]"
