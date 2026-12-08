---
title: Store data in SQLite with node:sqlite
status: accepted
date: 2026-02-09
tags: [database, persistence, infrastructure]
deciders: [Ana Souza, Ben Okafor, Chloé Martin]
supersedes: [20260112-keep-orders-in-memory]
---

## Context and Problem Statement

The prototype keeps orders in memory ([Keep orders in memory](20260112-keep-orders-in-memory.md)),
so they are lost on every restart. The service runs as one instance on one VM, with a few thousand
orders a day. Which database do we use?

## Considered Options

- PostgreSQL
- SQLite, through Node's built-in `node:sqlite` module
- A JSON file

## Decision Outcome

Chosen option: **SQLite through `node:sqlite`** (Node.js 22.13 or later). The database is one file,
`data/orders.db` (path from the `DATABASE_PATH` environment variable), opened once at startup with
`DatabaseSync`. Tests use `:memory:`.

### Consequences

- Good: no database server to run, no npm dependency, backups are a file copy.
- Good: plenty for one instance at this volume.
- Bad: one writer at a time, and only one instance; moving to PostgreSQL means a new ADR.
