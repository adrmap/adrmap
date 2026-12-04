---
title: Extract the ledger into its own service
status: accepted
date: 2026-02-16
tags: [architecture, database, reliability]
deciders: [Lukas Brandt, Priya Raman, Tomasz Wierzbicki, Amara Okafor, Ingrid Solberg]
supersedes: [20250616-build-the-core-as-a-modular-monolith]
---

## Context and Problem Statement

[The modular monolith](../../../../docs/adr/20250616-build-the-core-as-a-modular-monolith.md) named
three signals for revisiting it: a module that needs its own release cadence, a module that needs its
own scaling, and a team of more than 20 engineers. In February 2026 all three apply, and all three
point at the ledger.

- **Release cadence.** The ledger team (4 engineers) changes safeguarding reports and accounting rules
  that finance and the auditor must sign off. Those changes wait for audit windows, often several
  weeks. The payments team (7 engineers) ships product changes every week. In January two releases
  were held back because a ledger change was not yet approved.
- **Load.** Ledger writes are 6 entries per payment plus the balance updates. At 1.1 million payments
  a month the ledger accounts for 61 % of the core database's write IOPS. The month-end safeguarding
  report runs for 40 minutes and in January pushed p99 API latency from 190 ms to 1.3 s while it ran.
- **People.** We are 23 engineers in five teams, all deploying one binary.

Meanwhile the module boundaries have held: the nightly cross-schema query check has been empty since
October 2025, and the ledger is only called through its public crate API from two places
(payments capture and payouts).

Should we extract the ledger, and how, without losing the guarantees the monolith gave us for free?

## Decision Drivers

- Ledger correctness must not drop during or after the move: zero unexplained balance differences
- Ledger and payments must be releasable independently
- Ledger load must not affect API latency
- The move must be reversible until the final cutover
- It should take weeks, not quarters

## Considered Options

1. Extract the ledger into its own service with its own PostgreSQL database; it books journals by
   consuming payment and payout events, and serves balances over an internal API
2. Keep the monolith; move ledger tables to a separate database cluster but still call it in-process
3. Keep everything as it is; scale the database vertically and move the month-end report to a replica

## Decision Outcome

Chosen option: **1, a separate ledger service**, because it is the only option that addresses release
cadence, load and team autonomy together, and the event backbone it needs is being built anyway
([Adopt Kafka as the event backbone](../../../../docs/adr/20260202-adopt-kafka-as-the-event-backbone.md)).

```mermaid
flowchart TB
    subgraph before [Before: one transaction]
        direction LR
        api1[API] --> core1[quaybridge-core<br/>payments + ledger + payouts]
        core1 --> db1[(core DB<br/>payments, ledger, payouts schemas)]
    end
    subgraph after [After: events and an internal API]
        direction LR
        api2[API] --> pay[payments + payouts<br/>quaybridge-core]
        pay --> db2[(core DB)]
        pay -- "payment.*, payout.* events" --> k[(Kafka)]
        k --> led[ledger service]
        led --> db3[(ledger DB)]
        led -- "ledger.booking.* events" --> k
        pay -. "GET /balances (gRPC)" .-> led
    end
    before ~~~ after
```

How the ledger changes shape:

- **Writes become asynchronous.** The ledger books journals by consuming events. The journal's unique
  `event_id` already makes booking idempotent
  ([Keep a double-entry ledger with immutable entries](./20250707-keep-a-double-entry-ledger-with-immutable-entries.md)).
  It answers every booking with `ledger.booking.completed` or `ledger.booking.rejected`.
- **Reads go through an API.** Payouts asks the ledger for available balances over gRPC
  (`ledger.v1.Balances/Get`), with a read-your-writes token: the payouts service passes the last event
  offset it produced and the ledger waits until it has consumed up to that offset (at most 2 s) before
  answering.
- **The capture flow gets an owner.** Payment and booking are no longer atomic. The payments team
  will define how a capture behaves when the ledger rejects or does not answer; until then, rejected
  bookings page the ledger on-call.

Migration, reversible until step 5:

1. Ledger crate gets its own binary, still reading and writing the core database (no behaviour change).
2. Logical replication copies the `ledger` schema to the new ledger database.
3. The ledger service consumes events in **shadow mode**: books into its own database, while the
   monolith keeps booking in-process. A comparison job diffs every journal.
4. After 14 days with zero differences, payouts reads balances from the ledger service.
5. Cutover: the monolith stops booking; the ledger service becomes the only writer. Replication from
   the old schema is stopped and the old tables are made read-only.

### Consequences

- Good, because the ledger team releases on its own schedule, with finance sign-off, without holding
  back anyone else.
- Good, because ledger load, including the month-end report, runs on its own database.
- Good, because the shadow-mode comparison gives us objective evidence for the auditor that the move
  changed nothing.
- Bad, because a captured payment and its ledger entries are no longer committed together. There is a
  window, normally under a second, in which a payment is captured but not booked, and failure cases
  in which it stays that way. This is the price of the split, and it needs explicit handling.
- Bad, because balances read by payouts can lag. The read-your-writes token covers the payouts flow;
  the merchant portal shows balances "as of" a timestamp.
- Bad, because we now run two databases with their own backups, failover and capacity planning.

### Confirmation

- Shadow mode: 14 consecutive days with zero journal differences before step 4 (LED-44).
- Nightly balance recomputation and daily safeguarding reconciliation continue unchanged and must stay
  at zero differences.
- p99 API latency during the month-end report stays under 300 ms after cutover.

## Pros and Cons of the Options

### Separate ledger service

- Good, because it solves release, load and ownership together.
- Bad, because of eventual consistency between payments and the ledger.

### Separate database, still in-process

- Good, because it isolates load without changing semantics.
- Bad, because a transaction across two databases is not atomic either, so we would get the
  consistency problem without the release independence.

### Scale up and move the report to a replica

- Good, because it is cheap and immediate.
- Bad, because it buys perhaps six months of load headroom and does nothing for release cadence.

## More Information

- Supersedes the global [modular monolith decision](../../../../docs/adr/20250616-build-the-core-as-a-modular-monolith.md):
  payments, payouts and merchants remain modules of `quaybridge-core`, the ledger does not.
- Cutover completed on 2026-03-23, five weeks after this decision. Shadow mode found two differences
  in its first days, both rounding bugs in the new service's fee split, fixed before cutover (LED-51).
- How captures stay consistent across the two services:
  [Orchestrate payment capture with a saga](../../../payments/docs/adr/20260420-orchestrate-payment-capture-with-a-saga.md).
