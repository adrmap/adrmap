---
title: Use RabbitMQ for asynchronous messaging
status: superseded
date: 2025-09-01
tags: [messaging, infrastructure]
deciders: [Tomasz Wierzbicki, Priya Raman, Lukas Brandt]
---

## Context and Problem Statement

Two weeks before the pilot, several things the core does no longer fit in a request:

- **Merchant webhooks.** Every payment state change (authorised, captured, failed, refunded) must be
  delivered to the merchant's webhook URL, with retries for up to three days when the merchant's
  endpoint is down.
- **Acquirer callbacks.** Asynchronous results for 3-D Secure and SEPA Direct Debit arrive minutes to
  days later and must be processed exactly once.
- **Payout preparation.** Every night we compute seller balances and prepare SEPA credit transfer
  files, which takes 2 to 20 minutes depending on the merchant.

Today the first two are done inline or in `tokio::spawn` tasks, which are lost on every deployment.
In the last staging soak test, 41 of 12,000 webhooks were never sent because the pod restarted. We need
a durable queue. Which broker should we use?

The volume is small: we expect about 10 events per payment and at most 150 events per second at the
pilot's peak. The platform team is two people, and whatever we pick they will run.

## Decision Drivers

- **Durability**: a message accepted by the broker must survive a broker or consumer restart.
- **Delayed retries** with backoff for webhooks, without building a scheduler.
- **Operational load** for a two-person platform team.
- **Fit with the monolith**: producers and consumers are modules of the same binary for now.
- **Time**: it must be in production for the pilot on 2025-09-15.

## Considered Options

1. RabbitMQ 3.13 (managed by our cloud provider), with quorum queues
2. Apache Kafka (managed)
3. A PostgreSQL-backed job queue (`SELECT … FOR UPDATE SKIP LOCKED`)

## Decision Outcome

Chosen option: **1, RabbitMQ with quorum queues**, because it gives us durable work queues with
per-message acknowledgement, dead-lettering and delayed retries out of the box, and the managed
offering has a three-node cluster we do not have to operate ourselves.

Topology for the pilot:

```mermaid
flowchart LR
    core[quaybridge-core] -- publish --> ex{{payments.events<br/>topic exchange}}
    ex -- "payment.*" --> wh[webhooks.deliver<br/>quorum queue]
    ex -- "payment.captured" --> po[payouts.accrue<br/>quorum queue]
    wh -- nack --> retry[webhooks.retry<br/>TTL 30 s … 6 h] -- expired --> ex
    wh -- "after 18 attempts" --> dlq[(webhooks.dead)]
    acq[acquirer callbacks] --> cb[acquirer.callbacks<br/>quorum queue]
```

- Publishers use publisher confirms; a message counts as sent only after the broker confirms it.
- Consumers acknowledge only after their database transaction commits, so a crash causes a
  redelivery, never a loss. Consumers must therefore be idempotent.
- Retries use per-attempt TTL queues that dead-letter back into the exchange (30 s, 2 min, 10 min,
  1 h, then 6 h up to 18 attempts, about three days in total).

We know that publishing after the database commit can still lose a message if the process dies in
between. We will close that gap with a transactional outbox in the payments module; that design is a
separate decision (PAY-88).

### Consequences

- Good, because webhooks and callbacks survive deployments and crashes.
- Good, because the managed service gives us a three-node cluster, upgrades and backups.
- Good, because the team already knows RabbitMQ; no training needed before the pilot.
- Bad, because RabbitMQ queues are work queues: once a message is acknowledged it is gone. We cannot
  replay events into a new consumer, and the broker is not an audit log.
- Bad, because ordering is only guaranteed within a single queue with a single consumer. With
  several consumers, `payment.captured` and `payment.refunded` for the same payment can be processed
  out of order. Consumers must check the payment's current state before acting.
- Bad, because the retry topology is clever. Clever infrastructure is hard to debug at 3 a.m.

### Confirmation

- Soak test before the pilot: 48 hours at 200 events per second with random pod restarts; zero lost
  webhooks.
- Dashboard and alerts on queue depth, unacknowledged messages and dead-letter queue growth.
- We will revisit when we need replay, when ordering issues appear in production, or above 1,000
  events per second.

## Pros and Cons of the Options

### RabbitMQ with quorum queues

- Good, because of mature work-queue semantics, dead-lettering, managed hosting.
- Bad, because there is no replay and only limited ordering.

### Kafka

- Good, because of replay, ordering per partition key and use as an event log.
- Bad, because delayed retries need extra topics and consumer logic.
- Bad, because at our volume a managed cluster costs about four times as much (quoted €2,100 vs €520
  per month) and the platform team has not run Kafka in production.

### PostgreSQL-backed job queue

- Good, because jobs can be enqueued in the same transaction as the business change, which removes
  the publish-after-commit gap entirely.
- Good, because there is no new infrastructure.
- Bad, because webhook retries and fan-out to several consumers would be our own code, and polling
  load lands on the database that also serves payments.

## More Information

- Soak test results: PLAT-41.
- **Superseded in February 2026** after a broker partition caused out-of-order ledger updates in
  production (INC-2026-004):
  [Adopt Kafka as the event backbone](./20260202-adopt-kafka-as-the-event-backbone.md).
