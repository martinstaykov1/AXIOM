#!/usr/bin/env bash
# Cleanup: remove diagnostic rootful artifacts created by diagnose-capdrop-rootful.sh.
# Run as root inside Ubuntu 24.04/WSL2. Leaves the reusable rootless image intact.
set -uo pipefail
echo "=== cleanup rootful diagnostics $(date -u +%Y-%m-%dT%H:%M:%SZ) ==="
echo "--- rootful containers before ---"
podman ps -a --format '{{.Names}} {{.Status}}' 2>&1 || true
echo "--- rootful images before ---"
podman images --noheading 2>&1 || true
podman rmi docker.io/library/alpine:3.20 >/dev/null 2>&1 || true
echo "--- rootful containers/images after ---"
podman ps -a --format '{{.Names}} {{.Status}}' 2>&1 || true
podman images --noheading 2>&1 || true
echo "--- rootful storage size ---"
du -sh /var/lib/containers 2>/dev/null || echo "(no rootful containers storage)"
echo "=== cleanup done ==="
