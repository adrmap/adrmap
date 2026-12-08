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
| `list_adrs` | `limit` (optional, default 50) | `total`, `adrs` (newest first), `skipped` |
| `get_adr` | `adr`: the ADR reference | the metadata of the ADR and its full Markdown `body` |

Every ADR comes with `id`, `title`, `status`, `date` (YYYY-MM-DD), `tags`, `deciders`, `package`
(`null` outside a [monorepo](monorepo.md) package), `path` (relative to the project root),
`supersedes` and `superseded_by` (ids of other ADRs). In a monorepo the ADRs of every package are
listed, and their `id` is `package/id`.

`get_adr` takes the same references as `adrmap status`: the full id (`20261201-use-postgres`), the
slug (`use-postgres`), a unique part of the id (`postgres`) or `package/id`. An unknown or ambiguous
reference is a tool error with the same message as on the command line (`ADR not found: oracle`, or
`ambiguous ADR reference ..., candidates: ...`).

Invalid ADRs (e.g. `status: foo`) are left out of `adrs`, and listed in `skipped` with the file and
the reason, so the agent can tell you about them. `adrmap check` shows the same problems.

The results are structured JSON (`structuredContent`, with an output schema in `tools/list`) plus a
one-line text, such as `24 ADRs (1 skipped)`, for clients that read only the text.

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
this repo"*.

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
