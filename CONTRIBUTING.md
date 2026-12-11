# Contributing

## Development

```sh
cargo test                                   # unit and integration tests
cargo fmt --check
cargo clippy --all-targets -- -D warnings
node --test tests/js/*.test.js               # the site's filter functions (assets/filter.js)
```

The HTML templates live in `templates/`, the stylesheet, the site script (`app.js`), the preview reload script and the vendored search engine (`assets/vendor/`) in `assets/`; all are compiled into the binary.
`assets/vendor/mermaid.min.js` is Mermaid, copied unmodified from the npm package (version and
checksum in [THIRD_PARTY_LICENSES](THIRD_PARTY_LICENSES)); to update it, replace the file with
`dist/mermaid.min.js` of the new release and update that entry.
Releasing is described [below](#release).

## Dependencies & security

Dependabot opens weekly pull requests for Cargo dependencies (minor and patch updates grouped in
one PR, majors separately) and for GitHub Actions. CI runs [cargo-deny](https://github.com/EmbarkStudios/cargo-deny)
against `deny.toml`: RustSec advisories (vulnerable, unmaintained or yanked crates), allowed licences
and crates.io as the only source. Run it locally before adding or updating a dependency:

```sh
cargo install cargo-deny --locked
cargo deny check
```

## Demo site and screenshots

The demo project (`demo/`) is the decision log of Quaybridge, a fictional payments company: global
ADRs in `demo/docs/adr` and three packages under `demo/packages/*/docs/adr`, found by discovery
([monorepo](docs/monorepo.md)). Keep it realistic and keep `adrmap build` free of warnings on it.
`demo/adrmap.toml` lists these directories, so `demo/agent/` stays out of the site demo: that is a
separate project, the workshop demo of the Claude Code plugin ([its script](demo/agent/README.md)),
with no `CLAUDE.md` on purpose.

`.github/workflows/pages.yml` deploys the demo project (`demo/`) to GitHub Pages on every push to
`main` that touches the code, the assets, the templates or the demo: the `default` style at
<https://adrmap.github.io/adrmap/>, the others under `themes/<style>/`, and a list of all of them at
<https://adrmap.github.io/adrmap/themes/>. It needs *Settings → Pages → Source* set to
**GitHub Actions**. Build the same site locally with:

```sh
cargo build --release
scripts/build-demo-site.sh target/release/adrmap /tmp/adrmap-demo
```

The screenshots in [docs/themes](docs/themes/README.md) are made from the same demo with
`python3 scripts/theme-screenshots.py` (see the script for its requirements).

The agent demo GIF (`docs/images/agent-demo.gif`, in the README and [AI agents](docs/ai-agents.md))
is a real Claude Code session with the plugin in a temporary copy of `demo/agent/`. Re-record it
with `scripts/agent-demo.sh` (vhs, ffmpeg, gifsicle, Pillow, Claude Code signed in); the tape,
`scripts/agent-demo.tape`, says what the recording hides and why. The model's answers differ a
little every time, so look at the GIF before you commit it.

## CI gates

Besides fmt, clippy and the tests, CI fails when

- the Linux release binary (`x86_64-unknown-linux-musl`, `[profile.release]` in `Cargo.toml`) is
  larger than **20 MB**, or
- `adrmap build` of a generated 100-ADR project takes longer than **1 s** (`tests/perf.rs`).

Both come from the project's success criteria; the job summary shows the measured values. Run the speed
gate locally with:

```sh
cargo build --release
ADRMAP_BIN=target/release/adrmap cargo test --release --test perf -- --ignored --nocapture
```

The install scripts are tested against a fake local release: `scripts/test-install.sh <binary>`
(also linted with `shellcheck`) and `scripts/test-install.ps1 <binary.exe>`.

The [pre-commit](https://pre-commit.com) hooks of `.pre-commit-hooks.yaml` are tested with
`pre-commit try-repo` on the fixtures in `tests/fixtures/action/`: `scripts/test-pre-commit.sh`
(`adrmap-check`, builds adrmap from the checkout) and `scripts/test-pre-commit.sh
adrmap-check-system` (needs `adrmap` on `PATH`). Both need `pip install pre-commit`.

## Release

Releases are built by `.github/workflows/release.yml` when a `vX.Y.Z` (or `vX.Y.Z-pre`) tag is
pushed.

1. Set `version` in `Cargo.toml` (e.g. `0.1.0`, or `0.1.0-rc.1` for a release candidate), run
   `cargo build` so `Cargo.lock` follows, and merge that to `main`. Set the same version in the
   Claude Code plugin: `version` in `plugins/adrmap/.claude-plugin/plugin.json` and in the
   `adrmap` entry of `.claude-plugin/marketplace.json`, and `adrmap@<version>` in
   `plugins/adrmap/.mcp.json`. CI (`Claude Code plugin` job, `tests/plugin.rs`) fails when they
   differ from `Cargo.toml`. Users get the new plugin with `/plugin update`, and it starts the
   adrmap of that version with `npx`, so it works once step 5 has published it to npm.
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
6. Finally, for a stable release (no `-` suffix), it moves the major tag of the GitHub Action
   (`v0` for 0.x, `v1` from 1.0) to the released commit, so `uses: adrmap/adrmap@v0` gets the new
   release. Never move that tag by hand; pushing it does not start a release.

The GitHub Action itself is `action.yml` (a composite action: installs adrmap with `install.sh` /
`install.ps1`, registers the problem matcher `.github/adrmap-matcher.json`, runs `adrmap check`).
`.github/workflows/action-e2e.yml` runs it with `uses: ./` on `tests/fixtures/action/` on Linux,
macOS and Windows, installing from a fake release built from the same commit;
`tests/action_matcher.rs` tests the matcher's regex against `adrmap check` output.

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
