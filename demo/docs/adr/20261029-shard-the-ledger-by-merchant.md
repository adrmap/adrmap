---
title: Shard the ledger database by merchant
status: proposed
date: 2026-10-29
tags: [database, scalability]
deciders: [Ada Kovács, Chen Wei]
supersedes: []
---

## Context and Problem Statement

The ledger table grows by 40 million rows a month. Peak write latency doubled since July.

## Considered Options

- Shard by merchant id with Citus
- Partition by month, keep one primary
- Move the ledger to a distributed SQL database

## Decision Outcome

Proposed: shard by merchant id with Citus; the largest merchants get dedicated shards.
