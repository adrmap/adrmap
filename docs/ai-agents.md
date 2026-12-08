# AI agents

Coding agents do not know the architectural decisions your team has already made, so they happily
pull in an ORM where an accepted ADR says "plain SQL". `adrmap mcp` gives them those decisions: it is
an [MCP](https://modelcontextprotocol.io) server, built into the `adrmap` binary, that any MCP-capable
agent (Claude Code, Codex, GitHub Copilot, Cursor, ...) can start and ask.

- **Read-only.** It reads the ADRs and `adrmap.toml`; it never writes a file.
- **No LLM, no network.** adrmap calls no model and opens no connection: it only answers the agent
  that already works in your repository, over stdin/stdout.
- **Always current.** Every call reads the ADRs from disk again, so an ADR written while the agent
  runs (`adrmap new` in another terminal) is there at the next call.
- **Not in the context files.** adrmap does not copy ADRs (or a summary) into `CLAUDE.md`,
  `AGENTS.md` or similar files: the agent asks for them when it needs them, so they do not fill its
  context on every turn.

## The tools

| Tool | Input | Returns |
|---|---|---|
| `search_adrs` | `query` (required), the [filters](#filters), `limit` (default 10) | `total`, `results` (best first, each with `score` and `snippet`), `skipped`, `warning` |
| `list_adrs` | the [filters](#filters), `limit` (default 50) | `total`, `adrs` (newest first), `skipped`, `warning` |
| `get_adr` | `adr`: the ADR reference | the metadata of the ADR and its full Markdown `body` |
| `get_history` | `adr`: the ADR reference | its supersede history: `current`, `nodes` (oldest first), `edges`, `warning` |

Every ADR comes with `id`, `title`, `status`, `date` (YYYY-MM-DD), `tags`, `deciders`, `package`
(`null` outside a [monorepo](monorepo.md) package), `path` (relative to the project root),
`supersedes` and `superseded_by` (ids of other ADRs). In a monorepo the ADRs of every package are
listed, and their `id` is `package/id`.

`get_adr` and `get_history` take the same references as `adrmap status`: the full id (`20261201-use-postgres`), the
slug (`use-postgres`), a unique part of the id (`postgres`) or `package/id`. An unknown or ambiguous
reference is a tool error with the same message as on the command line (`ADR not found: oracle`, or
`ambiguous ADR reference ..., candidates: ...`).

Invalid ADRs (e.g. `status: foo`) are left out of `adrs`, and listed in `skipped` with the file and
the reason, so the agent can tell you about them. `adrmap check` shows the same problems.

The results are structured JSON (`structuredContent`, with an output schema in `tools/list`) plus a
one-line text, such as `24 ADRs (1 skipped)`, for clients that read only the text.

### search_adrs

`search_adrs` finds the ADRs about a topic, so the agent does not have to read all of them: "is there
a decision about database access?" It searches the titles and the full texts the way the
[website's search](website.md#search) does, with the same settings:

- **Every word must match** (in the title or the text): `event payments` finds the ADRs that mention
  both.
- **Typos** are forgiven, about one per five letters: `postgrs` finds `Postgres`.
- **Word beginnings** match: `postg` finds `PostgreSQL`.
- Upper and lower case do not matter, punctuation separates words.
- **Title matches come first**: an ADR that has the word only in its text is listed after the ones
  that have it in their title. Within each group, the better match (exact before prefix before
  typo, a rarer word, a shorter ADR) ranks higher.

```json
{"query": "postgrs"}
{"query": "database", "status": ["accepted"]}
{"query": "event payments", "package": ["payments"], "limit": 3}
```

Each result is an ADR as above, plus `score` (higher is better) and `snippet`: up to about 200
characters of the ADR text around the first matched word (the title when only the title matched).
`total` is the number of matching ADRs, `results` holds at most `limit` of them. No match is not an
error: `results` is empty, and the text says `No ADRs match "oracle"`. Then read the relevant ADRs
in full with `get_adr`.

The ranking follows the website's (the same index, the same MiniSearch settings and scoring; a test
holds the first results of both to the same ADRs on the demo project), but it is not guaranteed to
be identical to the byte, e.g. for very close scores or words outside the Basic Multilingual Plane.
There is no semantic search: adrmap does not know that "DB" means "database".

### Filters

`search_adrs` and `list_adrs` take the same filters as the [website](website.md#filters):

| Filter | Example | Keeps the ADRs |
|---|---|---|
| `status` | `["accepted", "proposed"]` | with one of these statuses (`draft`, `proposed`, `accepted`, `rejected`, `deprecated`, `superseded`) |
| `tag` | `["database"]` | with one of these tags |
| `decider` | `["Alice"]` | with one of these deciders |
| `package` | `["payments"]` | of one of these monorepo packages (a project-wide ADR has none) |
| `from` | `"2026-09-01"` | decided on or after this date |
| `to` | `"2026-12-31"` | decided on or before this date |

The values of one filter are alternatives (`accepted` or `proposed`), different filters must all
match (`accepted` and tagged `database`); both dates are included. Values are matched exactly, case
included. For example:

```json
{"status": ["accepted"]}
{"tag": ["security"], "from": "2026-09-01"}
{"package": ["payments", "ledger"], "status": ["accepted"]}
```

A date that is not a valid YYYY-MM-DD is a tool error (`` invalid `from` date `2026-13-01`: expected
YYYY-MM-DD, e.g. 2026-12-01 ``). An unknown package gives no ADRs and a `warning` that lists the
packages there are (`` unknown package `paymnts`; the packages are: ledger, merchant-portal, payments ``).

## The supersede history

When the agent finds an old decision, it has to know what replaced it, or it cites a decision that
is no longer valid. `get_history` gives every ADR linked to the one asked for through `supersedes`,
in both directions and transitively: what it replaced, what replaced it, what replaced that, and so
on.

- `nodes`: the ADRs, oldest first, with the same fields as `list_adrs`, plus `queried` (the ADR asked
  for) and `current` (no other ADR supersedes it). An ADR without supersede links is a history of
  one node, not an error.
- `edges`: the supersede links, `from` supersedes `to`. An ADR may replace several older ones, and
  several newer ones may replace parts of one, so the history is a graph, not always a line.
- `current`: the ids of the decisions in force, the ADRs at the end of the history that nothing
  supersedes (more than one when the history branches).
- `warning`: set when the data is inconsistent: when the `supersedes` links form a cycle (A
  supersedes B, B supersedes A), the answer is still complete and the warning names the ADRs of the
  cycle. `adrmap check` points at the files to fix.

In a [monorepo](monorepo.md) the history crosses packages: a package ADR superseded by a
project-wide one, or the other way round, shows up with its `package/id`. The links are the same as
the *Supersedes* and *Superseded by* links on the [website](website.md).

For `{"adr": "use-postgres"}` in a project where Postgres replaced MySQL and was replaced by
CockroachDB:

```json
{
  "adr": "20260601-use-postgres",
  "current": ["20260901-use-cockroachdb"],
  "nodes": [
    {"id": "20260101-use-mysql", "title": "Use MySQL", "status": "superseded",
     "date": "2026-01-01", "package": null, "supersedes": [],
     "superseded_by": ["20260601-use-postgres"], "queried": false, "current": false, "...": "..."},
    {"id": "20260601-use-postgres", "title": "Use Postgres", "status": "superseded",
     "date": "2026-06-01", "package": null, "supersedes": ["20260101-use-mysql"],
     "superseded_by": ["20260901-use-cockroachdb"], "queried": true, "current": false, "...": "..."},
    {"id": "20260901-use-cockroachdb", "title": "Use CockroachDB", "status": "accepted",
     "date": "2026-09-01", "package": null, "supersedes": ["20260601-use-postgres"],
     "superseded_by": [], "queried": false, "current": true, "...": "..."}
  ],
  "edges": [
    {"from": "20260601-use-postgres", "to": "20260101-use-mysql"},
    {"from": "20260901-use-cockroachdb", "to": "20260601-use-postgres"}
  ],
  "warning": null,
  "skipped": []
}
```

(`"...": "..."` stands for `tags`, `deciders` and `path`.) The text content is
`20260601-use-postgres: 3 ADRs in its supersede history, in force: 20260901-use-cockroachdb`.

## Where it looks for the project

`adrmap mcp` starts from its working directory and goes up to the nearest directory with an
`adrmap.toml`, so it works when the agent starts it in the repository root or in a subdirectory.
`adrmap mcp --root <dir>` sets the project explicitly. Without an `adrmap.toml` the server still
starts, and the tools answer `no adrmap.toml found from <dir> upwards; run adrmap init`.

## Connecting an agent

The examples run `adrmap` from the `PATH` ([Installation](installation.md)). Without an installed
adrmap, use `npx` instead: command `npx`, arguments `-y adrmap mcp`.

### Claude Code

```sh
claude mcp add adrmap -- adrmap mcp
# or without installing adrmap:
claude mcp add adrmap -- npx -y adrmap mcp
```

This adds the server for you, in this project. With `--scope project` (before the name:
`claude mcp add --scope project adrmap -- adrmap mcp`) it is written to `.mcp.json` in the
repository, for the whole team; Claude Code asks each user to approve it once. Check it with
`claude mcp list`, or `/mcp` inside Claude Code. Then ask, for example: *"List the accepted ADRs in
this repo"* or *"Is there an ADR about how we use Postgres?"*.

### Codex

In `~/.codex/config.toml`:

```toml
[mcp_servers.adrmap]
command = "adrmap"
args = ["mcp"]
```

### Cursor

In `.cursor/mcp.json` of the repository (or `~/.cursor/mcp.json` for every project):

```json
{
  "mcpServers": {
    "adrmap": {
      "command": "adrmap",
      "args": ["mcp"]
    }
  }
}
```

### VS Code / GitHub Copilot

In `.mcp.json` at the workspace root (or `~/.copilot/mcp-config.json` for every project):

```json
{
  "mcpServers": {
    "adrmap": {
      "type": "stdio",
      "command": "adrmap",
      "args": ["mcp"]
    }
  }
}
```

Older VS Code setups use `.vscode/mcp.json` with a top-level `servers` key instead of `mcpServers`;
the server entry is the same.

### Any other MCP client

Start `adrmap mcp` as a stdio server in the repository (or pass `--root <dir>`). To try it by hand,
use the MCP Inspector:

```sh
npx @modelcontextprotocol/inspector adrmap mcp
```
