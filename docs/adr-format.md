# ADR format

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

## Statuses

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

Change it with [`adrmap status` and `adrmap supersede`](cli.md#adrmap-status-and-adrmap-supersede).

## Templates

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

## Markdown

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

- **Links to other ADRs**: link the file of the other ADR in the same directory, e.g.
  `[Use Postgres](20261201-use-postgres.md)`. On the site the link goes to that ADR's page, and on
  GitHub to the file.

Every ADR is checked on each `check`, `build` and `preview`: see [Validation](ci-and-publishing.md#validation).
