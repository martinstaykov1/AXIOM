#!/usr/bin/env bash
# Diagnostic: is the expanded CapDrop representation rootless-specific?
# Needs root (rootful Podman) to compare against the rootless gate container.
set -uo pipefail
IMAGE_TAG="docker.io/library/alpine:3.20"
NAME="axiom-rootdiag"

echo "=== rootful cap-drop representation probe ==="
id -u
podman pull "$IMAGE_TAG" >/dev/null
podman rm -f "$NAME" >/dev/null 2>&1 || true
podman run -d --name "$NAME" --cap-drop ALL "$IMAGE_TAG" sleep 30 >/dev/null
echo "--- rootful create command ---"
podman inspect "$NAME" --format '{{join .Config.CreateCommand " "}}'
echo "--- rootful HostConfig.CapDrop ---"
podman inspect "$NAME" --format '{{json .HostConfig.CapDrop}}'
echo "--- rootful/rootless flag ---"
podman info --format '{{.Host.Security.Rootless}}'
podman rm -f "$NAME" >/dev/null 2>&1 || true
echo "=== rootful probe done ==="
