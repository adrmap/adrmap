---
title: Partition ledger entries by month
status: proposed
date: 2026-11-09
tags: [database, performance, compliance]
deciders: [Lukas Brandt, Mateo Álvarez, Chidi Eze]
---

> **Proposed.** Open for review until 2026-12-11. Comments in LED-118 or on the pull request.

## Context and Problem Statement

`ledger.entry` is append-only by design
([Keep a double-entry ledger with immutable entries](./20250707-keep-a-double-entry-ledger-with-immutable-entries.md)),
and that ADR predicted we would need a strategy for its growth within two years. We need it now.

| Metric (2026-11-01) | Value |
| --- | --- |
| Rows in `ledger.entry` | 412 million |
| Growth | ~55 million rows a month (9.2 million payments × ~6 entries) |
| Table size | 198 GB, plus 241 GB of indexes |
| Full `VACUUM (ANALYZE)` of the table | 7 h 40 min |
| Restore of the ledger database from backup (staging test) | 3 h 50 min |
| p99 of the monthly statement query per merchant | 4.2 s (target 1 s) |

Three problems follow from a single, ever-growing table:

1. **Recovery.** The ledger is restored from backup in the "bad migration" scenario of our business
   continuity plan, with a recovery time objective of 2 hours. We no longer meet it.
2. **Maintenance.** Autovacuum on the table runs almost continuously. Index rebuilds need a weekend.
3. **Retention.** We must keep entries for 10 years (accounting law), but we almost never read entries
   older than 13 months, the longest period of a merchant statement plus the annual audit.

The Black Friday load test (610 payments per second for two hours) passed, so this is not an
emergency, but the trend is clear: at the current growth the table passes 1 billion rows in about
11 months.

## Decision Drivers

- Restore time for the active ledger under 2 hours
- Statement queries for recent months under 1 s at p99
- Keep 10 years of entries, queryable for audits within a day, not within milliseconds
- No change to the ledger's invariants: journals balance, entries are immutable, booking is idempotent
- Minimal application changes; the ledger team is 5 engineers

## Considered Options

1. Declarative PostgreSQL partitioning of `ledger.entry` by `booked_at` month; detach partitions older
   than 25 months to an archive database
2. Shard the ledger database by merchant with Citus
3. Keep one table; move old rows to an archive table with a nightly job

## Proposed Outcome

Option **1, monthly range partitions with archiving**, because it addresses size, maintenance and
retention with standard PostgreSQL features and leaves the ledger's write path unchanged.

![Monthly partitions of ledger.entry: the current and next month are hot, the last 24 months are attached, older months are detached and archived](./img/ledger-partitions.svg)

```sql
-- Migration 0207: partitioned replacement for ledger.entry (built online, then swapped).
CREATE TABLE ledger.entry_p (
    id          bigint      NOT NULL GENERATED ALWAYS AS IDENTITY,
    journal_id  uuid        NOT NULL,
    account_id  uuid        NOT NULL,
    amount      bigint      NOT NULL CHECK (amount <> 0),
    currency    char(3)     NOT NULL,
    booked_at   timestamptz NOT NULL,
    PRIMARY KEY (id, booked_at)          -- the partition key must be part of every unique constraint
) PARTITION BY RANGE (booked_at);

CREATE TABLE ledger.entry_2026_12 PARTITION OF ledger.entry_p
    FOR VALUES FROM ('2026-12-01 00:00+00') TO ('2027-01-01 00:00+00');

CREATE INDEX ON ledger.entry_p (account_id, booked_at);
CREATE INDEX ON ledger.entry_p (journal_id);
```

- **Partition key.** `booked_at` in UTC. A journal's entries are always booked in one transaction with
  the same `booked_at`, so a journal never spans partitions. The balance check constraint trigger is
  recreated on the partitioned table and still checks one journal at commit.
- **Unique constraints.** The partition key must be part of every unique index on a partitioned
  table. Idempotency is unaffected because it lives on `ledger.journal.event_id`, and the journal
  table (14 million rows a month, narrow) stays unpartitioned for now.
- **Partition management.** `pg_partman` creates partitions three months ahead. A missing partition
  fails inserts loudly, which we prefer to a default partition that silently grows.
- **Archiving.** On the 5th of each month, the partition from 25 months ago is detached
  (`DETACH PARTITION … CONCURRENTLY`), copied to the archive database and to Parquet files in object
  storage with object lock, verified by row count and per-account sums, and then dropped from the
  ledger database.
- **Migration.** Backfill month by month from the old table during low traffic, with a trigger
  mirroring new inserts; then swap names in a short maintenance window. Estimated at 4 weeks.

### Expected consequences

- Good, because the ledger database holds at most ~26 months of entries, which bounds restore time.
  The staging test with 24 months of data restored in 1 h 35 min.
- Good, because statement queries for a month touch one partition. In staging, p99 dropped from 4.2 s
  to 0.6 s.
- Good, because vacuum works on small, mostly frozen partitions; old partitions are never written.
- Bad, because queries without a `booked_at` range scan all partitions. Two admin queries in the back
  office need a date filter added (LED-121).
- Bad, because audits older than 25 months query the archive database, which is slower and needs a
  separate access request. Compliance has agreed to this (COMP-44).
- Bad, because the migration needs a short write freeze for the final swap. We plan it for a Sunday
  in January, outside the last three days of the month.
- Neutral: this does not solve per-merchant isolation, which the draft
  [Isolate large merchants in cells](../../../../docs/adr/20261123-isolate-large-merchants-in-cells.md)
  discusses. The two are compatible: each cell's ledger would be partitioned the same way.

### Confirmation (if accepted)

- Restore drill of the ledger database under 2 hours, quarterly.
- p99 statement query under 1 s, measured in production.
- Monthly archiving job report: rows and per-account sums of the archived partition match the archive
  copy exactly; any mismatch stops the drop and pages the ledger on-call.

## Pros and Cons of the Options

### Monthly partitions with archiving

- Good, because it is standard PostgreSQL, the write path is unchanged and retention becomes a
  per-partition operation.
- Bad, because unique constraints must include the partition key and cross-partition queries are
  slower.

### Citus, sharded by merchant

- Good, because it scales writes horizontally and gives per-merchant locality, which helps isolation.
- Bad, because journals that involve accounts of different merchants (platform fees, the acquirer
  receivable) become distributed transactions. Our hot accounts would sit on every shard or need
  redesign.
- Bad, because it does not address retention at all; a sharded table still grows forever.
- Bad, because the managed Citus offering is not available in our standby region, which conflicts
  with [Run active-passive across two regions](../../../../docs/adr/20260622-run-active-passive-across-two-regions.md).

### Nightly archive job on one table

- Good, because it is simple to start.
- Bad, because deleting 55 million rows a month from a large table produces exactly the vacuum and
  bloat problems we are trying to remove.

## More Information

- Staging measurements and the backfill plan: LED-118.
- `pg_partman` configuration review by the platform team: PLAT-301.
