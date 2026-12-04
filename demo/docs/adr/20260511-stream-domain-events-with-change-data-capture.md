---
title: Stream domain events with change data capture
status: accepted
date: 2026-05-11
tags: [messaging, database, reliability, performance]
deciders: [Priya Raman, Lukas Brandt, Tomasz Wierzbicki, Mateo Álvarez]
supersedes: [payments/20251006-publish-events-with-a-polling-outbox]
---

## Context and Problem Statement

Every service that publishes events writes them to an outbox table in the same transaction as the
business change, as the payments module has done since
[Publish events with a polling outbox](../../packages/payments/docs/adr/20251006-publish-events-with-a-polling-outbox.md).
A poller reads new rows, publishes them and marks them as sent. This guarantees that an event is
published if and only if its transaction commits, and we want to keep that guarantee.

The poller itself has become a problem:

- **Latency.** The poller runs every 500 ms with a batch of 500 rows. At April's peak of 1,900 events
  per second it fell behind by up to 40 seconds; p99 publish latency for the month was 6.2 seconds.
  The ledger consumes these events, so merchants saw balances in the portal lag behind payments.
- **Database load.** Polling, updating `published_at` and the cleanup job account for 18 % of the
  payments database's write IOPS and generate dead tuples that autovacuum struggles with during
  sales peaks. This contention was the root cause of INC-2025-031.
- **Copies.** The ledger and merchants services have now copied the poller code. Three copies of a
  subtle component, each with its own small differences in retry behaviour.
- **Kafka migration.** During the move to Kafka the poller had to publish to two brokers, which made
  the latency worse ([Adopt Kafka as the event backbone](./20260202-adopt-kafka-as-the-event-backbone.md)).

Payments volume is 3.9 million a month and growing about 25 % a month. How should events get from the
outbox tables to Kafka?

## Decision Drivers

- Keep the transactional guarantee: no event without a commit, no commit without an event
- p99 latency from commit to Kafka under 1 second at 5× today's peak
- Remove the write load that publishing puts on the service databases
- One shared, well-understood mechanism instead of one poller per service
- Per-aggregate ordering preserved into Kafka

## Considered Options

1. Change data capture on the outbox tables with Debezium (Kafka Connect) and the outbox event router
2. Keep the poller, tune it, and move it into a shared library
3. Drop the outbox and publish directly to Kafka with Kafka transactions after the database commit

## Decision Outcome

Chosen option: **1, Debezium on the outbox tables**, because it reads committed changes from the
PostgreSQL write-ahead log in commit order, with no polling queries and no updates to the outbox rows,
and it is the same mechanism for every service.

```mermaid
flowchart LR
    subgraph svc [payments service]
        h[request handler] -- "one transaction" --> db[(payments DB<br/>payments.payment +<br/>payments.outbox)]
    end
    db -- "WAL via pgoutput<br/>publication outbox_pub" --> dbz[Debezium connector<br/>Kafka Connect]
    dbz -- "EventRouter SMT<br/>key = aggregate_id" --> k[(payments.payment.v1)]
    k --> led[ledger]
    k --> wh[webhooks]
    k --> risk[risk scoring]
```

The outbox table keeps its shape, so services only stop running the poller. On the database side we
publish only the outbox table, and we no longer need to mark rows as published; a partition-drop job
removes old rows:

```sql
-- Migration 0142: expose the outbox to logical replication.
-- The outbox has been partitioned by day since migration 0139; publish changes under the
-- parent table's name.
CREATE PUBLICATION outbox_pub FOR TABLE payments.outbox
    WITH (publish = 'insert', publish_via_partition_root = true);

-- Debezium only needs inserts. Rows are dropped by daily partition after 3 days.
ALTER TABLE payments.outbox DROP COLUMN published_at;
```

The connector configuration, managed in Git and applied by the platform's Kafka Connect operator:

```yaml
name: payments-outbox
config:
  connector.class: io.debezium.connector.postgresql.PostgresConnector
  plugin.name: pgoutput
  publication.name: outbox_pub
  slot.name: payments_outbox
  table.include.list: payments.outbox
  tombstones.on.delete: false
  transforms: outbox
  transforms.outbox.type: io.debezium.transforms.outbox.EventRouter
  transforms.outbox.table.field.event.id: event_id
  transforms.outbox.table.field.event.key: aggregate_id
  transforms.outbox.route.by.field: topic
  transforms.outbox.route.topic.replacement: "${routedByValue}"
  heartbeat.interval.ms: 10000
```

### Consequences

- Good, because publishing no longer writes to the service databases. On the staging load test, write
  IOPS on the payments database fell by 17 % and autovacuum stopped falling behind.
- Good, because p99 commit-to-Kafka latency in the load test was 210 ms at 9,500 events per second,
  five times April's peak.
- Good, because events reach Kafka in commit order per table, and the event router keys them by
  aggregate, so per-payment ordering carries through.
- Good, because the three poller copies are deleted. New services get publishing by adding a table to
  a publication and a connector definition.
- Bad, because a logical replication slot retains WAL until the connector confirms it. If the
  connector stops for hours, WAL accumulates on the primary and can fill the disk. We alert when a
  slot retains more than 20 GB and have a runbook to drop and recreate it, which means re-snapshotting.
- Bad, because replication slots do not fail over with the primary on PostgreSQL 16. After a failover
  the connector must be restarted against a new slot, and events committed between the last
  confirmed position and the failover may be published twice. Consumers already deduplicate by event
  ID, so this is a latency problem rather than a correctness one. We will revisit on PostgreSQL 17,
  which can synchronise failover slots.
- Bad, because Kafka Connect is another stateful system for the platform team, and debugging a stuck
  connector needs knowledge most service engineers do not have yet.

### Confirmation

- All three services publish through Debezium and the poller code is deleted by 2026-07-15 (PLAT-201).
- Dashboard and alerts: commit-to-Kafka latency (p99 under 1 s), retained WAL per slot, connector
  task state.
- A failover drill in staging confirms that no event is lost and duplicates are absorbed.

## Pros and Cons of the Options

### Debezium on the outbox tables

- Good, because of low latency, no polling load and commit ordering.
- Bad, because of replication slot management and another stateful component.

### Tuned poller in a shared library

- Good, because there is no new infrastructure, and a shared library would remove the copies.
- Bad, because the load test reached only 3,100 events per second before the poller's own queries
  became the bottleneck, short of our target.
- Bad, because the write load on the service databases stays.

### Publish directly with Kafka transactions

- Good, because it removes the outbox table entirely.
- Bad, because a Kafka transaction and a PostgreSQL transaction cannot commit atomically. Either we
  publish events for rolled-back changes, or we lose events when the process dies after the database
  commit. This is the exact gap the outbox exists to close.

## More Information

- This ADR supersedes the payments package's polling outbox decision and applies to every service
  that publishes events.
- Load test report: PLAT-196. Runbook for replication slots: `runbooks/postgres-replication-slots.md`.
- Related incident: [INC-2025-031](https://wiki.quaybridge.example/postmortems/inc-2025-031).
