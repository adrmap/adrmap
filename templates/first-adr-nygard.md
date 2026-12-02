---
title: Use Architecture Decision Records
status: accepted
date: {date}
tags: []
deciders: []
supersedes: []
---

## Context

We want to record the architectural decisions made on this project:
what we decided, why, and which alternatives we considered.
Decisions that live only in people's heads, chat threads or meeting notes
are hard to find later, and new team members cannot learn the reasoning behind them.

## Decision

We will use Architecture Decision Records, as described by Michael Nygard in
[Documenting Architecture Decisions](https://cognitect.com/blog/2011/11/15/documenting-architecture-decisions),
managed with [adrmap](https://github.com/adrmap/adrmap).

Each decision is a Markdown file with a YAML frontmatter in `docs/adr/`,
named `YYYYMMDD-short-title.md`. The ADRs are reviewed like code, in pull requests,
and published as a static website with `adrmap build`.

## Status

Accepted (see the `status` field of the frontmatter).

## Consequences

- Decisions are versioned together with the code they affect.
- The reasoning behind a decision is easy to find and to link to.
- Writing an ADR takes a little time for every significant decision.
