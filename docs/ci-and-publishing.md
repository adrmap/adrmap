# Validation, CI and publishing

## Validation

Every ADR is checked on each `check`, `build` and `preview`, together with `adrmap.toml` (e.g. a
`logo` file that does not exist). These are **errors**:

- missing frontmatter (the file must start with `---` and the frontmatter must end with `---`)
- YAML syntax error (reported with its line number)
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
docs/adr/20261201-use-postgres.md: unknown status "foo" (expected one of: draft, proposed, accepted, rejected, deprecated, superseded)
docs/adr/use-redis.md: warning: file name `use-redis.md` does not follow the YYYYMMDD-slug.md pattern
docs/adr/20261201-use-postgres.md:24: warning: image not found: ./img/nincs.png
```

## In CI

`adrmap check` runs the same checks as `build` without rendering or writing anything. It lists every
problem in one run and exits with code **1** if there is any error; warnings alone do not fail it
(exit code 0). So a check step is enough to keep broken ADRs out of the main branch, e.g. in GitHub
Actions:

```yaml
name: ADRs
on: [push, pull_request]
jobs:
  adrs:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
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
