#!/usr/bin/env bash
# AXIOM WSL2 Ubuntu 24.04 setup for OS-isolation validation.
#
# Run ONCE as root inside the imported/installed Ubuntu 24.04 WSL2 distro:
#   wsl.exe -d Ubuntu-24.04 -u root -- bash deploy/wsl/setup-ubuntu2404.sh
#
# Creates the non-root `axiom` operator user, pins systemd + default user in
# /etc/wsl.conf, adds subordinate uid/gid ranges, enables linger and installs
# rootless Podman plus the tools the committed gate needs. This script performs
# no isolation claims; evidence is produced by scripts/os_isolation_test.sh.
set -euo pipefail

AXIOM_USER="${AXIOM_USER:-axiom}"

echo "=== setup start: $(date -u +%Y-%m-%dT%H:%M:%SZ) ==="
echo "--- os-release ---"
cat /etc/os-release
echo "--- kernel ---"
uname -a

# 1. Dedicated non-root operator user.
if ! id -u "$AXIOM_USER" >/dev/null 2>&1; then
  useradd --create-home --shell /bin/bash --user-group "$AXIOM_USER"
  echo "created user $AXIOM_USER"
else
  echo "user $AXIOM_USER already exists"
fi
id "$AXIOM_USER"

# 2. Subordinate UID/GID ranges for rootless user namespaces.
for db in subuid subgid; do
  if ! grep -q "^${AXIOM_USER}:" "/etc/$db"; then
    echo "${AXIOM_USER}:100000:65536" >> "/etc/$db"
    echo "added /etc/$db entry for $AXIOM_USER"
  else
    echo "/etc/$db entry for $AXIOM_USER already present"
  fi
done
grep -E "^${AXIOM_USER}:" /etc/subuid /etc/subgid

# 3. WSL config: systemd boot + default non-root user. (Ubuntu 24.04's WSL
#    image already ships systemd=true; keep it idempotent.)
cat > /etc/wsl.conf <<'EOF'
[boot]
systemd=true

[user]
default=axiom
EOF
cat /etc/wsl.conf

# 4. Packages: rootless Podman + required helpers + gate dependencies
#    (python3 is required by the committed inspect verifier; there is no
#    `containers-common` binary package in Ubuntu noble, Podman pulls
#    golang-github-containers-common which may not ship a seccomp JSON).
export DEBIAN_FRONTEND=noninteractive
apt-get update
apt-get install -y --no-install-recommends \
  podman uidmap slirp4netns fuse-overlayfs catatonit \
  curl ca-certificates jq python3
apt-get clean

echo "--- podman version ---"
podman --version
echo "--- seccomp profile search ---"
if [[ -f /usr/share/containers/seccomp.json ]]; then
  ls -l /usr/share/containers/seccomp.json
  sha256sum /usr/share/containers/seccomp.json
else
  echo "default seccomp JSON absent; searching packages:"
  for pkg in podman golang-github-containers-common; do
    dpkg -L "$pkg" 2>/dev/null | grep -i seccomp || true
  done
fi
echo "--- podman storage driver / rootless prerequisites ---"
ls -l /dev/fuse /usr/bin/newuidmap /usr/bin/newgidmap 2>&1 || true
grep -E "^(root|$(id -un)):" /etc/subuid /etc/subgid || true

# 5. Start the user systemd manager at boot so rootless Podman has cgroups.
loginctl enable-linger "$AXIOM_USER"
loginctl show-user "$AXIOM_USER" --property=Linger 2>/dev/null || true

echo "=== setup done: $(date -u +%Y-%m-%dT%H:%M:%SZ) ==="
