#!/usr/bin/env bash
# Install the repo-pinned Rust toolchain inside Ubuntu 24.04 / WSL2.
# Pin: rust-toolchain.toml channel 1.99.0 (minimal profile).
set -euo pipefail
PINNED="1.99.0"

if command -v rustup >/dev/null 2>&1; then
  echo "rustup already installed: $(rustup --version | head -1)"
else
  echo "--- installing rustup $(date -u +%Y-%m-%dT%H:%M:%SZ) ---"
  curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal --default-toolchain "$PINNED" --no-modify-path
fi
# shellcheck disable=SC1091
source "$HOME/.cargo/env"
echo "--- toolchain ---"
rustup toolchain install "$PINNED" --profile minimal --component rustfmt 2>/dev/null || true
rustup override set "$PINNED" --path "$HOME/axiom-runtime-probe" 2>/dev/null || true
export RUSTUP_TOOLCHAIN="$PINNED"
rustc --version
cargo --version
echo "--- rust install done $(date -u +%Y-%m-%dT%H:%M:%SZ) ---"
