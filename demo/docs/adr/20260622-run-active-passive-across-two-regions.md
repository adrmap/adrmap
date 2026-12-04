---
title: Run active-passive across two regions
status: accepted
date: 2026-06-22
tags: [infrastructure, reliability, compliance, cost]
deciders: [Ingrid Solberg, Tomasz Wierzbicki, Chidi Eze, Nadia Rahimi, Lukas Brandt]
---

## Context and Problem Statement

Since launch everything has run in one cloud region (Frankfurt), spread over three availability zones.
That was never an explicit decision; it was the default when nine people built the pilot, and in
hindsight it should have had an ADR.

On 2026-04-27 a networking fault inside the Frankfurt region left our managed PostgreSQL clusters
unable to complete an automatic failover. The payments database was unavailable for 52 minutes. About
9,400 payment attempts failed, two of our five largest merchants switched to their backup provider for
the rest of the day, and we owed service credits under our SLA (INC-2026-019). The provider's own
status page called it a "degradation of a subset of services in one region". From our merchants'
perspective, Quaybridge was down.

Two further forces make this a decision we have to make now rather than after the next incident:

- **DORA.** Since January 2025 the Digital Operational Resilience Act requires us, as a payment
  institution, to have ICT business continuity plans with defined recovery objectives for critical
  functions, and to test them. Our supervisor's 2026 review asked how we would recover from the loss
  of a region. Our honest answer was "restore from backups into another region", with an untested
  recovery time of more than 8 hours.
- **Contracts.** Two enterprise marketplaces in the sales pipeline (together about 1.5 million payments
  a month) require a documented regional failover with a recovery time objective (RTO) of at most one
  hour.

How should we make the platform survive the loss of a region?

## Decision Drivers

- RTO of at most 30 minutes and a recovery point objective (RPO) of at most 1 minute for payment
  acceptance and the ledger
- No compromise on ledger correctness: no double-spends, no balance computed in two places at once
- Cost proportionate to a company with 4.8 million payments a month
- Testable: we must be able to run a failover drill without an incident
- Operable by a platform team of five

## Considered Options

1. Stay in one region; harden multi-AZ failover and improve backup restores
2. Active-passive: Frankfurt serves all traffic, Amsterdam is a warm standby, regional failover is a
   deliberate, runbook-driven decision
3. Active-active: both regions serve traffic, with merchants pinned to a home region

## Decision Outcome

Chosen option: **2, active-passive across Frankfurt and Amsterdam**, because it meets the recovery
objectives without asking the ledger to accept writes in two places, at a cost we can carry.

![Two-region topology: Frankfurt active and Amsterdam warm standby, with database replication, Kafka mirroring and a global load balancer in front](./img/two-region-topology.svg)

- **Compute.** Amsterdam runs every service at 30 % of Frankfurt's capacity and autoscales on
  failover. Container images and configuration are deployed to both regions by the same pipeline.
- **Databases.** Each PostgreSQL cluster has a cross-region replica in Amsterdam with asynchronous
  streaming replication. Measured replication lag is 150 to 400 ms, within the RPO.
- **Kafka.** MirrorMaker 2 replicates every topic and consumer group offsets to the Amsterdam cluster.
- **Traffic.** A global load balancer sends all traffic to Frankfurt. Failover changes its weights;
  DNS is not involved.
- **Failover is a human decision.** The incident commander declares a regional failover following the
  runbook; automation does the rest in about 15 minutes. We deliberately do not fail over
  automatically: a false positive that promotes Amsterdam while Frankfurt is still writing would split
  the ledger, which is worse than a short outage.
- **Fencing.** Before promoting the Amsterdam databases, the runbook revokes the Frankfurt services'
  database credentials and scales them to zero, so a recovering Frankfurt cannot write.

### Consequences

- Good, because we can recover from the loss of Frankfurt in about 30 minutes, with at most a few
  seconds of data loss, and we can demonstrate it to the supervisor and to customers.
- Good, because the ledger keeps a single writer at any time.
- Good, because Amsterdam also gives us a place to restore into during less dramatic incidents, such
  as a bad migration on a primary.
- Bad, because infrastructure costs rise by about €41,000 a month (standby compute, replicas,
  mirrored Kafka, cross-region traffic), roughly 22 % of our cloud bill.
- Bad, because asynchronous replication means that in a real regional loss, transactions committed
  in the last second may be lost. Merchants may hold a payment confirmation for a payment we no longer
  know about. The runbook includes reconciliation against the acquirer's authorisation records for
  the failover window.
- Bad, because the Debezium replication slots do not move with the database
  ([Stream domain events with change data capture](./20260511-stream-domain-events-with-change-data-capture.md)).
  Connectors in Amsterdam start from new slots after promotion; consumers deduplicate the overlap.
- Neutral: everything we add to Frankfurt must now be added to Amsterdam too. The deployment pipeline
  fails when the regions' Terraform states drift.

### Confirmation

- A full regional failover drill every quarter, the first one in September 2026, against production
  with announced maintenance windows. Success means: payments accepted in Amsterdam within 30
  minutes, no ledger discrepancies in the following reconciliation, and failback within 24 hours.
- Continuous checks: replication lag (alert above 5 s), MirrorMaker lag, and a synthetic payment
  every minute through the Amsterdam stack using a test merchant.
- The business continuity plan submitted under DORA references this ADR and the drill reports.

## Pros and Cons of the Options

### Harden a single region

- Good, because it is cheap (estimated €6,000 a month for faster restores and more replicas).
- Bad, because INC-2026-019 was a regional fault; more availability zones would not have helped.
- Bad, because it cannot meet the one-hour RTO that new contracts require.

### Active-passive

- Good, because there is one writer for the ledger, and failover is explicit and testable.
- Bad, because of standby cost and an RTO measured in minutes, not seconds.

### Active-active with merchant pinning

- Good, because it uses both regions' capacity and limits a regional failure to half the merchants.
- Bad, because a merchant's balances must never be written in two regions, so every service needs
  routing by merchant and a failover still needs fencing per merchant.
- Bad, because we estimated 3 to 4 quarters of work across all teams. We may get there, but not as
  the answer to a resilience gap we have today. The draft
  [Isolate large merchants in cells](./20261123-isolate-large-merchants-in-cells.md) picks up this idea.

## More Information

- Postmortem: [INC-2026-019, payments database unavailable for 52 minutes](https://wiki.quaybridge.example/postmortems/inc-2026-019).
- First drill report (2026-09-15): failover completed in 23 minutes, 0 ledger discrepancies, 31
  payment attempts failed during the switch. PLAT-244.
- DORA business continuity plan: COMP-31.
