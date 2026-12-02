---
title: Use Architecture Decision Records
status: accepted
date: {date}
tags: []
deciders: []
supersedes: []
---

## Context and Problem Statement

We want to record the architectural decisions made on this project:
what we decided, why, and which alternatives we considered.
Decisions that live only in people's heads, chat threads or meeting notes
are hard to find later, and new team members cannot learn the reasoning behind them.

## Considered Options

- Architecture Decision Records (ADRs), stored as Markdown files in the repository
- A wiki page or other external documentation
- Not recording decisions

## Decision Outcome

Chosen option: **Architecture Decision Records**, managed with [adrmap](https://github.com/adrmap/adrmap).

Each decision is a Markdown file with a YAML frontmatter in `docs/adr/`,
named `YYYYMMDD-short-title.md`. The ADRs are reviewed like code, in pull requests,
and published as a static website with `adrmap build`.

### Consequences

- Good, because decisions are versioned together with the code they affect.
- Good, because the reasoning behind a decision is easy to find and to link to.
- Bad, because writing an ADR takes a little time for every significant decision.

## More Information

- [Documenting Architecture Decisions](https://cognitect.com/blog/2011/11/15/documenting-architecture-decisions) by Michael Nygard
- [Architecture decision record (ADR) examples](https://github.com/joelparkerhenderson/architecture-decision-record)
