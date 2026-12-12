#!/usr/bin/env bash
# ---------------------------------------------------------------------------
# AXIOM GPU-isolation validation: one-time root setup inside WSL2 Ubuntu 24.04.
#
#   wsl.exe -d Ubuntu-24.04 -u root -- bash deploy/wsl/gpu/setup-gpu.sh
#
# Performs exactly three things (all recorded in the gate's evidence):
#   1. installs the NVIDIA Container Toolkit 1.20.2 from NVIDIA's signed apt
#      repository (needed for `nvidia-ctk cdi generate`);
#   2. generates the WSL2 CDI spec and installs a HOOK-FREE copy as
#      /etc/cdi/nvidia.yaml + /var/run/cdi/nvidia.yaml. The hook-free copy is
#      required because the vendor `nvidia-cdi-hook create-symlinks` hook cannot
#      write into a read-only rootfs; the gate mounts the same WSL driver
#      libraries read-only instead (see README "CDI on WSL2");
#   3. installs libgomp1, the one host user-space library the pinned llama.cpp
#      binaries need that the minimal Ubuntu base image does not ship. The gate
#      bind-mounts it read-only.
#
# No other system configuration is changed. This script is idempotent.
# It runs as root only because apt and /etc/cdi need root.
# ---------------------------------------------------------------------------
set -euo pipefail

echo "=== GPU-isolation root setup start: $(date -u +%Y-%m-%dT%H:%M:%SZ) ==="
echo "--- os/kernel ---"
grep PRETTY_NAME /etc/os-release
uname -srm

export DEBIAN_FRONTEND=noninteractive

# 1. NVIDIA Container Toolkit (official signed repo).
if ! command -v nvidia-ctk >/dev/null 2>&1; then
  apt-get update -y
  apt-get install -y --no-install-recommends curl ca-certificates gnupg
  curl -fsSL https://nvidia.github.io/libnvidia-container/gpgkey -o /tmp/nvidia-gpgkey.asc
  rm -f /usr/share/keyrings/nvidia-container-toolkit-keyring.gpg
  gpg --batch --yes --dearmor -o /usr/share/keyrings/nvidia-container-toolkit-keyring.gpg /tmp/nvidia-gpgkey.asc
  curl -fsSL https://nvidia.github.io/libnvidia-container/stable/deb/nvidia-container-toolkit.list -o /tmp/nct.list
  sed 's#deb https://#deb [signed-by=/usr/share/keyrings/nvidia-container-toolkit-keyring.gpg] https://#g' /tmp/nct.list \
    > /etc/apt/sources.list.d/nvidia-container-toolkit.list
  apt-get update -y
  apt-get install -y nvidia-container-toolkit nvidia-container-toolkit-base \
    libnvidia-container-tools libnvidia-container1
  apt-get clean
fi
echo "--- nvidia-container-toolkit versions ---"
nvidia-ctk --version
nvidia-container-cli --version
dpkg -l 2>/dev/null | grep -E 'nvidia-container|libnvidia-container' | awk '{print $2, $3}'

# 2. CDI specs: vendor (hooks) for diagnosis + hook-free for the read-only gate.
echo "--- generate vendor CDI spec ---"
mkdir -p /etc/cdi /var/run/cdi /tmp/axiom-cdi
nvidia-ctk cdi generate --output=/tmp/axiom-cdi/vendor.yaml
grep -c 'hooks:' /tmp/axiom-cdi/vendor.yaml || true
grep -c 'hostPath:' /tmp/axiom-cdi/vendor.yaml || true
nvidia-ctk cdi generate --output=/tmp/axiom-cdi/nvidia-nohooks.yaml --disable-hooks=all
grep -c 'hooks:' /tmp/axiom-cdi/nvidia-nohooks.yaml || true
install -m 0644 /tmp/axiom-cdi/nvidia-nohooks.yaml /etc/cdi/nvidia.yaml
install -m 0644 /tmp/axiom-cdi/nvidia-nohooks.yaml /var/run/cdi/nvidia.yaml
echo "--- installed CDI specs ---"
sha256sum /etc/cdi/nvidia.yaml /var/run/cdi/nvidia.yaml
grep -E '^(cdiVersion|kind):' /etc/cdi/nvidia.yaml
grep -A5 'deviceNodes:' /etc/cdi/nvidia.yaml | head -8

# 3. libgomp1 (llama.cpp OpenMP runtime) for the container bind-mount.
if ! dpkg -s libgomp1 >/dev/null 2>&1; then
  apt-get install -y libgomp1
fi
dpkg -l 2>/dev/null | grep -E '^ii  libgomp1' | awk '{print $2, $3}'
sha256sum /usr/lib/x86_64-linux-gnu/libgomp.so.1.0.0

echo "--- GPU facts (host) ---"
nvidia-smi --query-gpu=name,uuid,driver_version,memory.total --format=csv,noheader
echo "=== GPU-isolation root setup done: $(date -u +%Y-%m-%dT%H:%M:%SZ) ==="
