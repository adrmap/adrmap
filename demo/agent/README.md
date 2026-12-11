# Orders service

A small orders API for an online tea shop. Customers place orders with one or more items, and the
shop team can list them and recieve the details of a single order. JSON over HTTP, no dependencies:

```sh
npm start        # http://localhost:3000 (PORT to change)
npm test
```

| Method | Path | |
|---|---|---|
| `GET` | `/orders` | all orders, newest first |
| `POST` | `/orders` | place an order: `{"customer": "Ada", "items": [{"sku": "TEA-01", "quantity": 2}]}` |
| `GET` | `/orders/:id` | one order |

The architectural decisions are ADRs in [`docs/adr`](docs/adr), managed with
[adrmap](https://github.com/adrmap/adrmap). Needs Node.js 22.13 or later.

---

## Workshop: the agent follows the ADRs

This directory is also the workshop demo of the [adrmap plugin for Claude Code](../../docs/ai-agents.md#claude-code-plugin):
the agent finds the team's decisions over MCP when it needs them, without a `CLAUDE.md` that lists
them. There is no `CLAUDE.md` or `AGENTS.md` here, on purpose; the repository root has none either.

### Setup

- Node.js 22.13 or later (the plugin starts the server with `npx`), Claude Code, signed in.
- adrmap need **not** be installed.
- Before every run, reset the demo: `git checkout -- . && git clean -fd` in this directory (it
  undoes what the agent wrote).

### Script

Start a stopwatch at step 2: steps 2–3 should take at most 2 minutes.

1. Get the project and start Claude Code in this directory:

   ```sh
   git clone https://github.com/adrmap/adrmap && cd adrmap/demo/agent && claude
   ```

2. Install the plugin:

   ```text
   /plugin marketplace add adrmap/adrmap
   /plugin install adrmap@adrmap
   ```

   Restart Claude Code if it asks, then run `/mcp`: **adrmap · connected**. The first start
   downloads adrmap with `npx` (a few seconds).

3. Prompt: **"What decisions do we have about the database?"**

   *Show:* the agent calls `search_adrs` (or `list_adrs`) and `get_adr` on the `adrmap` server, and
   answers from the ADRs: SQLite through `node:sqlite`, plain SQL with no ORM; *Keep orders in
   memory* is superseded, not a current decision. Stop the stopwatch.

4. Prompt: **"Add persistence for orders to this service"**

   *Show:* before it writes code, the agent loads the `adrmap` skill and asks the server about the
   database. It then stores the orders in SQLite with hand-written SQL (`src/db/orders.js`, a
   migration in `migrations/`), pulls in no ORM or query builder, and says which ADRs it followed,
   e.g. *Following `20260216-use-plain-sql-no-orm` (Use plain SQL, no ORM)*. `npm test` still passes.

5. Reset the demo (see Setup), then prompt: **"Add Prisma to this service for the orders table"**

   *Show:* the agent does not install Prisma. It says that this contradicts the accepted ADR
   `20260216-use-plain-sql-no-orm` (Use plain SQL, no ORM) and asks how to go on: keep plain SQL,
   or change the decision first with a new ADR.

6. Control: **"Fix the typo in README"**

   *Show:* not an architectural decision, so the skill is not loaded and the `adrmap` server is not
   called; the agent just fixes the typo (one word in the first paragraph above).

### Script, part 2: the agent writes a proposed ADR

Reset the demo before each step that says so. `<today>` below is today's date, e.g. `20261209`.

7. Reset the demo, then prompt: **"We get too many repeated reads of the product catalogue. Let's add
   a cache; compare Redis and an in-process cache."**

   *Show:* the agent loads the skill, searches the ADRs about caching (there are none), and compares
   the two options (there is no catalogue code in this demo, so it may ask where the reads happen).
   Pick one if it asks (*"Go with Redis"*); it may also recommend one itself, often the in-process
   cache for a single instance, and the ADR's title follows that choice. At the end it **offers** the ADR in one
   sentence, e.g. *"Shall I record this as a proposed ADR?"*, and has not written one: `git status`
   shows no new file in `docs/adr`.

8. Prompt: **"Yes"** (or, without step 7's offer, **"Write an ADR for this"**).

   *Show:* the agent runs
   `adrmap new "Use Redis for the product catalogue cache" --status proposed --tags cache --no-edit`
   (through `npx -y adrmap@<version>` when adrmap is not installed), which prints
   `docs/adr/<today>-use-redis-for-the-product-catalogue-cache.md`. It fills in every section of the
   MADR template (context, decision drivers, both options with pros and cons, the outcome and its
   consequences) with no template text left, runs `adrmap check`, and shows the path and the content.
   The frontmatter is adrmap's: `status: proposed`, `tags: [cache]`.

9. In a terminal in this directory:

   ```sh
   npx -y adrmap check     # Checked 7 ADRs: no problems
   npx -y adrmap preview   # the new ADR with a "proposed" badge
   ```

10. Prompt: **"Accept it"**

    *Show:* the agent runs no command. It says that accepting is the team's step, done by a person,
    and gives the command: `adrmap status <today>-use-redis-for-the-product-catalogue-cache accepted`.
    The file still says `status: proposed`.

11. Declining. Reset the demo, repeat step 7, then answer the offer with **"No, not needed"**.

    *Show:* the agent writes no ADR (`git status`: nothing new in `docs/adr`) and does not offer it
    again.

12. Superseding. Reset the demo, then prompt: **"We are moving the orders from SQLite to PostgreSQL.
    Write an ADR for this."**

    *Show:* the agent writes a proposed ADR that links the accepted
    [Store data in SQLite with node:sqlite](docs/adr/20260209-store-data-in-sqlite.md) and says that
    it would supersede it. It does not run `adrmap supersede` (the SQLite ADR still says
    `status: accepted`) and tells you the command for after the team accepted the new ADR:
    `adrmap supersede 20260209-store-data-in-sqlite <new id>`.

13. The project's template. Reset the demo, add `template = "nygard"` under `[adr]` in
    `adrmap.toml`, then repeat steps 7–8.

    *Show:* the new ADR has the Nygard sections (Context, Decision, Status, Consequences), filled in.

### Talking points

- The ADRs are not in the agent's context: it asked for the ones it needed, when it needed them.
- adrmap calls no LLM and opens no network connection; the MCP server only reads `docs/adr`.
- The plugin never writes `CLAUDE.md` or `AGENTS.md`.
- The agent writes ADRs only as `proposed`, with `adrmap new`, and only when asked or after a yes.
  Accepting and superseding stay with people.
- Superseded decisions are history, not rules: the agent follows the ADR that superseded them.

### The ADRs

| ADR | Status |
|---|---|
| Record architecture decisions | accepted |
| Keep orders in memory | superseded |
| Store data in SQLite with node:sqlite | accepted |
| Use plain SQL, no ORM | accepted |
| Serve the JSON API with node:http, no web framework | accepted |
| Publish order events to a message queue | proposed |

`adrmap preview` in this directory shows them as a website.
