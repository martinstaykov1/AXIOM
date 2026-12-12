#!/usr/bin/env bash
# Read-only environment probe for the AXIOM OS-isolation WSL2 run.
# Run inside Ubuntu 24.04 as the non-root `axiom` user. Records facts only.
set -uo pipefail

echo "=== AXIOM WSL2 OS-isolation environment probe ==="
echo "captured_utc: $(date -u +%Y-%m-%dT%H:%M:%SZ)"
echo "--- identity ---"
id
echo "HOME=$HOME USER=$USER XDG_RUNTIME_DIR=${XDG_RUNTIME_DIR:-}"
echo "--- os-release ---"
grep -E '^(PRETTY_NAME|VERSION_ID|UBUNTU_CODENAME)=' /etc/os-release
echo "--- kernel ---"
uname -srm
cat /proc/version
echo "--- wsl / systemd / cgroup ---"
systemctl is-system-running 2>&1 || true
stat -fc 'cgroup_fs=%T' /sys/fs/cgroup
cat /sys/fs/cgroup/cgroup.controllers 2>/dev/null || true
echo "--- rootless prerequisites ---"
cat /proc/sys/user/max_user_namespaces
ls -l /dev/fuse /usr/bin/newuidmap /usr/bin/newgidmap 2>&1
grep -E '^axiom:' /etc/subuid /etc/subgid
loginctl show-user axiom --property=Linger 2>/dev/null || true
echo "--- podman ---"
podman --version
echo "rootless=$(podman info --format '{{.Host.Security.Rootless}}' 2>/dev/null)"
podman info --format json 2>/dev/null | jq -c '{os:.host.os, arch:.host.arch, kernel:.host.kernel, cgroupVersion:.host.cgroupVersion, cgroupManager:.host.cgroupManager, eventLogger:.host.eventLogger, rootlessNetworkCmd:.host.rootlessNetworkCmd, storageDriver:.store.graphDriverName, securityRootless:.host.security.rootless}'
echo "--- podman seccomp default profile ---"
ls -l /usr/share/containers/seccomp.json
sha256sum /usr/share/containers/seccomp.json
echo "--- mounted filesystems relevant to rootless podman ---"
findmnt -no TARGET,FSTYPE,OPTIONS / /mnt/c 2>/dev/null || true
echo "--- repo path visible at /mnt/c ---"
REPO="${AXIOM_REPO:-}"
if [[ -z "${REPO}" ]]; then
  REPO="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
fi
ls -d "$REPO" && ls "$REPO/scripts/os_isolation_test.sh"
echo "=== probe done ==="
