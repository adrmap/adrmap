---
title: Use plain SQL, no ORM
status: accepted
date: 2026-02-16
tags: [database, persistence, dependencies]
deciders: [Ana Souza, Ben Okafor, Chloé Martin]
---

## Context and Problem Statement

With a real database ([Store data in SQLite with node:sqlite](20260209-store-data-in-sqlite.md))
the service needs a data access layer. Do we use an ORM or a query builder, or write SQL ourselves?

## Decision Drivers

- The schema is small: a handful of tables.
- We want to read and tune the exact queries that run.
- Every dependency is code we have to update and audit.

## Considered Options

- An ORM (Prisma, TypeORM, Sequelize, Drizzle)
- A query builder (Knex)
- Plain SQL

## Decision Outcome

Chosen option: **plain SQL**. No ORM and no query builder.

- Data access lives in one module per table under `src/db/` (e.g. `src/db/orders.js`), with
  functions such as `insertOrder(db, order)` and `findOrder(db, id)`.
- Queries are hand-written SQL with placeholders (`?`), run through prepared statements
  (`db.prepare(sql).run(...)`); never build SQL from strings with user input.
- The schema is created by numbered SQL files in `migrations/` (`001-create-orders.sql`, ...),
  applied in order at startup and recorded in a `migrations` table.

### Consequences

- Good: the SQL that runs is the SQL in the code; no generated client, no extra build step.
- Good: no dependency for data access.
- Bad: mapping rows to objects and writing migrations is our job.
