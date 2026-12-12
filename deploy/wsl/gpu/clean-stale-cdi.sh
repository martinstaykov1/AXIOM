#!/usr/bin/env bash
# Remove a stale hookful CDI spec from /var/run/cdi.
#
# Podman merges /var/run/cdi with /etc/cdi; a rootful nvidia-ctk run (or a
# toolkit service) can regenerate /var/run/cdi/nvidia.yaml WITH
# nvidia-cdi-hook create-symlinks, which fails on a read-only rootfs and makes
# the GPU-isolation gate unable to start its intended container. This helper
# runs as root from scripts/verify.ps1 before the gate; it only removes that
# specific generated file when it contains hooks. The pinned hook-free spec in
# /etc/cdi (SHA-256 in ~/axiom-gpu/pins.env) remains the source of truth.
#
# Exit codes: 0 always (nothing to clean or cleaned); 3 if the file exists with
# hooks but could not be removed.
set -u

SPEC=/var/run/cdi/nvidia.yaml
if [[ ! -e "$SPEC" ]]; then
  echo "stale-cdi: absent; nothing to clean"
  exit 0
fi
if ! grep -q 'hooks:' "$SPEC"; then
  echo "stale-cdi: present but hook-free; leaving it"
  exit 0
fi
rm -f "$SPEC"
if [[ -e "$SPEC" ]]; then
  echo "stale-cdi: FAILED to remove $SPEC" >&2
  exit 3
fi
echo "stale-cdi: removed hookful $SPEC (read-only-rootfs CDI hook incompatibility)"
exit 0
