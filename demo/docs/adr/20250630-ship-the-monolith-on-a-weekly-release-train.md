---
title: Ship the monolith on a weekly release train
status: deprecated
date: 2025-06-30
tags: [process, reliability]
deciders: [Tomasz Wierzbicki, Priya Raman, Lukas Brandt]
---

> **Deprecated on 2026-03-23.** After the ledger moved into its own service and Kafka became the
> event backbone, each service deploys on its own schedule behind feature flags and canary releases.
> No single decision replaced the train; it stopped being needed. See the note at the end.

## Context

[The core is one modular monolith](./20250616-build-the-core-as-a-modular-monolith.md), so every
change from every module goes out in the same binary. In June 2025 we deploy whenever someone merges
to `main`, which on some days means six deployments, each one restarting the process that holds open
payment requests. Two things went wrong in the last month:

- A payouts migration that took a lock on `payouts.schedule` for 40 seconds was deployed at 14:10 on
  a Friday. The payments module was unaffected, but the deployment rolled back the payments fix that
  had gone out an hour earlier, because the rollback went to the previous image instead of the
  previous migration.
- Acquirer certification requires us to tell the acquirer about changes to the authorisation request
  format in advance. Nobody could say which deployment had changed it.

We also expect to hold card data in scope for audits (only tokens, but still), which means change
records for every production release. With continuous, uncoordinated deployments, producing those
records is manual work.

The team is nine engineers and we do not yet have canary releases, automated rollback or per-module
feature flags. Building those is planned, but not before the September pilot.

## Decision

We will release the monolith once a week, on a fixed schedule:

- The release branch is cut from `main` every **Monday at 12:00 CET**. Whatever is merged by then
  ships; whatever is not waits a week.
- Monday afternoon and Tuesday morning the release candidate runs in staging, where the end-to-end
  suite (about 340 scenarios against the acquirer and bank sandboxes) must pass.
- The release goes to production on **Tuesday at 10:00 CET**, a low-traffic window for our
  merchants, and never on Fridays or in the last three days of a month (payout runs).
- A rotating release captain (one engineer per week) owns the release: they watch the dashboards for
  an hour, decide on rollbacks and write the change record. The change record is generated from the
  merged pull requests and their linked tickets.
- Hotfixes go out any time, but only for incidents, need the on-call lead's approval and get their
  own change record.
- Database migrations must be backwards-compatible with the previous release (expand, then contract
  one release later), so that rolling back the binary never requires rolling back the schema.

## Status

Accepted on 2025-06-30. Deprecated on 2026-03-23.

## Consequences

- Releases become predictable for the acquirer, for compliance and for customer support. The change
  record is a by-product rather than extra work.
- The expand/contract rule for migrations makes rollbacks safe, and it will remain a rule after the
  train is gone.
- Lead time from merge to production goes up from minutes to an average of 3.5 days. Fixes for
  non-urgent bugs wait for the train. We accept this for now and will measure it.
- Large weekly releases carry more risk than small ones. If a train fails, the whole week's work
  waits. We expect this to become the main argument against the train once we have the tooling for
  safe continuous deployment.
- The release captain rotation spreads operational knowledge across the team, which we want anyway.

## Deprecation note (2026-03-23)

The train did its job through launch and the first six months: 31 trains, 3 rolled back, no failed
releases during payout runs. By February 2026 it had become the bottleneck. With 23 engineers the
average train carried 64 pull requests, and two trains (2026-02-03 and 2026-02-17) were rolled back
because of a single change each, delaying everything else by a week.

In the meantime the conditions that made the train necessary went away:

- The ledger is its own service
  ([Extract the ledger into its own service](../../packages/ledger/docs/adr/20260216-extract-the-ledger-into-its-own-service.md)),
  and services communicate through versioned events
  ([Adopt Kafka as the event backbone](./20260202-adopt-kafka-as-the-event-backbone.md)), so a payments
  release no longer ships ledger code.
- Every service now has canary releases (5 % of traffic for 20 minutes, automatic rollback on error
  rate or p99 latency regression) and runtime feature flags.
- Change records are generated per deployment by the CD pipeline.

Each team now deploys when it is ready. The rules about expand/contract migrations, no deployments in
the last three days of a month and change records stay in force as part of the platform's deployment
policy (PLAT-212).
