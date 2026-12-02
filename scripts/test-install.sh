#!/bin/sh
# Tests install.sh against a fake release built from a local binary (no network needed).
#
#   scripts/test-install.sh target/release/adrmap
set -eu

bin=${1:?usage: scripts/test-install.sh <path to adrmap binary>}
root=$(cd "$(dirname "$0")/.." && pwd)
bin=$(cd "$(dirname "$bin")" && pwd)/$(basename "$bin")
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

fail() {
    printf 'FAIL: %s\n' "$*" >&2
    exit 1
}

# A fake release: every unix archive holds the local binary, so the test runs on any host.
release="$work/release"
mkdir -p "$release" "$work/pkg"
cp "$bin" "$work/pkg/adrmap"
for target in x86_64-unknown-linux-musl x86_64-apple-darwin aarch64-apple-darwin; do
    tar -czf "$release/adrmap-$target.tar.gz" -C "$work/pkg" adrmap
done
(cd "$release" && for f in *.tar.gz; do
    if command -v sha256sum >/dev/null 2>&1; then sha256sum "$f"; else shasum -a 256 "$f"; fi
done >checksums.txt)

run_install() { # install_dir release_dir [extra PATH prefix]
    ADRMAP_INSTALL_DIR="$1" ADRMAP_RELEASE_URL="file://$2" PATH="${3:-}${3:+:}$PATH" \
        sh "$root/install.sh"
}

echo "== installs and verifies the checksum"
run_install "$work/ok" "$release" >"$work/out" 2>&1 || { cat "$work/out"; fail "install failed"; }
cat "$work/out"
"$work/ok/adrmap" --version | grep -q "^adrmap " || fail "installed binary does not run"
grep -q "installed adrmap " "$work/out" || fail "no success message"

echo "== refuses an archive whose checksum does not match"
bad="$work/bad-release"
cp -R "$release" "$bad"
for f in "$bad"/*.tar.gz; do printf 'tampered' >>"$f"; done
if run_install "$work/bad" "$bad" >"$work/out" 2>&1; then fail "install succeeded with a bad checksum"; fi
cat "$work/out"
grep -q "checksum mismatch" "$work/out" || fail "no checksum mismatch message"
[ ! -e "$work/bad/adrmap" ] || fail "binary was installed despite the checksum mismatch"

echo "== refuses an unsupported platform"
mkdir -p "$work/fakebin"
# shellcheck disable=SC2016 # $1 belongs to the fake uname
printf '#!/bin/sh\ncase "$1" in -s) echo Linux ;; -m) echo aarch64 ;; esac\n' >"$work/fakebin/uname"
chmod +x "$work/fakebin/uname"
if run_install "$work/arm" "$release" "$work/fakebin" >"$work/out" 2>&1; then fail "install succeeded on Linux arm64"; fi
cat "$work/out"
grep -q "unsupported platform: Linux aarch64" "$work/out" || fail "no unsupported platform message"
[ ! -e "$work/arm/adrmap" ] || fail "binary was installed on an unsupported platform"

echo "all install.sh tests passed"
