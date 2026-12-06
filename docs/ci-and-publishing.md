# Validation, CI and publishing

## Validation

Every ADR is checked on each `check`, `build` and `preview`, together with `adrmap.toml` (e.g. a
`logo` file that does not exist). These are **errors**:

- missing frontmatter (the file must start with `---` and the frontmatter must end with `---`)
- YAML syntax error
- missing `title`, `status` or `date`, or an empty `title`
- unknown `status` (not one of the six [statuses](adr-format.md#statuses))
- invalid `date` (not a real `YYYY-MM-DD` date)
- `tags`, `deciders` or `supersedes` that is not a list of strings
- a `supersedes` entry that is not the id of an existing ADR
- the same ADR id in two ADR directories

These are only **warnings**:

- a file name that does not follow `YYYYMMDD-slug.md`
- a relative link or image whose file does not exist (`![](./img/nincs.png)`)

Problems go to stderr, one per line, as `file[:line]: message`, e.g.

```text
docs/adr/20261201-use-postgres.md:4: unknown status "foo" (expected one of: draft, proposed, accepted, rejected, deprecated, superseded)
docs/adr/use-redis.md: warning: file name `use-redis.md` does not follow the YYYYMMDD-slug.md pattern
docs/adr/20261201-use-postgres.md:24: warning: image not found: ./img/nincs.png
```

The line is that of the frontmatter field (`status:`, `date:`, `title:`, `tags:` ...), of the
`supersedes` item that names a missing ADR, or of the link or image. A missing frontmatter or a
missing required field points at line 1. When the line cannot be told reliably (e.g. a
`supersedes: [...]` list spread over several lines) it is left out: `file: message`.

## In CI

`adrmap check` runs the same checks as `build` without rendering or writing anything. It lists every
problem in one run and exits with code **1** if there is any error; warnings alone do not fail it
(exit code 0).

### GitHub Action

On GitHub, the adrmap Action installs adrmap, runs `adrmap check` and shows every problem as an
annotation on its file and line, in the pull request's *Files changed* tab and in the checks
summary:

```yaml
name: ADRs
on: [push, pull_request]
jobs:
  adrs:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
      - uses: adrmap/adrmap@v0   # fails the job on invalid ADRs
```

- An **error** (e.g. `status: foo` on line 4) becomes an error annotation on that line, and the job
  fails.
- A **warning** (e.g. a missing image) becomes a warning annotation; with warnings only, the job
  passes.
- A problem without a line (e.g. a `supersedes` list over several lines) is annotated on the file.

GitHub shows a limited number of annotations per step (10 errors and 10 warnings); the job log
always has every problem.

Inputs:

| Input               | Default          | Meaning                                                                       |
| ------------------- | ---------------- | ----------------------------------------------------------------------------- |
| `working-directory` | `.`              | The adrmap project (the folder of `adrmap.toml`), relative to the repository root, e.g. `services/billing` in a monorepo. The annotations still point at the right files. |
| `version`           | the Action's own | The adrmap release to install, e.g. `v0.4.0`.                                 |

Versions:

- `adrmap/adrmap@v0` follows the latest stable 0.x release: the release workflow moves the `v0` tag
  after every stable release (not after a pre-release such as `v0.4.0-rc.1`). From 1.0 on, use
  `@v1`.
- `adrmap/adrmap@v0.4.0` pins one release.
- The Action installs the adrmap release of its own version, so `@v0.4.0` (and `@v0` while it
  points at 0.4.0) runs adrmap 0.4.0. When you use the Action from a commit that is not a release
  (e.g. `adrmap/adrmap@main`), set `version`:

  ```yaml
  - uses: adrmap/adrmap@main
    with:
      version: v0.4.0
  ```

The Action runs on Linux, macOS and Windows runners (`ubuntu-latest`, `macos-latest`,
`windows-latest`); Linux on ARM has no prebuilt adrmap binary.

### Other CI systems

Install adrmap and run `adrmap check`, e.g. in a plain GitHub Actions step:

```yaml
      - run: curl -fsSL https://raw.githubusercontent.com/adrmap/adrmap/main/install.sh | sh
      - run: ~/.local/bin/adrmap check   # fails the job on invalid ADRs
```

## Publishing on GitHub Pages

Set *Settings → Pages → Source* to **GitHub Actions** and add `.github/workflows/adr-site.yml`:

```yaml
name: ADR site
on:
  push:
    branches: [main]
permissions:
  contents: read
  pages: write
  id-token: write
jobs:
  deploy:
    runs-on: ubuntu-latest
    environment:
      name: github-pages
      url: ${{ steps.deployment.outputs.page_url }}
    steps:
      - uses: actions/checkout@v4
      - run: curl -fsSL https://raw.githubusercontent.com/adrmap/adrmap/main/install.sh | sh
      - run: ~/.local/bin/adrmap build --out site
      - uses: actions/upload-pages-artifact@v3
        with:
          path: site
      - id: deployment
        uses: actions/deploy-pages@v4
```

All links are relative, so the site works under `https://<org>.github.io/<repo>/` as it is.
