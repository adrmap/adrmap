# adrmap

`adrmap` is a command-line tool for [Architecture Decision Records](https://adr.github.io/) (ADRs):
it keeps your decisions as Markdown files in the repository and publishes them as a static website.
It is a single binary written in Rust, with every web asset embedded, and an actively maintained
alternative to [log4brains](https://github.com/thomvaill/log4brains).

> **Status:** early development. `init`, `build`, `preview`, `new`, validation and search work
> (see the [PRD](docs/prd/adrmap.md) for what is next).

## Installation

Prebuilt binaries for Linux x86_64, macOS (Intel and Apple Silicon) and Windows x86_64 are on the
[GitHub Releases](https://github.com/adrmap/adrmap/releases) page; no Rust toolchain needed.

**Linux / macOS**

```sh
curl -fsSL https://raw.githubusercontent.com/adrmap/adrmap/main/install.sh | sh
adrmap --version
```

The script picks the binary for your OS and CPU, verifies its SHA-256 checksum and installs it to
`~/.local/bin`. Environment variables: `ADRMAP_VERSION=v0.2.0` installs a given release instead of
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
> your ADRs and `.log4brains.yml`: see [Migrating from log4brains](docs/migrating-from-log4brains.md).

**Manual download:** take `adrmap-<target>.tar.gz` (`.zip` on Windows) from a release, check it
against `checksums.txt` (`sha256sum -c checksums.txt --ignore-missing`) and put `adrmap` on your
`PATH`. The binaries are not signed: if macOS refuses to open one downloaded with a browser
("cannot be opened because the developer cannot be verified"), remove the quarantine flag with
`xattr -d com.apple.quarantine ./adrmap`. The install script does not need this.

**From source**, with a [Rust toolchain](https://rustup.rs/):

```sh
cargo install --git https://github.com/adrmap/adrmap
```

## Quick start

In the root of your repository:

```sh
adrmap init     # creates adrmap.toml, docs/adr/ and a first ADR
adrmap build    # renders the website into .adrmap/out/
open .adrmap/out/index.html
```

`adrmap build --out <dir>` writes the website somewhere else. The generated site uses relative links
only, so it works straight from the file system and from any sub-path (e.g. GitHub Pages).

## Local preview

```sh
adrmap preview          # serves the site on http://localhost:4004
adrmap preview --open   # ... and opens it in your default browser
adrmap preview --port 8080
```

`preview` serves the same pages as `build`, from memory, and watches the ADR directories (with
their images and other attachments) and `adrmap.toml`. When you save a change, the site is re-rendered and open pages reload themselves
within about a second. Invalid ADRs are left out of the site; their problems are printed to the
terminal and shown in a warning banner on top of every page until you fix them. If `adrmap.toml`
itself is broken, the error is printed and the last good version stays online. Stop it with Ctrl+C. The reload script is only added in preview, never by `build`.

## Creating an ADR

```sh
adrmap new "Use Postgres" --status proposed --tags db
# docs/adr/20261201-use-postgres.md
```

`adrmap new` writes a new ADR from a template (default: [MADR](https://adr.github.io/madr/), see [Templates](#templates))
and prints only its path, so it is easy to script (e.g. `$EDITOR "$(adrmap new "Use Postgres")"`).

- The file name is today's date plus a slug of the title: lowercase ASCII, accents transliterated,
  punctuation removed (`"Használjunk Postgrest"` → `20261201-hasznaljunk-postgrest.md`).
  An existing file is never overwritten: a second ADR with the same name gets `-2`, then `-3`, ...
- `--status <status>`: one of `draft` (default), `proposed`, `accepted`, `rejected`, `deprecated`, `superseded`.
- `--tags a,b` and `--deciders "Alice,Bob Smith"`: comma-separated lists.
- `--date YYYY-MM-DD`: the decision date, default today.
- `--dir <dir>`: the ADR directory, default the first of `adr.dirs` in `adrmap.toml` (or the
  discovered `docs/adr` in the root, see [Monorepos](#monorepos)).
- `--package <name>`: in a monorepo, write into the ADR directory of that package
  (`--package backend` → `packages/backend/docs/adr/…`). An unknown name fails and lists the packages.
- `--template <madr|nygard|path>`: the template, default `adr.template` in `adrmap.toml`, else `madr`.
- `--edit` / `--no-edit`: open (or don't open) the new file in your editor. With a title the
  default is not to open it.
- `--supersedes <adr>`: an older ADR this one replaces (see [Status and supersede](#status-and-supersede)); repeat it for several.

Run `adrmap new` **without a title** in a terminal and it asks for the fields instead: title
(required), status (pick from a list, default `draft`), tags and deciders (comma-separated,
optional; flags given on the command line pre-fill the answers). Then it opens the new file in
your editor, waits until you close it and prints the path. Ctrl+C during the questions writes
nothing and exits with 130. Outside a terminal (CI, a pipe) a missing title is an error, it never
waits for input.

The editor is `$VISUAL`, else `$EDITOR`, else `vi` (`notepad` on Windows). It may have arguments,
e.g. `export EDITOR="code --wait"` (an editor that returns at once, like plain `code`, needs its
wait flag). If the editor exits with an error, adrmap prints a warning and keeps the file.

### Templates

```sh
adrmap templates
# madr (default)
# nygard
# docs/adr/template.md
```

- `madr`: [MADR](https://adr.github.io/madr/): Context and Problem Statement, Decision Drivers,
  Considered Options, Decision Outcome (Consequences, Confirmation), Pros and Cons of the Options, More Information.
- `nygard`: [Michael Nygard's](https://cognitect.com/blog/2011/11/15/documenting-architecture-decisions)
  Context, Decision, Status, Consequences (the status itself is the `status` field of the frontmatter).
- Your own: any Markdown file, given by its path relative to the repository root.

Set the project default in `adrmap.toml` (`adrmap init --template nygard` does this, and writes the first ADR with it too):

```toml
[adr]
template = "docs/adr/template.md"   # or "madr", "nygard"
```

A template is only the body of the ADR: the frontmatter is always generated from the flags (or answers)
(a frontmatter in the template file is dropped). The body is a [minijinja](https://docs.rs/minijinja)
(Jinja2) template with these variables:

| Variable | Value |
| --- | --- |
| `{{ title }}` | the title, e.g. `Use Kafka` |
| `{{ date }}` | the date, `YYYY-MM-DD` |
| `{{ status }}` | the status, e.g. `draft` |
| `{{ tags }}`, `{{ deciders }}` | lists, e.g. `{{ tags \| join(", ") }}` |

For example `docs/adr/template.md`:

```markdown
# {{ title }}

## Why

## What we decided
```

The template file is never treated as an ADR: neither `template.md` in an ADR directory,
nor the file named in `adr.template`.

## Status and supersede

Every ADR has one of six statuses, a fixed list:

| Status       | Meaning                                              |
|--------------|------------------------------------------------------|
| `draft`      | being written, not up for discussion yet             |
| `proposed`   | up for review                                        |
| `accepted`   | decided, in force                                    |
| `rejected`   | considered and turned down                           |
| `deprecated` | no longer in force, nothing replaces it              |
| `superseded` | replaced by a newer ADR                              |

Any status can change to any other one.

```sh
adrmap status use-postgres accepted        # sets `status: accepted`
adrmap supersede use-mysql use-postgres    # Use Postgres supersedes Use MySQL
adrmap new "Use CockroachDB" --supersedes use-postgres
```

- `adrmap status <adr> <status>` changes only the `status:` line of the frontmatter. The body,
  the other fields, their order and comments stay byte for byte as they were.
- `adrmap supersede <old> <new>` adds the id of `<old>` to the `supersedes` list of `<new>`
  (a `[a, b]` list stays a `[a, b]` list, a `- a` list gets a new `- …` line) and sets the status of
  `<old>` to `superseded`. Running it again changes nothing; an ADR cannot supersede itself.
- `adrmap new … --supersedes <adr>` does the same while creating the new ADR.

An `<adr>` is its id (`20261101-use-mysql`), its slug (`use-mysql`), any unique part of the id
(`mysql`) or the path of its file. In a monorepo `backend/use-mysql` looks only in the package
`backend`. If several ADRs match, the command fails and lists them.

On the website a superseded ADR has a banner on top, "Superseded by Use Postgres", linking to its
replacement, and both ADRs link to each other under *Supersedes* and *Superseded by*.

## The website

The site has two panels. On the left is a timeline of every ADR, newest first and grouped by month
("2026 December"), each entry with its title, date and a color-coded status badge. On the right is the
selected ADR. The home page shows an overview: the project name, the number of ADRs by status and
the latest decision. The ADR you are reading is highlighted in the timeline.

Clicking a link loads the ADR in place, without a full page reload. The address bar changes to
`…/adr/<id>/`, and the browser's back and forward buttons work. Every ADR also has its own complete
page, so links can be shared and refreshed, and the site works with JavaScript off and when opened
from `file://`. In those cases links are ordinary page loads. On narrow screens the timeline folds
away behind a **Menu** button.

### Themes

`[theme] style` in `adrmap.toml` picks one of five built-in looks. Every style has the same features:
timeline, search, filters, dark mode, logo and `primary_color`. Only the design and the home page
differ.

```toml
[theme]
style = "timeline"   # default | docs | timeline | dashboard | editorial
```

| Style | Look |
|---|---|
| `default` | Today's simple two-panel site (also used when `style` is unset). |
| `docs` | A documentation-site look: top bar with the search in the middle, quiet sidebar, roomy type. The home page shows status chips and the recent decisions as cards. |
| `timeline` | The timeline is the hero: a line with status-coloured dots and cards in the sidebar, the whole history as one large timeline on the home page, and a metadata card on top of every ADR. |
| `dashboard` | App-like: a compact dark sidebar and a home page with status tiles, recent decisions, a tag cloud, the deciders and a card grid. |
| `editorial` | Typography first: system serif fonts, a narrow column, minimal chrome, and the metadata in a margin column on wide screens. |

| Style | Home page | ADR page |
|---|---|---|
| `default` | <img src="docs/themes/default/1-home-desktop-light.png" alt="default style, home page" width="400"> | <img src="docs/themes/default/2-adr-desktop-light.png" alt="default style, ADR page" width="400"> |
| `docs` | <img src="docs/themes/docs/1-home-desktop-light.png" alt="docs style, home page" width="400"> | <img src="docs/themes/docs/2-adr-desktop-light.png" alt="docs style, ADR page" width="400"> |
| `timeline` | <img src="docs/themes/timeline/1-home-desktop-light.png" alt="timeline style, home page" width="400"> | <img src="docs/themes/timeline/2-adr-desktop-light.png" alt="timeline style, ADR page" width="400"> |
| `dashboard` | <img src="docs/themes/dashboard/1-home-desktop-light.png" alt="dashboard style, home page" width="400"> | <img src="docs/themes/dashboard/2-adr-desktop-light.png" alt="dashboard style, ADR page" width="400"> |
| `editorial` | <img src="docs/themes/editorial/1-home-desktop-light.png" alt="editorial style, home page" width="400"> | <img src="docs/themes/editorial/2-adr-desktop-light.png" alt="editorial style, ADR page" width="400"> |

More screenshots (dark mode, search with filters, mobile) are in [docs/themes](docs/themes). They
are made from the demo project in `demo/` with `python3 scripts/theme-screenshots.py`.

### Dark mode

The site follows the system's light or dark setting. The switch in the header picks **System**,
**Light** or **Dark**; the choice is saved in the browser (`localStorage`) and kept across reloads,
without a light flash on load. Code blocks, Mermaid diagrams and status badges have colours for both.

### Search

The search box on top of the timeline finds ADRs by title and full text, right in the browser:
no server is needed, so it works from `file://` and on GitHub Pages too. Press <kbd>/</kbd> to jump
to it. As you type, the timeline narrows to the matching ADRs, best match first; a match in the title
ranks above a match in the body, and the matched words of the title are highlighted. The search
forgives typos (`postgrs` finds "Use Postgres") and matches word prefixes (`postg`). <kbd>Enter</kbd>
opens the first result, <kbd>Esc</kbd> clears the search and brings the whole timeline back.

`build` writes the index to `search-index.js` (title, status, date, tags, deciders and the body as
plain text of every ADR, and the values the filters offer); `preview` regenerates it on every change. The search engine is
[MiniSearch](https://github.com/lucaong/minisearch) (MIT, see [THIRD_PARTY_LICENSES](THIRD_PARTY_LICENSES)),
embedded in the binary like every other asset.

### Filters

Under the search box, **Filters** opens a panel that narrows the timeline by package (in a
[monorepo](#monorepos)), status, tags, deciders and a date range (both ends included). The values come from the ADRs, with the number of ADRs for
each. Values of one kind are alternatives (`accepted` or `proposed`), different kinds must all match
(`accepted` and tagged `db`), and the search only finds ADRs inside the filtered set. The active
filters show as chips under the panel: remove them one by one, or all at once with
**Clear filters**.

The filters live in the URL, so a filtered view can be bookmarked and shared, survives a refresh and
stays as you move between ADRs:

```text
https://example.org/adrs/?status=accepted&tag=db
https://example.org/adrs/?decider=Alice&from=2026-11-01&to=2026-11-30
https://example.org/adrs/?package=backend
```

Repeat a parameter for more values (`?tag=db&tag=infra`). On an ADR page the tags and deciders are
links to the timeline filtered by them. Without JavaScript the panel is not shown.

### Monorepos

When several packages of a repository have their own ADRs, adrmap puts them all on one site.

**Discovery.** Without `dirs` and `[[adr.packages]]` under `[adr]` in `adrmap.toml`, every build
looks for the ADR directories itself: every `docs/adr` directory of the repository, at any depth.
It skips what `.gitignore` ignores (e.g. `node_modules/`, also outside a git checkout), hidden
directories (`.git/`) and the site's output.

```text
docs/adr/                     global ADRs (no package)
packages/backend/docs/adr/    package "backend"
packages/frontend/docs/adr/   package "frontend"
node_modules/x/docs/adr/      ignored (.gitignore: node_modules)
```

`adrmap build` then reports `Rendered 4 ADRs from 3 locations`. A new ADR directory is picked up on
the next build (restart `adrmap preview` to watch it).

**Package name.** The name of the directory holding `docs/adr`: `packages/backend/docs/adr` →
`backend`. The root `docs/adr` has no package. Two directories with the same name
(`apps/api/docs/adr`, `services/api/docs/adr`) are an error: name them yourself.

**Configured packages.** To choose the names or use other directories, list them; then nothing is
discovered (the same holds when `dirs` is set):

```toml
[adr]
dirs = ["docs/adr"]               # global ADRs, optional

[[adr.packages]]
name = "backend"
dir = "services/api/decisions"

[[adr.packages]]
name = "frontend"
dir = "web/docs/adr"
```

**On the website** each package ADR has its package as a badge in the timeline and on its page,
and the [filters](#filters) offer a package filter. Its page is `adr/<package>/<id>/`, so two
packages may have ADRs with the same file name (`adr/backend/20261201-use-postgres/` and
`adr/frontend/20261201-use-postgres/`). Global ADRs keep `adr/<id>/`, so a repository with only
`docs/adr` has the same URLs as before.

**References.** In `supersedes` and on the command line an ADR of another package is
`package/id`:

```yaml
supersedes: [backend/20261101-use-mysql]   # in a frontend ADR
```

A plain id means the ADR of the same package, or, when there is none, the global ADR with that id.
An unknown package or id is a [validation](#validation) error. `adrmap new --supersedes` and
`adrmap supersede` write the plain id within a package and `package/id` across packages.

```sh
adrmap new "Use GraphQL" --package frontend --supersedes backend/use-rest
adrmap status backend/use-mysql deprecated
```

`adrmap init` in a repository that already has several `docs/adr` directories (or one in a package)
creates only `adrmap.toml`, without `dirs`, and lists what it found; no new ADR. `adrmap migrate`
turns the `packages` of `.log4brains.yml` into `[[adr.packages]]` with their names.

### Publishing on GitHub Pages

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

## ADR format

Each ADR is a Markdown file named `YYYYMMDD-short-title.md` in an ADR directory (default `docs/adr/`).
Its id is the file name without `.md`. It starts with a YAML frontmatter:

```markdown
---
title: Use Postgres
status: accepted          # draft | proposed | accepted | rejected | deprecated | superseded
date: 2026-12-01
tags: [db]                # optional
deciders: [Alice, Bob]    # optional
supersedes: [20261101-use-mysql]  # optional, ids of older ADRs
---

## Context and Problem Statement
...
```

`README.md`, `template.md` and the file in `adr.template` are not treated as ADRs.

### Markdown

The body is [CommonMark](https://commonmark.org/) with the GitHub extras: tables, task lists
(`- [x] done`), ~~strikethrough~~ and footnotes (`[^1]`).

- **Code**: a fenced block with a language (` ```rust `, ` ```ts `, ` ```toml `, ` ```sql `, ...)
  is highlighted when the site is built, so it works without JavaScript; the colours come from CSS
  classes in the stylesheet. A block without a language, or in a language adrmap does not know,
  stays plain.
- **Diagrams**: a ` ```mermaid ` block is drawn as a [Mermaid](https://mermaid.js.org/) diagram in
  the browser. Mermaid is embedded in adrmap (no CDN) and only pages with a diagram load it. If a
  diagram has a syntax error, the page shows its source with the error message; without JavaScript
  the source is shown.

  ````markdown
  ```mermaid
  graph TD; Client-->API; API-->Postgres
  ```
  ````

- **Images and attachments**: put them in the ADR directory or a subdirectory of it and link them
  relative to the ADR, e.g. `docs/adr/img/arch.png`:

  ```markdown
  ![Architecture](./img/arch.png)
  [The vendor's offer (PDF)](./files/offer.pdf)
  ```

  Every file in the ADR directories that is not Markdown (and not hidden, like `.DS_Store`) is
  copied into the site under `adr/`, so these links work on the built site, from `file://` and in
  `preview`. In `preview`, replacing an image reloads the page.

## Validation

Every ADR is checked on each `build` and `preview`. These are **errors**:

- missing frontmatter (the file must start with `---` and the frontmatter must end with `---`)
- YAML syntax error (reported with its line number)
- missing `title`, `status` or `date`, or an empty `title`
- unknown `status` (not one of the six above)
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

### In CI

`adrmap build` lists every problem in one run and exits with code **1** if there is any error,
without writing the site; warnings alone do not fail it (exit code 0). So a build step is enough to
keep broken ADRs out of the main branch, e.g. in GitHub Actions:

```yaml
name: ADRs
on: [push, pull_request]
jobs:
  adrs:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
      - run: curl -fsSL https://raw.githubusercontent.com/adrmap/adrmap/main/install.sh | sh
      - run: ~/.local/bin/adrmap build   # fails the job on invalid ADRs
```

## Configuration

`adrmap.toml` in the repository root; every key is optional:

```toml
[project]
name = "my-project"     # site title (header and browser tab), defaults to the directory name
logo = "docs/logo.svg"  # image in the header, relative to the repository root; unset: no logo
favicon = "docs/icon.png" # browser tab icon; defaults to the logo, else the adrmap icon

[adr]
dirs = ["docs/adr"]     # ADR directories, relative to the repository root; unset (with no
                        # [[adr.packages]]): every docs/adr is discovered, see Monorepos
template = "madr"       # template of new ADRs: madr | nygard | path of a file

[[adr.packages]]        # a package of a monorepo with its ADR directory; repeat for more
name = "backend"
dir = "packages/backend/docs/adr"

[build]
out_dir = ".adrmap/out" # where `adrmap build` writes the site

[theme]
primary_color = "#e4572e" # colour of links and highlights, #rgb or #rrggbb (light and dark mode)
style = "default"       # look of the site: default | docs | timeline | dashboard | editorial,
                        # see Themes
```

The logo and favicon are copied into the site (`assets/logo.<ext>`, `assets/favicon.<ext>`), so
they show from `file://` too. A logo or favicon that does not exist, a `primary_color` that is not
`#rgb`/`#rrggbb`, or an unknown `style` is an error like an invalid ADR: `build` fails with exit code 1
(`adrmap.toml: project.logo: file not found: docs/nincs.svg`), `preview` shows it in the warning
banner and leaves the setting out. Pick a `primary_color` readable on both white and dark
backgrounds.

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
Releasing is described in [CONTRIBUTING.md](CONTRIBUTING.md#release).

### Dependencies & security

Dependabot opens weekly pull requests for Cargo dependencies (minor and patch updates grouped in
one PR, majors separately) and for GitHub Actions. CI runs [cargo-deny](https://github.com/EmbarkStudios/cargo-deny)
against `deny.toml`: RustSec advisories (vulnerable, unmaintained or yanked crates), allowed licences
and crates.io as the only source. Run it locally before adding or updating a dependency:

```sh
cargo install cargo-deny --locked
cargo deny check
```

## License

[Apache-2.0](LICENSE)
