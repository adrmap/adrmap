---
title: Publish events with a polling outbox
status: superseded
date: 2025-10-06
tags: [messaging, database, reliability]
deciders: [Priya Raman, Lukas Brandt]
---

## Context

The payments module publishes an event to RabbitMQ for every state change of a payment
([Use RabbitMQ for asynchronous messaging](../../../../docs/adr/20250901-use-rabbitmq-for-asynchronous-messaging.md)).
It does so after the database transaction commits. If the process dies between the commit and the
publish, the event is lost: the payment is captured, but the merchant never gets a webhook and the
payout module never accrues the seller's share.

This is not theoretical. In the first three weeks of the pilot we found 7 captured payments without a
`payment.captured` event, all of them during deployments. Each one was found by the merchant, not by
us. We fixed them by hand.

Publishing *before* the commit has the opposite problem: an event for a change that is then rolled
back. Two-phase commit between PostgreSQL and RabbitMQ is not available.

Volume today: about 25,000 payments a week, 10 events each, peaking at 40 events per second.

## Decision

We will use a transactional outbox in the payments module, published by a poller.

- Every state change writes its event to `payments.outbox` **in the same transaction** as the change.
  If the transaction rolls back, so does the event.
- A poller task in the core reads unpublished rows in insertion order, publishes them with publisher
  confirms, and marks them published. Several replicas of the core may run the poller; `SKIP LOCKED`
  keeps them from publishing the same row at the same time.
- Publishing is at-least-once. If the poller dies after publishing but before marking the row, the
  event is published again. Consumers deduplicate by event ID, which they must do anyway.
- A cleanup job deletes published rows older than 7 days.

```sql
CREATE TABLE payments.outbox (
    id            bigint      GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    event_id      uuid        NOT NULL UNIQUE,
    aggregate_id  uuid        NOT NULL,           -- the payment ID
    topic         text        NOT NULL,           -- routing key, e.g. payment.captured
    payload       jsonb       NOT NULL,
    traceparent   text,
    created_at    timestamptz NOT NULL DEFAULT now(),
    published_at  timestamptz
);
CREATE INDEX outbox_unpublished ON payments.outbox (id) WHERE published_at IS NULL;
```

```rust
// Runs every 500 ms on each replica.
let batch = sqlx::query_as!(OutboxRow,
    "SELECT id, event_id, topic, payload, traceparent FROM payments.outbox
     WHERE published_at IS NULL ORDER BY id LIMIT 500
     FOR UPDATE SKIP LOCKED")
    .fetch_all(&mut *tx).await?;
for row in &batch {
    let payload = serde_json::to_vec(&row.payload)?;
    channel
        .basic_publish("payments.events", &row.topic, BasicPublishOptions::default(),
                       &payload, properties(row))
        .await?
        .await?; // wait for the publisher confirm
}
sqlx::query!("UPDATE payments.outbox SET published_at = now() WHERE id = ANY($1)", &ids(&batch))
    .execute(&mut *tx).await?;
tx.commit().await?;
```

## Status

Accepted on 2025-10-06. Superseded on 2026-05-11 by
[Stream domain events with change data capture](../../../../docs/adr/20260511-stream-domain-events-with-change-data-capture.md).

## Consequences

- An event is published if and only if its change commits. The missing-webhook class of bugs is gone.
- Ordering is preserved per poller batch, but with several replicas polling, two events of the same
  payment can be published by different replicas out of order. Consumers must still tolerate
  reordering until the broker gives us per-key ordering.
- The poller adds a steady query and update load to the payments database, and the `UPDATE` of every
  row creates dead tuples. At today's volume this is negligible. We will measure it monthly.
- Publish latency is between 0 and 500 ms plus the publish time, fine for webhooks and payouts.
- Other modules that need reliable events can copy this pattern; we will extract a shared crate if a
  second module needs it.

## Note on supersession (2026-05-11)

The poller met its goal: no lost events since October 2025. It did not scale with us. It caused
database contention during the November payout run (INC-2025-031), was copied by two other services
instead of being shared, and its latency reached 6 seconds at p99 in April 2026. The outbox table
stays; the poller was replaced by change data capture. The superseding ADR is a cross-cutting one
because the new mechanism is shared by every service.
