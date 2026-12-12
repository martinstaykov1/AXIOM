#!/usr/bin/env bash
# Post-gate cleanup + inventory for the GPU-isolation validation.
set -uo pipefail
echo '=== containers (all) ==='
podman ps -a --format '{{.Names}} {{.Status}}'
echo '=== images ==='
podman images --format '{{.Repository}}:{{.Tag}} {{.ID}}'
echo '=== evidence files ==='
ls -la /mnt/c/Users/marti/Downloads/dfg/deploy/wsl/gpu/evidence/
echo '=== leftover sockets/mounts under /dev ==='
ls -l /dev/dxg
echo '=== disk usage of retained artifacts ==='
du -sh "$HOME/axiom-gpu/llama" "$HOME/axiom-gpu/cudart" "$HOME/axiom-gpu/models" "$HOME/axiom-gpu/dl" 2>/dev/null
