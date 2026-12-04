---
title: Keep a double-entry ledger with immutable entries
status: accepted
date: 2025-07-07
tags: [database, compliance, reliability]
deciders: [Lukas Brandt, Amara Okafor, Nadia Rahimi]
---

## Context and Problem Statement

Quaybridge holds money on behalf of others. When a buyer pays €199.90 on a marketplace, that money
belongs partly to the seller, partly to the marketplace as commission, and partly to us and the card
schemes as fees, and for a while all of it sits in our safeguarding account at the bank. Our payment
institution licence requires us to know, at any moment, exactly how much we owe to each merchant and
seller, and to prove it to auditors.

The first prototype stored a `balance` column on the seller table and updated it on every payment. In
a week of testing it drifted twice: a refund and a payout raced, and a retried request applied a fee
twice. Neither drift could be explained afterwards, because the previous balance was overwritten.

What data model should the ledger module use?

## Decision Drivers

- **Every cent accounted for.** Money is never created or destroyed by the system, only moved.
- **Auditability.** For any balance we must be able to show the entries that make it up, as they were
  at any past point in time.
- **No lost updates under concurrency**, with refunds, payouts and fees arriving at the same time.
- **Regulatory reporting**: safeguarding reconciliation against the bank statement every business
  day.
- **Simplicity**: three engineers will build the first version in four weeks.

## Considered Options

1. Double-entry bookkeeping with immutable, append-only entries; balances derived from entries
2. Mutable balance columns with an audit log table
3. Event sourcing of account aggregates with snapshots

## Decision Outcome

Chosen option: **1, double-entry with immutable entries**, because it makes the invariant "money is
neither created nor destroyed" checkable by the database itself, and it gives us the audit trail for
free.

- An **account** belongs to a merchant, a seller or Quaybridge (fees, the safeguarding bank account,
  suspense). Each account has one currency.
- A **journal** groups the entries of one business event, e.g. "payment `pay_8Kx2` captured". Every
  journal's entries sum to zero per currency: debits are positive, credits negative.
- **Entries are never updated or deleted.** A correction is a new journal that reverses the wrong one.
- Amounts are `bigint` minor units. No floating point, no `numeric` arithmetic in application code.
- **Balances** are a separate table, updated in the same transaction as the entries, with a row lock
  on the account. The balance table is a cache: a nightly job recomputes every balance from the
  entries and alerts on any difference.

The core of the migration:

```sql
CREATE TABLE ledger.journal (
    id          uuid        PRIMARY KEY,
    event_id    uuid        NOT NULL UNIQUE,      -- the business event; makes booking idempotent
    kind        text        NOT NULL,             -- payment_captured, refund, payout, fee, reversal…
    reverses    uuid        REFERENCES ledger.journal (id),
    booked_at   timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE ledger.entry (
    id          bigint      GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    journal_id  uuid        NOT NULL REFERENCES ledger.journal (id),
    account_id  uuid        NOT NULL REFERENCES ledger.account (id),
    amount      bigint      NOT NULL CHECK (amount <> 0),   -- minor units; debit > 0, credit < 0
    currency    char(3)     NOT NULL,
    booked_at   timestamptz NOT NULL DEFAULT now()
);

-- Entries are append-only, for everyone including the application role.
REVOKE UPDATE, DELETE, TRUNCATE ON ledger.entry, ledger.journal FROM PUBLIC, ledger_app;

-- Every journal balances to zero per currency, checked when the transaction commits.
CREATE FUNCTION ledger.check_journal_balanced() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    IF EXISTS (
        SELECT 1 FROM ledger.entry
        WHERE journal_id = NEW.journal_id
        GROUP BY currency HAVING sum(amount) <> 0
    ) THEN
        RAISE EXCEPTION 'journal % does not balance', NEW.journal_id;
    END IF;
    RETURN NULL;
END $$;

CREATE CONSTRAINT TRIGGER journal_balanced
    AFTER INSERT ON ledger.entry
    DEFERRABLE INITIALLY DEFERRED
    FOR EACH ROW EXECUTE FUNCTION ledger.check_journal_balanced();
```

A capture of €199.90 with a 10 % marketplace commission and €0.62 in our fees books one journal:

| Account | Amount (cents) |
| --- | ---: |
| Acquirer settlement receivable (asset) | +19,990 |
| Seller `sel_41` payable | −17,929 |
| Marketplace `mer_7` commission payable | −1,999 |
| Quaybridge fee income | −62 |
| **Sum** | **0** |

### Consequences

- Good, because an unbalanced journal cannot be committed, whatever the application code does.
- Good, because any balance at any time can be reconstructed by summing entries up to that time,
  which is exactly what auditors ask for.
- Good, because idempotency comes from the unique `event_id` on the journal: booking the same event
  twice fails, and the consumer treats the unique violation as "already booked".
- Bad, because the entry table only grows. At the plan's volume of 2 million payments a month and
  about 6 entries each, that is 12 million rows a month. We will need a partitioning or archiving
  strategy within two years.
- Bad, because the deferred constraint trigger runs a query per inserted row. Fine at our volume; we
  measured 0.3 ms per entry. To be revisited if booking latency matters.
- Bad, because hot accounts (the acquirer receivable appears in nearly every journal) serialise on
  their balance row lock. We will split hot accounts into sub-accounts if lock waits appear.

### Confirmation

- The nightly balance recomputation must find zero differences; any difference pages the ledger
  on-call.
- The daily safeguarding reconciliation compares the safeguarding account's balance with the bank
  statement (camt.053) and is signed off by finance.
- Property-based tests generate random sequences of payments, refunds and payouts and assert that
  the sum of all balances is zero.

## Pros and Cons of the Options

### Double-entry with immutable entries

- Good, because of database-enforced invariants and a complete history.
- Bad, because of storage growth and hot-account contention.

### Mutable balances with an audit log

- Good, because it is simple and fast to read.
- Bad, because the audit log and the balance can disagree, and the prototype showed they will.

### Event sourcing with snapshots

- Good, because of a complete history and flexible projections.
- Bad, because invariants across accounts (the zero-sum rule) are hard to enforce across aggregates.
- Bad, because nobody on the team has run an event-sourced system in production.

## More Information

- Accounting model reviewed by our external auditor in August 2025 (COMP-9).
- The growth concern above is picked up in
  [Partition ledger entries by month](./20261109-partition-ledger-entries-by-month.md).
