#!/usr/bin/env bash
# Build and run the real-engine probe for the committed axiom-runtime manager.
# Run inside Ubuntu 24.04/WSL2 as the non-root user after prepare-artifacts.sh.
set -euo pipefail

REPO="${AXIOM_REPO:-}"
if [[ -z "${REPO}" ]]; then
  REPO="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
fi
WORK="${AXIOM_WSL_WORKDIR:-$HOME/axiom-wsl}"
PROBE_DIR="$HOME/axiom-runtime-probe"

# shellcheck disable=SC1091
source "$WORK/pins.env"
# shellcheck disable=SC1091
source "$HOME/.cargo/env"
export RUSTUP_TOOLCHAIN="1.99.0"

rm -rf "$PROBE_DIR"
mkdir -p "$PROBE_DIR"
cp -r "$REPO/deploy/wsl/runtime-manager-probe/." "$PROBE_DIR/"
sed -i "s#__AXIOM_REPO__#${REPO}#g" "$PROBE_DIR/Cargo.toml"
echo "--- probe Cargo.toml ---"
cat "$PROBE_DIR/Cargo.toml"

cd "$PROBE_DIR"
echo "--- cargo build (release) ---"
cargo build --release 2>&1 | tail -20
echo "--- run probe ---"
AXIOM_PROBE_DIR="$WORK/probe-data" \
AXIOM_ISOLATION_TEST_IMAGE="$AXIOM_ISOLATION_TEST_IMAGE" \
AXIOM_SECCOMP_PROFILE="$AXIOM_SECCOMP_PROFILE" \
"./target/release/axiom-runtime-probe"
rc=$?
echo "PROBE_EXIT=$rc"
exit "$rc"
