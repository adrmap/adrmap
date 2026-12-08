---
title: Build the core as a modular monolith on PostgreSQL
status: superseded
date: 2025-06-16
tags: [architecture, database]
deciders: [Amara Okafor, Lukas Brandt, Priya Raman, Tomasz Wierzbicki]
---

## Context and Problem Statement

We have nine engineers and roughly 13 weeks until the first pilot merchants take real payments in
September 2025. The platform has to accept card and SEPA payments on behalf of marketplaces, keep an
exact ledger of who is owed what, and pay sellers out on a schedule. How should we structure the
backend so that we ship the pilot on time without painting ourselves into a corner when volume and
the team grow?

Expected load is modest for the first year: the three pilot merchants together process about 60,000
payments a month today with their current provider, and our business plan assumes 1–2 million a month
by mid-2026. Peak traffic is around 15 payments per second during sales events. Every payment touches
three areas that must agree with each other: the payment itself, the ledger, and the payout schedule.

![System context at launch: marketplaces and their buyers on one side, the acquirer, the SEPA bank and the card vault on the other, the Quaybridge core in the middle](./img/system-context-2025.svg)

## Decision Drivers

- **Time to pilot.** Anything that does not help us move money correctly by September is a cost.
- **Correctness of money movement.** A payment, its ledger entries and the payout obligation must be
  committed atomically. Losing or duplicating one of them is an incident with real money attached.
- **Team size.** Nine people cannot run a service mesh, a message broker, and five deployment
  pipelines while also building the product.
- **Room to split later.** The ledger in particular is likely to need its own scaling and release
  cadence once volume grows.

## Considered Options

1. A modular monolith: one Rust binary, one PostgreSQL database, modules with enforced boundaries
2. Microservices from day one: payments, ledger, payouts and merchants as separate services
3. A classic layered monolith without module boundaries

## Decision Outcome

Chosen option: **1, a modular monolith**, because it is the only option that gives us atomic
transactions across payments, ledger and payouts while keeping the boundaries we will need when we
split.

The service is a single Rust binary (`quaybridge-core`, axum + sqlx + tokio) backed by one PostgreSQL
16 cluster. It is organised as a Cargo workspace with one crate per module:

```mermaid
flowchart LR
    api[api: HTTP, auth, idempotency] --> payments
    api --> merchants
    payments --> ledger
    payouts --> ledger
    payments --> merchants
    payouts --> merchants
    subgraph core [quaybridge-core, one process]
        api
        payments
        payouts
        ledger
        merchants
    end
    core --> pg[(PostgreSQL 16)]
```

The rules that keep the modules honest:

- Each module owns a PostgreSQL **schema** (`payments`, `ledger`, `payouts`, `merchants`). A module
  never reads or writes another module's tables; it calls that module's public Rust API.
- Cross-module calls take a `&mut Transaction` so they join the caller's database transaction. This
  is the whole point of the monolith: capturing a payment and booking its ledger entries is one
  `COMMIT`.
- `cargo deny` and a small workspace lint fail the build when a crate depends on another module's
  internals. The allowed dependency graph is the diagram above.

### Consequences

- Good, because one deployment, one database and one set of dashboards is something two people on
  the platform side can operate.
- Good, because atomic transactions across modules remove a whole class of consistency bugs at a
  stage where we have no tooling to detect them.
- Good, because the module boundaries and per-schema ownership make a later extraction mechanical
  rather than archaeological.
- Bad, because every module shares one release. A risky change in payouts blocks a fix in payments.
  We will release on a fixed weekly schedule to keep this predictable (see
  [Ship the monolith on a weekly release train](./20250630-ship-the-monolith-on-a-weekly-release-train.md)).
- Bad, because the modules share one connection pool and one Postgres database. A slow ledger query
  can starve payment requests. We set per-module pool limits from the start (payments 40, ledger 20,
  payouts 10, merchants 10 connections).
- Bad, because the "no cross-schema joins" rule is easy to break under deadline pressure, and every
  violation makes the eventual split harder.

### Confirmation

- The workspace lint runs in CI on every pull request.
- A nightly job lists every SQL statement in the `pg_stat_statements` view that references more than
  one schema. The list must stay empty; entries are triaged in the weekly architecture sync.
- We revisit this decision when any of the following happens: a module needs a release cadence the
  weekly train cannot give it, a module's load profile needs separate scaling, or the team passes 20
  engineers.

## Pros and Cons of the Options

### Modular monolith

- Good, because of atomic transactions and a single deployment.
- Good, because boundaries are explicit and checked.
- Neutral, because it needs discipline that a plain monolith does not ask for.
- Bad, because of the shared release and the shared database resources.

### Microservices from day one

- Good, because services can be released and scaled independently.
- Good, because ownership would be clear once we have several teams.
- Bad, because payment, ledger and payout consistency would need sagas or distributed transactions
  before we have a single customer. We estimated six to eight extra weeks for the messaging and
  reconciliation work alone.
- Bad, because nine people would spend a large part of their time on deployment, service discovery
  and tracing instead of the product.

### Layered monolith without module boundaries

- Good, because it is the fastest to start.
- Bad, because every shortcut becomes a dependency, and in our experience these codebases are
  impossible to split without a rewrite.

## More Information

- Store of record: PostgreSQL 16, managed, with point-in-time recovery and a synchronous standby in a
  second availability zone. We picked Postgres over MySQL for transactional DDL, `CHECK` constraints
  and row-level security, which the ledger design relies on
  (see [Keep a double-entry ledger with immutable entries](../../packages/ledger/docs/adr/20250707-keep-a-double-entry-ledger-with-immutable-entries.md)).
- Architecture discussion notes: PLAT-14, PLAT-17.
- **Superseded in February 2026** when we extracted the ledger, at 1.1 million payments a month and
  23 engineers: [Extract the ledger into its own service](../../packages/ledger/docs/adr/20260216-extract-the-ledger-into-its-own-service.md).
  The module boundaries paid off; the extraction took five weeks instead of the quarter we feared.
