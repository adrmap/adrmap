---
title: Record architecture decisions
status: accepted
date: 2026-01-05
tags: [process]
deciders: [Ana Souza, Ben Okafor]
---

## Context and Problem Statement

The orders service is small, but it will grow and change hands. Decisions about its architecture are
made in chats and pull request comments and are lost a few weeks later.

## Decision Outcome

We record every architectural decision as an ADR in `docs/adr`, managed with adrmap. A decision is
`proposed` until the team accepts it; a new ADR supersedes an old one instead of rewriting it.

### Consequences

- Good: newcomers (and coding agents) can find why the service looks the way it does.
- Bad: one more file to write per decision.
