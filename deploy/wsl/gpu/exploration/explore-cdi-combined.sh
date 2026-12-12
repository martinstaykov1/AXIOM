#!/usr/bin/env bash
# Probe 7: CDI device injection (--device nvidia.com/gpu=all) combined with
# explicit read-only WSL driver-library mounts, under the strict isolation
# contract and read-only rootfs. This works around the fact that the WSL CDI
# spec's create-symlinks hook cannot write into a read-only rootfs.
set -uo pipefail
IMG=docker.io/library/ubuntu@sha256:168a88cc61bdd95c8f871e3903d4e0a525e340c2b28a70dadd6d1503ecc7c391

echo '=== D1: CDI + explicit wsl dirs + full isolation + nvidia-smi ==='
podman run --rm --device nvidia.com/gpu=all \
  --mount type=bind,src=/usr/lib/wsl/lib,dst=/usr/lib/wsl/lib,ro \
  --mount type=bind,src=/usr/lib/wsl/drivers,dst=/usr/lib/wsl/drivers,ro \
  --read-only --network none --cap-drop ALL \
  --security-opt no-new-privileges \
  --pids-limit 63 --memory 4294967296 --memory-swap 4294967296 \
  --user 65534:65534 \
  --tmpfs /tmp:rw,noexec,nosuid,nodev,size=64m \
  --env LD_LIBRARY_PATH=/usr/lib/wsl/lib \
  "$IMG" sh -c 'id -u; /usr/lib/wsl/lib/nvidia-smi -L 2>&1' 2>&1
echo "[exit=$?]"

echo '=== D2: same + llama.cpp inference setup dry run (GPU device enumeration) ==='
podman run --rm --device nvidia.com/gpu=all \
  --mount type=bind,src=/usr/lib/wsl/lib,dst=/usr/lib/wsl/lib,ro \
  --mount type=bind,src=/usr/lib/wsl/drivers,dst=/usr/lib/wsl/drivers,ro \
  --mount type=bind,src=/home/axiom/axiom-gpu/llama/llama-b13171,dst=/opt/llama,ro \
  --mount type=bind,src=/home/axiom/axiom-gpu/cudart/cudart-llama-b13171-bin-ubuntu-cuda-12.8-x64,dst=/opt/cudart,ro \
  --mount type=bind,src=/home/axiom/axiom-gpu/models/Qwen3-4B-Q4_K_M.gguf,dst=/models/model.gguf,ro \
  --read-only --network none --cap-drop ALL \
  --security-opt no-new-privileges \
  --pids-limit 63 --memory 8589934592 --memory-swap 8589934592 \
  --user 65534:65534 \
  --tmpfs /tmp:rw,noexec,nosuid,nodev,size=64m \
  --env LD_LIBRARY_PATH=/opt/cudart:/opt/llama:/usr/lib/wsl/lib \
  --env HOME=/tmp \
  "$IMG" sh -c 'LD_LIBRARY_PATH=/opt/cudart:/opt/llama:/usr/lib/wsl/lib /opt/llama/llama-cli -m /models/model.gguf -ngl 99 -c 1024 -n 8 -t 8 -p "The capital of France is" --no-display-prompt --no-warmup -lv 3 2>&1 | grep -E "build|device|CUDA|offload|buffer|tokens per second|error" | head -25' 2>&1
echo "[exit=$?]"
