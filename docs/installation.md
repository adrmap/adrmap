# Installation

Prebuilt binaries for Linux x86_64, macOS (Intel and Apple Silicon) and Windows x86_64 are on the
[GitHub Releases](https://github.com/adrmap/adrmap/releases) page; no Rust toolchain needed.

**Linux / macOS**

```sh
curl -fsSL https://raw.githubusercontent.com/adrmap/adrmap/main/install.sh | sh
adrmap --version
```

The script picks the binary for your OS and CPU, verifies its SHA-256 checksum and installs it to
`~/.local/bin`. Environment variables: `ADRMAP_VERSION=v0.3.0` installs a given release instead of
the latest one, `ADRMAP_INSTALL_DIR=/usr/local/bin` installs elsewhere. Pre-releases
(`v0.1.0-rc.1`) are only installed when named in `ADRMAP_VERSION`.

**Windows** (PowerShell)

```powershell
irm https://raw.githubusercontent.com/adrmap/adrmap/main/install.ps1 | iex
```

Installs `adrmap.exe` to `%LOCALAPPDATA%\Programs\adrmap\bin` and adds it to your user `PATH`
(open a new terminal afterwards). It takes the same `ADRMAP_VERSION` and `ADRMAP_INSTALL_DIR`
variables; `ADRMAP_NO_MODIFY_PATH=1` leaves `PATH` alone.

**With npm** (`npx adrmap`), on the same four platforms, Node.js 16 or newer:

```sh
npx adrmap init           # no install: runs the latest release
npm i -D adrmap           # or pin it in your project; `npx adrmap` then uses this version
```

The `adrmap` package pulls in the prebuilt binary for your platform as an optional dependency
(`@adrmap/cli-<os>-<cpu>`) and runs it; nothing is downloaded in a postinstall script, so it works
behind proxies and with offline npm mirrors. Release candidates are on the `next` tag
(`npx adrmap@next`).

> **Coming from log4brains?** `npx adrmap` takes the place of `npx log4brains`, with the familiar
> `init`, `preview` and `build` commands, and `npm i -D adrmap` can sit next to (or replace)
> `log4brains` in your `devDependencies`. `adrmap migrate --dry-run`, then `adrmap migrate`, converts
> your ADRs and `.log4brains.yml`: see [Migrating from log4brains](migrating-from-log4brains.md).

**Manual download:** take `adrmap-<target>.tar.gz` (`.zip` on Windows) from a release, check it
against `checksums.txt` (`sha256sum -c checksums.txt --ignore-missing`) and put `adrmap` on your
`PATH`. The binaries are not signed: if macOS refuses to open one downloaded with a browser
("cannot be opened because the developer cannot be verified"), remove the quarantine flag with
`xattr -d com.apple.quarantine ./adrmap`. The install script does not need this.

**From source**, with a [Rust toolchain](https://rustup.rs/):

```sh
cargo install --git https://github.com/adrmap/adrmap
```
