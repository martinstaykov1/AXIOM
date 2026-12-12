#!/usr/bin/env bash
# Read-only environment probe for the AXIOM GPU-isolation validation.
# Run as the non-root `axiom` user inside the WSL2 Ubuntu 24.04 distro:
#   bash deploy/wsl/gpu/probe-env.sh
# Produces plain-text facts only; makes no isolation claims.
set -uo pipefail

sec() { printf '\n=== %s ===\n' "$1"; }
run() { printf '\n--- %s ---\n' "$1"; shift; "$@" 2>&1; printf '[exit=%s]\n' "$?"; }

sec "date"
date -u +%Y-%m-%dT%H:%M:%SZ

sec "os"
grep -E '^(PRETTY_NAME|VERSION_ID|ID)=' /etc/os-release
uname -srm
printf 'wsl_kernel_release=%s\n' "$(uname -r)"

sec "cpu-mem"
nproc
free -m | head -3

sec "cgroup"
stat -fc %T /sys/fs/cgroup
cat /proc/self/cgroup

sec "user"
id
loginctl show-user "$(id -un)" --property=Linger 2>&1
grep -E "^$(id -un):" /etc/subuid /etc/subgid 2>&1

sec "nvidia-smi"
command -v nvidia-smi || echo "nvidia-smi not on PATH"
nvidia-smi -L 2>&1
run "nvidia-smi version/header" nvidia-smi
run "nvidia-smi -q driver/cuda summary" bash -c "nvidia-smi -q | grep -E 'Driver Version|CUDA Version|Product Name|GPU UUID|Bus Id|VBIOS Version' | head -20"

sec "dev-dxg"
ls -l /dev/dxg 2>&1
ls -l /dev/dri 2>&1
printf 'nvidia /dev nodes: '
ls /dev | grep -i nvidia | tr '\n' ' ' 2>&1; echo
printf 'nvidia character devices: '
find /dev -maxdepth 1 -iname '*nvidia*' 2>/dev/null | tr '\n' ' '; echo

sec "driver-version-files"
cat /proc/driver/nvidia/version 2>&1 || true
ls -l /usr/lib/wsl/lib 2>&1 | head -20
ls -l /usr/lib/wsl/drivers 2>&1 | head -5

sec "cuda-toolkit"
command -v nvcc || echo "nvcc absent"
ls -d /usr/local/cuda* 2>&1 || true
dpkg -l 2>/dev/null | grep -Ei 'nvidia|cuda' | head -30

sec "podman"
podman --version 2>&1
podman info --format '{{.Host.Security.Rootless}}' 2>&1
podman info --format '{{.Host.CgroupManager}} {{.Host.CgroupVersion}}' 2>&1
podman info --format '{{.Store.GraphDriverName}}' 2>&1
systemctl --user is-system-running 2>&1
cat /sys/fs/cgroup/user.slice/user-$(id -u).slice/cgroup.controllers 2>&1
cat /sys/fs/cgroup/user.slice/user-$(id -u).slice/cgroup.subtree_control 2>&1
cat /proc/sys/kernel/unprivileged_userns_clone 2>&1 || echo "unprivileged_userns_clone: file absent"

sec "nvidia-container-toolkit"
command -v nvidia-ctk || echo "nvidia-ctk absent"
command -v nvidia-container-cli || echo "nvidia-container-cli absent"
command -v nvidia-container-runtime || echo "nvidia-container-runtime absent"
dpkg -l 2>/dev/null | grep -E 'nvidia-container|libnvidia-container' || echo "no nvidia-container packages installed"
ls -l /etc/cdi 2>&1
ls -l ~/.config/cdi 2>&1
ls -l /usr/share/containers/containers.conf 2>&1
cat /etc/containers/containers.conf 2>&1 | head -40
cat ~/.config/containers/containers.conf 2>&1 || echo "no user containers.conf"
cat /etc/containers/registries.conf 2>&1 | head -30

sec "repo-visibility"
REPO="${AXIOM_REPO:-}"
if [[ -z "${REPO}" ]]; then
  REPO="$(cd "$(dirname "${BASH_SOURCE[0]}")/../../.." && pwd)"
fi
ls -ld "$REPO" 2>&1
ls -l "$REPO/benchmarks/local_qwen/.cache/models--Qwen--Qwen3-4B-GGUF/snapshots/bc640142c66e1fdd12af0bd68f40445458f3869b/Qwen3-4B-Q4_K_M.gguf" 2>&1
sha256sum "$REPO/benchmarks/local_qwen/.cache/models--Qwen--Qwen3-4B-GGUF/snapshots/bc640142c66e1fdd12af0bd68f40445458f3869b/Qwen3-4B-Q4_K_M.gguf" 2>&1

sec "existing-evidence"
ls -l ~/axiom-wsl/pins.env 2>&1
cat ~/axiom-wsl/pins.env 2>&1

printf '\n=== probe done: %s ===\n' "$(date -u +%Y-%m-%dT%H:%M:%SZ)"
