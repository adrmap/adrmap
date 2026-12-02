#!/bin/sh
# Installs adrmap from its GitHub Release on Linux (x86_64) and macOS (Intel, Apple Silicon).
#
#   curl -fsSL https://raw.githubusercontent.com/adrmap/adrmap/main/install.sh | sh
#
# Environment:
#   ADRMAP_VERSION      release tag to install, e.g. v0.1.0 (default: the latest release)
#   ADRMAP_INSTALL_DIR  where to put the binary (default: ~/.local/bin)
#   ADRMAP_RELEASE_URL  base URL of the release assets (for testing and mirrors; default:
#                       https://github.com/adrmap/adrmap/releases/{latest/download,download/<tag>})
set -eu

REPO="adrmap/adrmap"

say() { printf 'adrmap-install: %s\n' "$*"; }
err() {
    printf 'adrmap-install: error: %s\n' "$*" >&2
    exit 1
}

detect_target() {
    os=$(uname -s)
    arch=$(uname -m)
    case "$os" in
        Linux)
            case "$arch" in
                x86_64 | amd64) echo "x86_64-unknown-linux-musl" ;;
                *) err "unsupported platform: Linux $arch (only Linux x86_64 has a prebuilt binary; build from source with 'cargo install --git https://github.com/$REPO')" ;;
            esac
            ;;
        Darwin)
            case "$arch" in
                x86_64) echo "x86_64-apple-darwin" ;;
                arm64 | aarch64) echo "aarch64-apple-darwin" ;;
                *) err "unsupported platform: macOS $arch" ;;
            esac
            ;;
        MINGW* | MSYS* | CYGWIN* | Windows_NT)
            err "on Windows use install.ps1: irm https://raw.githubusercontent.com/$REPO/main/install.ps1 | iex"
            ;;
        *) err "unsupported platform: $os $arch (prebuilt binaries: Linux x86_64, macOS x86_64/arm64, Windows x86_64)" ;;
    esac
}

download() { # url dest
    if command -v curl >/dev/null 2>&1; then
        curl -fsSL --retry 3 -o "$2" "$1" || err "download failed: $1"
    elif command -v wget >/dev/null 2>&1; then
        wget -q -O "$2" "$1" || err "download failed: $1"
    else
        err "neither curl nor wget is installed"
    fi
}

sha256() { # file
    if command -v sha256sum >/dev/null 2>&1; then
        sha256sum "$1" | cut -d ' ' -f 1
    elif command -v shasum >/dev/null 2>&1; then
        shasum -a 256 "$1" | cut -d ' ' -f 1
    else
        err "neither sha256sum nor shasum is installed, cannot verify the download"
    fi
}

main() {
    target=$(detect_target)
    archive="adrmap-$target.tar.gz"
    version="${ADRMAP_VERSION:-}"
    if [ -n "${ADRMAP_RELEASE_URL:-}" ]; then
        base="$ADRMAP_RELEASE_URL"
    elif [ -n "$version" ]; then
        base="https://github.com/$REPO/releases/download/$version"
    else
        base="https://github.com/$REPO/releases/latest/download"
    fi
    install_dir="${ADRMAP_INSTALL_DIR:-$HOME/.local/bin}"

    tmp=$(mktemp -d)
    trap 'rm -rf "$tmp"' EXIT INT TERM

    say "downloading ${version:-the latest release} for $target"
    download "$base/$archive" "$tmp/$archive"
    download "$base/checksums.txt" "$tmp/checksums.txt"

    expected=$(awk -v f="$archive" '$2 == f || $2 == "*" f { print $1 }' "$tmp/checksums.txt")
    [ -n "$expected" ] || err "$archive is not listed in checksums.txt"
    actual=$(sha256 "$tmp/$archive")
    if [ "$expected" != "$actual" ]; then
        err "checksum mismatch for $archive (expected $expected, got $actual); nothing was installed"
    fi

    tar -xzf "$tmp/$archive" -C "$tmp"
    [ -f "$tmp/adrmap" ] || err "$archive does not contain an adrmap binary"
    mkdir -p "$install_dir"
    # Install via a temporary name and rename, so a running adrmap is never half-overwritten.
    cp "$tmp/adrmap" "$install_dir/.adrmap.tmp"
    chmod 755 "$install_dir/.adrmap.tmp"
    mv -f "$install_dir/.adrmap.tmp" "$install_dir/adrmap"

    say "installed $("$install_dir/adrmap" --version) to $install_dir/adrmap"
    case ":$PATH:" in
        *":$install_dir:"*) ;;
        *) say "$install_dir is not on your PATH; add it, e.g.: export PATH=\"$install_dir:\$PATH\"" ;;
    esac
}

main "$@"
