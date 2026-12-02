# Contributing

See the [README](README.md#development) for building and testing.

## CI gates

Besides fmt, clippy and the tests, CI fails when

- the Linux release binary (`x86_64-unknown-linux-musl`, `[profile.release]` in `Cargo.toml`) is
  larger than **20 MB**, or
- `adrmap build` of a generated 100-ADR project takes longer than **1 s** (`tests/perf.rs`).

Both come from the PRD's success criteria; the job summary shows the measured values. Run the speed
gate locally with:

```sh
cargo build --release
ADRMAP_BIN=target/release/adrmap cargo test --release --test perf -- --ignored --nocapture
```

The install scripts are tested against a fake local release: `scripts/test-install.sh <binary>`
(also linted with `shellcheck`) and `scripts/test-install.ps1 <binary.exe>`.

## Release

Releases are built by `.github/workflows/release.yml` when a `v*` tag is pushed.

1. Set `version` in `Cargo.toml` (e.g. `0.1.0`, or `0.1.0-rc.1` for a release candidate), run
   `cargo build` so `Cargo.lock` follows, and merge that to `main`.
2. Tag the merged commit with the same version, prefixed with `v`, and push the tag:

   ```sh
   git tag v0.1.0
   git push origin v0.1.0
   ```

3. The workflow checks that the tag matches `Cargo.toml`, builds the four targets, and publishes a
   GitHub Release with `adrmap-<target>.tar.gz` (`.zip` on Windows) and `checksums.txt`. A tag with
   a `-` suffix (`v0.1.0-rc.1`) becomes a pre-release, which `releases/latest` (and so the install
   scripts' default) skips.
4. Its last job installs the release with `install.sh` / `install.ps1` on Linux, macOS (Apple
   Silicon and Intel via Rosetta) and Windows and checks `adrmap --version`.

5. It then publishes the npm packages from the same binaries (`npm/`, see below) with the tag's
   version: the four `@adrmap/cli-<platform>` packages, then `adrmap`. Pre-releases go to the
   `next` dist-tag, stable releases to `latest`. This needs an `NPM_TOKEN` repository secret (an
   npm automation token allowed to publish `adrmap` and the `@adrmap` scope); without it the job
   stages the packages and skips publishing. After publishing, `npx adrmap@<version>` is
   smoke-tested on the same OSes.

The npm wrapper lives in `npm/`: `npm/adrmap` is the main package (`bin/adrmap.js` finds the
platform package's binary and runs it), `npm/platforms/<platform>` the platform packages (`os` /
`cpu` restricted, so npm installs only the matching one). `node npm/stage.js <version> <out-dir>
<platform>=<binary>...` lays them out for publishing. Tests:

```sh
node --test npm/adrmap/test/*.test.js           # unit tests
cargo build --release && ADRMAP_BIN=$PWD/target/release/adrmap \
  node --test npm/adrmap/test/*.test.js         # + end to end: pack, npm i -D, npx adrmap ...
```

`adrmap --version` prints the crate version and the commit it was built from
(`adrmap 0.1.0 (1a2b3c4)`); `build.rs` takes the commit from git, or from `ADRMAP_GIT_HASH` when
building without a git checkout.
