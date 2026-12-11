#!/usr/bin/env bash
# Provision AXIOM's pinned, repo-local TLA+ / TLC toolchain on Linux or macOS.
#
# Downloads and verifies two pinned artifacts into the repository-local,
# git-ignored .tools/ directory:
#
#   * Eclipse Temurin JDK 21 LTS (tar.gz)  -> .tools/jdk-<version>/
#   * tla2tools.jar (TLA+ tools / TLC) v1.7.4 -> .tools/tla2tools.jar
#
# All downloads are checked against pinned SHA-256 hashes (and, for
# tla2tools.jar, the SHA-1 published in the official TLA+ release notes).
# Nothing is installed system-wide: no PATH change, no administrator rights,
# no dependence on system Java.
#
# Re-running the script verifies the existing installation and is a fast no-op;
# pass --force to re-download and re-extract everything.
#
# Windows is served by scripts/setup_formal.ps1; WSL is Linux and uses this
# script.  Git Bash/MSYS/Cygwin are rejected with a pointer to the PowerShell
# script (they are Windows hosts with a bash veneer).
#
# Shell scripts were NOT executed on Linux/macOS by this repository's owner
# verification host (Windows only); they are syntax-checked and share the
# pinned artifacts/verification logic with the verified PowerShell script.
# See formal/README.md.
#
# Usage: bash scripts/setup_formal.sh [--force|-f] [--help|-h]
set -euo pipefail

SCRIPT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd -P)"
REPO_ROOT="$(cd -- "$SCRIPT_DIR/.." && pwd -P)"
TOOLS_DIR="$REPO_ROOT/.tools"
DOWNLOADS_DIR="$TOOLS_DIR/downloads"

FORCE=0
for arg in "$@"; do
    case "$arg" in
        --force|-f) FORCE=1 ;;
        --help|-h)
            sed -n '2,30p' "${BASH_SOURCE[0]}" | sed 's/^# \{0,1\}//'
            exit 0
            ;;
        *)
            echo "ERROR: unknown argument: $arg (expected --force or --help)" >&2
            exit 2
            ;;
    esac
done

section() { printf '\n==> %s\n' "$1"; }
info()    { printf '    %s\n' "$1"; }
ok()      { printf '    [ok] %s\n' "$1"; }
fail()    { printf '\nSETUP FAILED: %s\n' "$1" >&2; exit 1; }

# ---------------------------------------------------------------------------
# Platform detection.  Windows shells are redirected to the PowerShell script.
# ---------------------------------------------------------------------------
case "$(uname -s)" in
    Linux*)  OS=linux ;;
    Darwin*) OS=mac ;;
    MINGW*|MSYS*|CYGWIN*)
        fail "Windows detected ($(uname -s)). Use: pwsh -File scripts/setup_formal.ps1" ;;
    *)
        fail "unsupported operating system '$(uname -s)'. Supported: Linux x86_64/aarch64, macOS x86_64/aarch64." ;;
esac
case "$(uname -m)" in
    x86_64|amd64) ARCH=x64 ;;
    aarch64|arm64) ARCH=aarch64 ;;
    *) fail "unsupported CPU architecture '$(uname -m)'. Supported: x86_64/amd64, aarch64/arm64." ;;
esac
PLATFORM="$OS-$ARCH"

# ---------------------------------------------------------------------------
# Pinned artifacts.  A version/hash change here must be mirrored in
# scripts/setup_formal.ps1 and formal/README.md.
# ---------------------------------------------------------------------------
JDK_VERSION='21.0.13.1+2'          # Eclipse Temurin LTS
JDK_DIRNAME='jdk-21.0.13.1+2'      # top-level dir inside the archive
JDK_VERSION_MARKER='21.0.13.1'     # must appear in `java -version`
JDK_PLATFORM_LABEL="$OS $ARCH"
JDK_URL_BASE='https://github.com/adoptium/temurin21-binaries/releases/download/jdk-21.0.13.1%2B2'

case "$PLATFORM" in
    linux-x64)
        JDK_ARCHIVE='OpenJDK21U-jdk_x64_linux_hotspot_21.0.13.1_2.tar.gz'
        JDK_ARCHIVE_SIZE=207869899
        JDK_ARCHIVE_SHA256='bb8a93f9ae6e7a693b2b721e85dbeff26ae1a77447985a8d7afcdd9c7cf6222e'
        ;;
    linux-aarch64)
        JDK_ARCHIVE='OpenJDK21U-jdk_aarch64_linux_hotspot_21.0.13.1_2.tar.gz'
        JDK_ARCHIVE_SIZE=206031041
        JDK_ARCHIVE_SHA256='8c72816a6b308842d5ed1f13e5826b69c567da4784f7238d7e800efa71fe54b1'
        ;;
    mac-x64)
        JDK_ARCHIVE='OpenJDK21U-jdk_x64_mac_hotspot_21.0.13.1_2.tar.gz'
        JDK_ARCHIVE_SIZE=193986883
        JDK_ARCHIVE_SHA256='1b5eff1741bb83d32e2e19aade71452bb42e40f047c01d3e178d438304c9a26d'
        ;;
    mac-aarch64)
        JDK_ARCHIVE='OpenJDK21U-jdk_aarch64_mac_hotspot_21.0.13.1_2.tar.gz'
        JDK_ARCHIVE_SIZE=199772678
        JDK_ARCHIVE_SHA256='48067f2b7c958ed104a9d8a5749be7d25220b0a356b4d2d1bcfaab3e16ad0b14'
        ;;
    *)
        fail "no pinned JDK for platform '$PLATFORM'" ;;
esac
JDK_URL="$JDK_URL_BASE/$JDK_ARCHIVE"

TLA_TAG='v1.7.4'                   # github.com/tlaplus/tlaplus release
TLA_JAR_NAME='tla2tools.jar'
TLA_JAR_SIZE=2274532
# The TLA+ project publishes SHA-1 (not SHA-256) checksums in its release notes,
# so the SHA-256 below is pinned trace-on-first-use and cross-checked against the
# official SHA-1 on every download.  See formal/README.md.
TLA_JAR_SHA256='936a262061c914694dfd669a543be24573c45d5aa0ff20a8b96b23d01e050e88'
TLA_JAR_SHA1='bee4a54f3ee3d4afc347c3240ec2d9e93b075104'   # official release-notes checksum
TLA_IMPL_VERSION='2.19 of 08 August 2024'  # TLC banner version in the jar manifest
TLA_JAR_URL="https://github.com/tlaplus/tlaplus/releases/download/$TLA_TAG/$TLA_JAR_NAME"

JDK_HOME="$TOOLS_DIR/$JDK_DIRNAME"
JAVA_BIN="$JDK_HOME/bin/java"
if [ ! -x "$JAVA_BIN" ] && [ -x "$JDK_HOME/Contents/Home/bin/java" ]; then
    JAVA_BIN="$JDK_HOME/Contents/Home/bin/java"   # macOS bundle layout
fi
TLA_JAR="$TOOLS_DIR/$TLA_JAR_NAME"

# ---------------------------------------------------------------------------
# Tool detection
# ---------------------------------------------------------------------------
if command -v curl >/dev/null 2>&1; then
    download() {
        info "downloading $2"
        curl -fL --retry 3 --retry-delay 5 --connect-timeout 30 -o "$1" "$2"
    }
elif command -v wget >/dev/null 2>&1; then    download() {
        info "downloading $2"
        wget -q --tries=3 --timeout=30 -O "$1" "$2"
    }
else
    fail "neither curl nor wget found; install one of them and retry"
fi

if command -v sha256sum >/dev/null 2>&1; then
    sha256_of() { sha256sum "$1" | awk '{print $1}'; }
elif command -v shasum >/dev/null 2>&1; then
    sha256_of() { shasum -a 256 "$1" | awk '{print $1}'; }
else
    fail "neither sha256sum nor shasum found; install coreutils (Linux) or use the built-in shasum (macOS)"
fi

if command -v sha1sum >/dev/null 2>&1; then
    sha1_of() { sha1sum "$1" | awk '{print $1}'; }
elif command -v shasum >/dev/null 2>&1; then
    sha1_of() { shasum -a 1 "$1" | awk '{print $1}'; }
else
    fail "neither sha1sum nor shasum found; cannot cross-check the official tla2tools.jar checksum"
fi

file_size() { wc -c < "$1" | tr -d '[:space:]'; }

# ---------------------------------------------------------------------------
# Verification helpers
# ---------------------------------------------------------------------------
verify_sha256() {
    local path=$1 expected=$2 actual
    actual="$(sha256_of "$path")"
    if [ "$actual" != "$expected" ]; then
        rm -f "$path"
        fail "SHA-256 checksum mismatch for $path
  expected: $expected
  actual:   $actual"
    fi
    ok "SHA-256 verified: $expected"
}

get_verified_file() {
    local url=$1 dest=$2 size=$3 sha256=$4 sha1=${5:-}
    if [ -f "$dest" ] && [ "$FORCE" -eq 0 ]; then
        if [ "$(file_size "$dest")" = "$size" ] && [ "$(sha256_of "$dest")" = "$sha256" ]; then
            ok "using cached verified download: $dest"
            return 0
        fi
        info "cached download is incomplete or corrupt; re-downloading"
        rm -f "$dest"
    fi
    if [ -f "$dest" ]; then
        rm -f "$dest"   # --force
    fi
    download "$dest" "$url"
    local actual_size
    actual_size="$(file_size "$dest")"
    if [ "$actual_size" != "$size" ]; then
        rm -f "$dest"
        fail "size mismatch for $url (got $actual_size bytes, expected $size)"
    fi
    verify_sha256 "$dest" "$sha256"
    if [ -n "$sha1" ]; then
        local actual_sha1
        actual_sha1="$(sha1_of "$dest")"
        if [ "$actual_sha1" != "$sha1" ]; then
            rm -f "$dest"
            fail "SHA-1 cross-check mismatch (official checksum) for $url
  expected: $sha1
  actual:   $actual_sha1"
        fi
        ok "SHA-1 matches official published checksum: $sha1"
    fi
}

java_version_line() {
    "$JAVA_BIN" -version 2>&1 | head -n 1
}

# ---------------------------------------------------------------------------
# Installation
# ---------------------------------------------------------------------------
install_jdk() {
    if [ "$FORCE" -eq 0 ] && [ -x "$JAVA_BIN" ]; then
        local line
        line="$(java_version_line || true)"
        case "$line" in
            *"$JDK_VERSION_MARKER"*)
                section "Eclipse Temurin JDK $JDK_VERSION"
                ok "already installed and verified: $JDK_HOME"
                return 0
                ;;
            *)
                info "existing JDK does not report $JDK_VERSION_MARKER (found: $line); reinstalling"
                ;;
        esac
    fi

    shopt -s nullglob
    for stale in "$TOOLS_DIR"/jdk-*; do
        info "removing stale toolchain directory: $(basename "$stale")"
        rm -rf "$stale"
    done
    shopt -u nullglob

    section "Eclipse Temurin JDK $JDK_VERSION ($JDK_PLATFORM_LABEL)"
    local archive="$DOWNLOADS_DIR/$JDK_ARCHIVE"
    get_verified_file "$JDK_URL" "$archive" "$JDK_ARCHIVE_SIZE" "$JDK_ARCHIVE_SHA256"

    section "Extracting JDK"
    tar -xzf "$archive" -C "$TOOLS_DIR"
    if [ ! -x "$JAVA_BIN" ]; then
        fail "JDK extraction did not produce the expected path '$JAVA_BIN'"
    fi
    local line
    line="$(java_version_line || true)"
    case "$line" in
        *"$JDK_VERSION_MARKER"*) ok "installed $line" ;;
        *) fail "extracted JDK does not report expected version $JDK_VERSION_MARKER (got: $line)" ;;
    esac
}

install_tla2tools() {
    if [ "$FORCE" -eq 0 ] && [ -f "$TLA_JAR" ]; then
        if [ "$(sha256_of "$TLA_JAR")" = "$TLA_JAR_SHA256" ]; then
            section "TLA+ tools $TLA_TAG"
            ok "already installed and verified: $TLA_JAR"
            return 0
        fi
        info "existing .tools/tla2tools.jar fails verification; reinstalling"
    fi

    section "TLA+ tools $TLA_TAG (tla2tools.jar)"
    local archive="$DOWNLOADS_DIR/tla2tools-$TLA_TAG.jar"
    get_verified_file "$TLA_JAR_URL" "$archive" "$TLA_JAR_SIZE" "$TLA_JAR_SHA256" "$TLA_JAR_SHA1"
    cp -f "$archive" "$TLA_JAR"
    if [ "$(sha256_of "$TLA_JAR")" != "$TLA_JAR_SHA256" ]; then
        fail "installed tla2tools.jar does not match the pinned SHA-256"
    fi
    ok "installed tla2tools.jar $TLA_TAG"
}

# ---------------------------------------------------------------------------
# Main
# ---------------------------------------------------------------------------
echo "AXIOM pinned formal toolchain setup (Linux/macOS)"
echo "  repo root: $REPO_ROOT"
echo "  tools dir: $TOOLS_DIR (git-ignored, no system changes)"
echo "  platform:  $PLATFORM"
if [ "$FORCE" -eq 1 ]; then
    echo "  --force: re-downloading and re-extracting all artifacts"
fi

mkdir -p "$TOOLS_DIR" "$DOWNLOADS_DIR"
install_jdk
install_tla2tools

section "Installed formal toolchain"
echo "  Java:        $(java_version_line || true)"
echo "               Eclipse Temurin JDK $JDK_VERSION ($JDK_PLATFORM_LABEL)"
echo "               $JAVA_BIN"
echo "  TLC:         tla2tools.jar $TLA_TAG (TLC $TLA_IMPL_VERSION)"
echo "               $TLA_JAR"
echo "  Pins:        JDK archive SHA-256   $JDK_ARCHIVE_SHA256"
echo "               tla2tools SHA-256     $TLA_JAR_SHA256"
echo "               tla2tools SHA-1       $TLA_JAR_SHA1 (official)"
echo
echo "  Smoke test:  bash formal/smoke/run_smoke.sh"
printf '\n'
exit 0
