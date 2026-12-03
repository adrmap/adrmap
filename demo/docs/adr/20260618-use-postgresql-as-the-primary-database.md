---
title: Use PostgreSQL as the primary database
status: accepted
date: 2026-06-18
tags: [database, infrastructure]
deciders: [Ada Kovács, Chen Wei]
supersedes: []
---

## Context and Problem Statement

Payments, refunds and payouts need strict transactional guarantees. We need one
primary datastore the whole team knows well.

## Considered Options

| Option      | Transactions | JSON support | Ops experience in team |
|-------------|--------------|--------------|------------------------|
| PostgreSQL  | Full ACID    | `jsonb`      | High                   |
| MySQL 8     | Full ACID    | `json`       | Medium                 |
| DynamoDB    | Limited      | Native       | Low                    |

## Decision Outcome

Chosen option: **PostgreSQL 16**, on the managed offering of our cloud provider.

### Consequences

- Good, because we get serializable transactions for the ledger.
- Bad, because horizontal write scaling needs extra work later (see sharding ADR).
