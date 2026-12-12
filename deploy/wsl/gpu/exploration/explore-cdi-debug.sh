#!/usr/bin/env bash
# Debug: where does podman load the CDI hook from?
set -uo pipefail
echo '=== specdirs ==='
podman info --debug 2>&1 | grep -i -B2 -A5 cdi || true
echo '=== files containing nvidia-cdi-hook ==='
grep -rls 'nvidia-cdi-hook' /etc/cdi /var/run/cdi "$HOME/.config/cdi" "$HOME/.local/share/containers" 2>/dev/null || true
echo '=== candidate dirs ==='
ls -la /etc/cdi /var/run/cdi "$HOME/.config/cdi" "$HOME/.local/share/containers/cdi" 2>&1 || true
echo '=== debug run (grep cdi/hook) ==='
podman --log-level=debug run --rm --device nvidia.com/gpu=all --read-only \
  docker.io/library/ubuntu@sha256:168a88cc61bdd95c8f871e3903d4e0a525e340c2b28a70dadd6d1503ecc7c391 true 2>&1 | grep -i -E 'cdi|hook' | head -30
echo '=== config dirs from podman info ==='
podman info --format '{{.Host.CgroupManager}}' 2>&1
strace -f -e trace=openat -o /tmp/cdi.strace podman --log-level=debug run --rm --device nvidia.com/gpu=all --read-only docker.io/library/ubuntu@sha256:168a88cc61bdd95c8f871e3903d4e0a525e340c2b28a70dadd6d1503ecc7c391 true >/dev/null 2>&1 || true
grep -E 'cdi|nvidia' /tmp/cdi.strace 2>/dev/null | head -20 || echo "strace absent"
