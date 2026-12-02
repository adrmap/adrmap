# adrmap

`adrmap` is a command-line tool for [Architecture Decision Records](https://adr.github.io/) (ADRs):
it keeps your decisions as Markdown files in the repository and publishes them as a static website.
It is a single binary written in Rust, with every web asset embedded, and an actively maintained
alternative to [log4brains](https://github.com/thomvaill/log4brains).

> **Status:** early development. `init`, `build`, `preview` and `new` work; search,
> validation and release binaries are coming (see the [PRD](docs/prd/adrmap.md)).

## Installation

From source, with a [Rust toolchain](https://rustup.rs/):

```sh
git clone https://github.com/adrmap/adrmap
cd adrmap
cargo install --path .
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

`preview` serves the same pages as `build`, from memory, and watches the ADR directories and
`adrmap.toml`. When you save a change, the site is re-rendered and open pages reload themselves
within about a second. If an ADR cannot be parsed, the error is printed and the last good version
stays online. Stop it with Ctrl+C. The reload script is only added in preview, never by `build`.

## Creating an ADR

```sh
adrmap new "Use Postgres" --status proposed --tags db
# docs/adr/20261201-use-postgres.md
```

`adrmap new` writes a new ADR from the built-in [MADR](https://adr.github.io/madr/)-style template
and prints only its path, so it is easy to script (e.g. `$EDITOR "$(adrmap new "Use Postgres")"`).

- The file name is today's date plus a slug of the title: lowercase ASCII, accents transliterated,
  punctuation removed (`"Használjunk Postgrest"` → `20261201-hasznaljunk-postgrest.md`).
  An existing file is never overwritten: a second ADR with the same name gets `-2`, then `-3`, ...
- `--status <status>`: one of `draft` (default), `proposed`, `accepted`, `rejected`, `deprecated`, `superseded`.
- `--tags a,b` and `--deciders "Alice,Bob Smith"`: comma-separated lists.
- `--date YYYY-MM-DD`: the decision date, default today.
- `--dir <dir>`: the ADR directory, default the first of `adr.dirs` in `adrmap.toml`.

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

`README.md` and `template.md` in an ADR directory are not treated as ADRs.

## Configuration

`adrmap.toml` in the repository root; every key is optional:

```toml
[project]
name = "my-project"     # site title, defaults to the directory name

[adr]
dirs = ["docs/adr"]     # ADR directories, relative to the repository root

[build]
out_dir = ".adrmap/out" # where `adrmap build` writes the site
```

## Development

```sh
cargo test                                   # unit and integration tests
cargo fmt --check
cargo clippy --all-targets -- -D warnings
```

The HTML templates live in `templates/`, the stylesheet and the preview reload script in `assets/`; both are compiled into the binary.

## License

[Apache-2.0](LICENSE)
