---
title: Adopt Kafka as the event backbone
status: accepted
date: 2026-02-02
tags: [messaging, architecture, reliability]
deciders: [Tomasz Wierzbicki, Lukas Brandt, Priya Raman, Amara Okafor]
supersedes: [20250901-use-rabbitmq-for-asynchronous-messaging]
---

## Context and Problem Statement

On 2026-01-12 a network partition between two nodes of our RabbitMQ cluster, during the provider's
scheduled maintenance, moved the leaders of several quorum queues. Consumers on the `payouts.accrue`
queue reconnected and received about 3,100 messages a second time, interleaved with new ones. For 212
payments the refund event was applied before the capture event it belonged to. The payout module
checked the payment's state, as [the RabbitMQ ADR](./20250901-use-rabbitmq-for-asynchronous-messaging.md)
required, but read it from a replica that lagged by a few seconds. Seller balances were wrong by a
total of €48,300 for nine hours until the nightly reconciliation flagged them and we corrected them by
hand (INC-2026-004). No money left the wrong account, but only because the payout run happened later.

The incident exposed the limits we accepted in September 2025, at a time when they are starting to
matter more:

- **Ordering.** We need per-payment ordering guarantees from the broker, not from every consumer
  re-checking state.
- **Replay.** We are about to extract the ledger into its own service (LED-40). It needs to rebuild its
  view from the history of payment events, and RabbitMQ deletes a message once it is acknowledged.
- **More consumers.** Risk wants to score payments in near real time and the data team wants events in
  the warehouse. With RabbitMQ every new consumer needs a new queue and binding, and only sees events
  from the moment it was created.
- **Volume.** We process 1.1 million payments a month, about 11 million events. Peak during the
  January sales was 450 events per second, and the 2026 plan reaches roughly ten times that.

Which event infrastructure should the platform use from here?

## Decision Drivers

- Per-key ordering guaranteed by the broker
- Replay of at least 30 days of history for new or rebuilt consumers
- Independent consumers that do not affect each other or the producers
- Something the platform team (now four people) can operate, or better, that someone else operates
- A migration that does not need a big-bang cutover

## Considered Options

1. Managed Apache Kafka, events keyed by aggregate ID, Protobuf schemas in a schema registry
2. RabbitMQ Streams (stay on RabbitMQ, use its append-only stream queues)
3. NATS JetStream, self-hosted on Kubernetes
4. Stay on RabbitMQ classic and quorum queues, fix ordering in consumers

## Decision Outcome

Chosen option: **1, managed Kafka**, because it is the only option that gives us per-key ordering,
long retention and independent consumer groups with mature tooling, operated by the provider.

```mermaid
flowchart LR
    subgraph producers
        pay[payments]
        led[ledger]
        mer[merchants]
    end
    subgraph kafka [Kafka, 3 brokers, 3 AZs]
        t1[payments.payment.v1<br/>24 partitions, key = payment_id]
        t2[ledger.balance.v1<br/>24 partitions, key = account_id]
        t3[merchants.seller.v1<br/>12 partitions, compacted]
    end
    pay --> t1
    led --> t2
    mer --> t3
    t1 --> led
    t1 --> wh[webhooks]
    t1 --> risk[risk scoring]
    t1 --> dw[(warehouse sink)]
    t2 --> po[payouts]
    t3 --> po
```

- **Topics** are named `<domain>.<aggregate>.v<major>` and keyed by the aggregate ID, so all events of
  one payment land in one partition, in order.
- **Retention** is 30 days for event topics; reference data topics (`merchants.seller.v1`) are
  compacted, so they always hold the latest state of every seller.
- **Schemas** are Protobuf, registered in the schema registry with `BACKWARD_TRANSITIVE`
  compatibility. A breaking change is a new topic version (`v2`) with a migration period.
- **Delivery** is at-least-once. Consumers commit offsets after their own transaction commits and
  deduplicate by event ID, as they already do.
- **Webhook retries** move out of the broker: the webhook service stores delivery attempts in its own
  table and schedules retries from there. This removes the TTL-queue topology that was the hardest
  part of the RabbitMQ setup to operate.
- **Migration**: producers dual-publish to RabbitMQ and Kafka from mid-February; consumers move one by
  one; RabbitMQ is switched off when its queues have been empty for two weeks. Target: end of April
  2026.

### Consequences

- Good, because ordering per payment is now a broker guarantee. The class of bug behind INC-2026-004
  cannot happen for consumers that process a partition sequentially.
- Good, because the ledger service, risk scoring and the warehouse each have their own consumer group
  and can replay up to 30 days.
- Good, because the event log, together with the outbox history, is a strong audit trail.
- Bad, because the managed cluster costs about €3,900 a month (3 brokers, tiered storage), against
  €650 for RabbitMQ. We consider this acceptable for the guarantees it buys.
- Bad, because a consumer that processes a partition sequentially is only as fast as its slowest
  message. A stuck message blocks a whole partition, so poison messages must be parked quickly. We use
  a per-consumer parking topic after 5 attempts and alert on any message parked.
- Bad, because the outbox poller in the payments module now feeds two brokers during the migration,
  adding load to a component that already caused INC-2025-031. We accept this for the migration window
  and will address the poller separately.

### Confirmation

- No consumer depends on RabbitMQ after 2026-04-30 (tracked in PLAT-158).
- Consumer lag per group is a dashboard and an alert (more than 60 seconds for `ledger`, more than 5
  minutes for the warehouse sink).
- A replay drill in staging rebuilds the ledger's read model from 30 days of events before the ledger
  extraction goes live.

## Pros and Cons of the Options

### Managed Kafka

- Good, because of ordering, retention, consumer groups and a large ecosystem (connectors, schema
  registry, change data capture).
- Bad, because of higher cost and the partition-blocking behaviour described above.

### RabbitMQ Streams

- Good, because we keep one broker and our existing operational knowledge.
- Bad, because single active consumer per stream is needed for ordering, which limits parallelism to
  one consumer per stream unless we build our own partitioning (super streams were still maturing in
  the managed offering we use).
- Bad, because the connector ecosystem we need for the warehouse and for change data capture is much
  smaller.

### NATS JetStream

- Good, because it is lightweight and fast, with subject-based ordering.
- Bad, because there is no managed offering in our cloud region, so the four-person platform team
  would operate a stateful cluster that holds money-moving events.

### Stay on RabbitMQ, fix ordering in consumers

- Good, because there is no migration.
- Bad, because every consumer has to get ordering right on its own, which INC-2026-004 showed is not
  realistic.
- Bad, because it does not give us replay.

## More Information

- Postmortem: [INC-2026-004, out-of-order payout accruals after a broker partition](https://wiki.quaybridge.example/postmortems/inc-2026-004).
- Load test results (5,000 events per second sustained for 4 hours, p99 end-to-end latency 180 ms):
  PLAT-149.
- The ledger extraction that relies on replay:
  [Extract the ledger into its own service](../../packages/ledger/docs/adr/20260216-extract-the-ledger-into-its-own-service.md).
- The outbox poller's load is addressed in
  [Stream domain events with change data capture](./20260511-stream-domain-events-with-change-data-capture.md).
