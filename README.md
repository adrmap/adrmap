# adrmap

`adrmap` is a command-line tool for [Architecture Decision Records](https://adr.github.io/) (ADRs):
it keeps your decisions as Markdown files in the repository and publishes them as a static website
with a timeline, full-text search, filters, dark mode and five built-in themes. It is a single
binary written in Rust, with every web asset embedded, and an actively maintained alternative to
[log4brains](https://github.com/thomvaill/log4brains).

**Live demo:** <https://adrmap.github.io/adrmap/> (every theme: [themes/](https://adrmap.github.io/adrmap/themes/)):
the decision log of Quaybridge, a fictional payments company, 24 ADRs over 18 months in a monorepo
([`demo/`](demo)).

> **Status:** early development. `init`, `new`, `status`, `supersede`, `preview`, `check`, `build`,
> `migrate`, validation and search work.

## Installation

```sh
# Linux / macOS: prebuilt binary to ~/.local/bin, checksum verified
curl -fsSL https://raw.githubusercontent.com/adrmap/adrmap/main/install.sh | sh

# Windows (PowerShell)
irm https://raw.githubusercontent.com/adrmap/adrmap/main/install.ps1 | iex

# npm (Node.js 16+): run without installing, or pin it in your project
npx adrmap --version
npm i -D adrmap

# from source, with a Rust toolchain
cargo install --git https://github.com/adrmap/adrmap
```

Binaries for Linux x86_64, macOS (Intel and Apple Silicon) and Windows x86_64 are also on the
[GitHub Releases](https://github.com/adrmap/adrmap/releases) page. Versions, install directories
and manual downloads: [Installation](docs/installation.md).

## Quick start

In the root of your repository:

```sh
adrmap init                                  # adrmap.toml, docs/adr/ and a first ADR
adrmap new "Use Postgres" --tags db          # docs/adr/20261201-use-postgres.md
adrmap status use-postgres accepted          # change its status
adrmap preview --open                        # live preview on http://localhost:4004
adrmap check                                 # validate the ADRs (exit 1 on errors), e.g. in CI
adrmap build                                 # the static site in .adrmap/out/
```

The site uses relative links only, so it works from the file system and from any sub-path, e.g.
GitHub Pages ([example workflow](docs/ci-and-publishing.md#publishing-on-github-pages)).
Coming from log4brains or adr-tools? `adrmap migrate` converts your project: see
[Migrating from log4brains](docs/migrating-from-log4brains.md) and
[Migrating from adr-tools](docs/migrating-from-adr-tools.md).

## Use with AI agents

Coding agents should follow the decisions your team already made. `adrmap mcp` is a read-only
[MCP](https://modelcontextprotocol.io) server that gives any MCP-capable agent the ADRs of the
repository. For Claude Code there is a plugin: before an architectural decision (a new dependency,
how data is stored, an API style, ...) the agent looks up the relevant ADRs and follows them, without
copying them into `CLAUDE.md`. Here it answers from the ADRs of [`demo/agent/`](demo/agent), then
declines to add Prisma because an accepted ADR says "plain SQL, no ORM":

![Claude Code with the adrmap plugin: it looks up the database ADRs over MCP, then names the conflicting ADR instead of adding Prisma](https://raw.githubusercontent.com/adrmap/adrmap/main/docs/images/agent-demo.gif)

Inside Claude Code:

```text
/plugin marketplace add adrmap/adrmap
/plugin install adrmap@adrmap
```

It needs Node.js (the plugin starts the server with `npx`), not an installed adrmap. Codex, Copilot,
Cursor and the details: [AI agents](docs/ai-agents.md); a workshop demo: [`demo/agent/`](demo/agent).

## Themes

`[theme] style` in `adrmap.toml` picks one of five looks; every style has the same features.

```toml
[theme]
style = "timeline"   # default | docs | timeline | dashboard | editorial
```

| `default` | `docs` | `timeline` |
|---|---|---|
| [<img src="https://raw.githubusercontent.com/adrmap/adrmap/main/docs/themes/default/1-home-desktop-light.png" alt="default style" width="280">](https://adrmap.github.io/adrmap/) | [<img src="https://raw.githubusercontent.com/adrmap/adrmap/main/docs/themes/docs/1-home-desktop-light.png" alt="docs style" width="280">](https://adrmap.github.io/adrmap/themes/docs/) | [<img src="https://raw.githubusercontent.com/adrmap/adrmap/main/docs/themes/timeline/1-home-desktop-light.png" alt="timeline style" width="280">](https://adrmap.github.io/adrmap/themes/timeline/) |
| **`dashboard`** | **`editorial`** | |
| [<img src="https://raw.githubusercontent.com/adrmap/adrmap/main/docs/themes/dashboard/1-home-desktop-light.png" alt="dashboard style" width="280">](https://adrmap.github.io/adrmap/themes/dashboard/) | [<img src="https://raw.githubusercontent.com/adrmap/adrmap/main/docs/themes/editorial/1-home-desktop-light.png" alt="editorial style" width="280">](https://adrmap.github.io/adrmap/themes/editorial/) | |

Click a screenshot for the live demo of that style. What each style looks like:
[The website → Themes](docs/website.md#themes); more screenshots (ADR pages, dark mode, search,
mobile): [docs/themes](docs/themes/README.md).

## Documentation

- [Installation](docs/installation.md): install script, npm, manual download, from source
- [Command line](docs/cli.md): `init`, `new`, `templates`, `status`, `supersede`, `preview`, `check`, `build`, `migrate`, `mcp`
- [ADR format](docs/adr-format.md): frontmatter, statuses, file names, templates, Markdown extras
- [The website](docs/website.md): themes, dark mode, search, filters
- [Monorepos](docs/monorepo.md): several ADR directories and packages on one site
- [Configuration](docs/configuration.md): the full `adrmap.toml` reference
- [Validation, CI and publishing](docs/ci-and-publishing.md): checks, the GitHub Action (`uses: adrmap/adrmap@v0`) with PR annotations, pre-commit hook, GitHub Pages
- [AI agents](docs/ai-agents.md): the Claude Code plugin, and `adrmap mcp`, the read-only MCP server that gives coding agents (Claude Code, Codex, Copilot, Cursor) the team's ADRs
- [Migrating from log4brains](docs/migrating-from-log4brains.md)
- [Migrating from adr-tools](docs/migrating-from-adr-tools.md)
- [Theme screenshots](docs/themes/README.md)

## Contributing

Building, testing, CI gates and releases: [CONTRIBUTING.md](CONTRIBUTING.md).

## License

[Apache-2.0](LICENSE)
