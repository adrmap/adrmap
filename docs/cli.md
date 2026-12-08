# Command line

| Command | What it does |
|---|---|
| [`adrmap init`](#adrmap-init) | set up adrmap: `adrmap.toml`, `docs/adr/` and a first ADR |
| [`adrmap new`](#adrmap-new) | create a new ADR from a template and print its path |
| [`adrmap templates`](#adrmap-templates) | list the ADR templates |
| [`adrmap status`](#adrmap-status-and-adrmap-supersede) | set the status of an ADR |
| [`adrmap supersede`](#adrmap-status-and-adrmap-supersede) | record that a newer ADR supersedes an older one |
| [`adrmap preview`](#adrmap-preview) | serve the website locally, reloading on changes |
| [`adrmap check`](#adrmap-check) | validate the ADRs and `adrmap.toml` without building |
| [`adrmap build`](#adrmap-build) | render the static website |
| [`adrmap migrate`](#adrmap-migrate) | convert a log4brains or adr-tools project in place |
| [`adrmap mcp`](#adrmap-mcp) | serve the ADRs to coding agents: a read-only MCP server on stdio |

`adrmap <command> --help` prints the options of each command.

## adrmap init

In the root of your repository:

```sh
adrmap init                     # creates adrmap.toml, docs/adr/ and a first ADR
adrmap init --template nygard   # ... with another default template (see Templates)
```

`--template` saves the default template in `adrmap.toml` and writes the first ADR with it (see
[Templates](adr-format.md#templates)).

`adrmap init` in a repository that already has several `docs/adr` directories (or one in a package)
creates only `adrmap.toml`, without `dirs`, and lists what it found; no new ADR (see
[Monorepos](monorepo.md)).

## adrmap new

```sh
adrmap new "Use Postgres" --status proposed --tags db
# docs/adr/20261201-use-postgres.md
```

`adrmap new` writes a new ADR from a template (default: [MADR](https://adr.github.io/madr/), see [Templates](adr-format.md#templates))
and prints only its path, so it is easy to script (e.g. `$EDITOR "$(adrmap new "Use Postgres")"`).

- The file name is today's date plus a slug of the title: lowercase ASCII, accents transliterated,
  punctuation removed (`"Használjunk Postgrest"` → `20261201-hasznaljunk-postgrest.md`).
  An existing file is never overwritten: a second ADR with the same name gets `-2`, then `-3`, ...
- `--status <status>`: one of `draft` (default), `proposed`, `accepted`, `rejected`, `deprecated`, `superseded`.
- `--tags a,b` and `--deciders "Alice,Bob Smith"`: comma-separated lists.
- `--date YYYY-MM-DD`: the decision date, default today.
- `--dir <dir>`: the ADR directory, default the first of `adr.dirs` in `adrmap.toml` (or the
  discovered `docs/adr` in the root, see [Monorepos](monorepo.md)).
- `--package <name>`: in a monorepo, write into the ADR directory of that package
  (`--package backend` → `packages/backend/docs/adr/…`). An unknown name fails and lists the packages.
- `--template <madr|nygard|path>`: the template, default `adr.template` in `adrmap.toml`, else `madr`.
- `--edit` / `--no-edit`: open (or don't open) the new file in your editor. With a title the
  default is not to open it.
- `--supersedes <adr>`: an older ADR this one replaces (see [below](#adrmap-status-and-adrmap-supersede)); repeat it for several.

Run `adrmap new` **without a title** in a terminal and it asks for the fields instead: title
(required), status (pick from a list, default `draft`), tags and deciders (comma-separated,
optional; flags given on the command line pre-fill the answers). Then it opens the new file in
your editor, waits until you close it and prints the path. Ctrl+C during the questions writes
nothing and exits with 130. Outside a terminal (CI, a pipe) a missing title is an error, it never
waits for input.

The editor is `$VISUAL`, else `$EDITOR`, else `vi` (`notepad` on Windows). It may have arguments,
e.g. `export EDITOR="code --wait"` (an editor that returns at once, like plain `code`, needs its
wait flag). If the editor exits with an error, adrmap prints a warning and keeps the file.

## adrmap templates

```sh
adrmap templates
# madr (default)
# nygard
# docs/adr/template.md
```

The templates and how to write your own are described in [ADR format → Templates](adr-format.md#templates).

## adrmap status and adrmap supersede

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

## adrmap preview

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

## adrmap check

```sh
adrmap check
# Checked 12 ADRs: no problems
```

`check` runs the same [validation](ci-and-publishing.md#validation) as `build`, on the ADRs and on
`adrmap.toml`, but renders and writes nothing. Problems go to stderr in the same lines, in the same
order as with `build`; the summary goes to stdout (`Checked 12 ADRs from 3 locations: no problems`
in a [monorepo](monorepo.md), `Checked 3 ADRs: 0 errors, 2 warnings` with warnings only).

The exit code is **1** if there is any error and 0 otherwise, so warnings alone do not fail it.
Use it in CI (see [In CI](ci-and-publishing.md#in-ci)) or before a commit (see
[pre-commit](ci-and-publishing.md#pre-commit)).

## adrmap build

```sh
adrmap build    # renders the website into .adrmap/out/
open .adrmap/out/index.html
```

`adrmap build --out <dir>` writes the website somewhere else. The generated site uses relative links
only, so it works straight from the file system and from any sub-path (e.g. GitHub Pages).

`build` checks every ADR first and exits with code 1 on errors, without writing the site: see
[Validation](ci-and-publishing.md#validation).

## adrmap migrate

```sh
adrmap migrate --dry-run   # only print what would change
adrmap migrate             # convert the project in place
```

`adrmap migrate` finds the project in the current directory: `.log4brains.yml` is a log4brains
project; a `.adr-dir` file, or else a `doc/adr` folder with `NNNN-*.md` files, is an adr-tools
project. If both are there, choose with `--from log4brains` or `--from adr-tools` (it can be given
anyway).

`--force` migrates even if `adrmap.toml` already exists (it is overwritten). See
[Migrating from log4brains](migrating-from-log4brains.md) and
[Migrating from adr-tools](migrating-from-adr-tools.md).

## adrmap mcp

```sh
adrmap mcp                 # the project of the working directory (or a parent of it)
adrmap mcp --root ../repo  # another project
```

`adrmap mcp` is a read-only [MCP](https://modelcontextprotocol.io) server on stdin/stdout: coding
agents (Claude Code, Codex, Copilot, Cursor, ...) start it and ask it for the team's ADRs with the
tools `search_adrs` (fuzzy search, like the website's), `list_adrs` (with the website's filters)
and `get_adr`. It finds the project from the working directory upwards (the
nearest `adrmap.toml`); `--root` sets it. It reads the ADRs from disk at every call, writes nothing
and opens no network connection. stdout carries only MCP messages, logs go to stderr. It runs until
the agent closes stdin.

How to connect it to an agent, and what the tools return: [AI agents](ai-agents.md).
