#!/usr/bin/env bash
# Capture the exact pins and facts used by the GPU-isolation gate.
set -uo pipefail
IMGREF=docker.io/library/ubuntu:24.04
PIN=docker.io/library/ubuntu@sha256:168a88cc61bdd95c8f871e3903d4e0a525e340c2b28a70dadd6d1503ecc7c391

echo "=== podman CDI support flags ==="
podman run --help 2>&1 | grep -i -E 'cdi|device' || true
podman --version

echo "=== ubuntu image pin ==="
podman image inspect "$PIN" --format '{{.Id}} size={{.Size}} created={{.Created}} digest={{.Digest}}'
podman image inspect "$PIN" --format '{{range .RepoDigests}}{{.}}{{"\n"}}{{end}}' 2>&1 || true

echo "=== seccomp profile ==="
ls -l /usr/share/containers/seccomp.json "$HOME/axiom-wsl/seccomp.json" 2>&1
sha256sum /usr/share/containers/seccomp.json "$HOME/axiom-wsl/seccomp.json" 2>&1

echo "=== llama/cudart pins ==="
sha256sum "$HOME"/axiom-gpu/dl/*.tar.gz
sha256sum "$HOME/axiom-gpu/llama/llama-b13171/llama-cli" "$HOME/axiom-gpu/llama/llama-b13171/libggml-cuda.so"
ls "$HOME/axiom-gpu/cudart/cudart-llama-b13171-bin-ubuntu-cuda-12.8-x64/"

echo "=== model pin ==="
sha256sum "$HOME/axiom-gpu/models/Qwen3-4B-Q4_K_M.gguf"
stat -c '%s bytes' "$HOME/axiom-gpu/models/Qwen3-4B-Q4_K_M.gguf"

echo "=== cdi spec pins ==="
sha256sum "$HOME"/axiom-gpu/cdi/*.yaml 2>&1
sha256sum /etc/cdi/nvidia.yaml /var/run/cdi/nvidia.yaml 2>&1
grep -E '^(cdiVersion|kind):' /etc/cdi/nvidia.yaml
grep -c 'hostPath:' /etc/cdi/nvidia.yaml

echo "=== nvidia container toolkit versions ==="
nvidia-ctk --version 2>&1
nvidia-container-cli --version 2>&1 || true
dpkg -l 2>/dev/null | grep -E 'nvidia-container|libnvidia-container' | awk '{print $2, $3}'

echo "=== host gpu/libgomp facts ==="
nvidia-smi --query-gpu=name,uuid,driver_version,memory.total --format=csv,noheader 2>&1
ls -l /usr/lib/x86_64-linux-gnu/libgomp.so.1* 2>&1
sha256sum /usr/lib/x86_64-linux-gnu/libgomp.so.1.0.0 2>&1
dpkg -l 2>/dev/null | grep -E '^ii  libgomp1' | awk '{print $2, $3}'

echo "=== cgroup controllers ==="
cat /sys/fs/cgroup/user.slice/user-$(id -u).slice/cgroup.controllers 2>&1
cat /sys/fs/cgroup/cgroup.controllers 2>&1
readlink -f /usr/lib/x86_64-linux-gnu/libgomp.so.1 2>&1
