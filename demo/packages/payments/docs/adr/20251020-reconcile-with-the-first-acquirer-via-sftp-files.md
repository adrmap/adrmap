---
title: Reconcile with our first acquirer via SFTP batch files
status: deprecated
date: 2025-10-20
tags: [integrations, compliance]
deciders: [Priya Raman, Nadia Rahimi, Lukas Brandt]
---

> **Deprecated on 2026-10-19.** We moved all card volume to our second acquirer in September 2026
> and ended the contract with the first one on 2026-09-30. The SFTP integration, its parser and its
> reconciliation job were deleted in PAY-512. Nothing replaces this decision: reconciliation with the
> second acquirer was built against its settlement API from the start (PAY-430) and never needed an
> ADR of its own beyond the payments team's runbook.

## Context and Problem Statement

Our launch acquirer settles card payments to us daily. To pay sellers correctly we must know, for
every payment, the amount the acquirer actually settled, the interchange and scheme fees it deducted,
and any chargebacks. Until we reconcile a payment we cannot release the seller's share for payout.

The acquirer offers this information only as files: a daily settlement report (CSV, about 30 columns)
and a chargeback report, placed on their SFTP server between 03:00 and 06:00 CET. They have an API on
their roadmap "for next year". Volume in October 2025: 6,000 to 9,000 card payments a day.

How do we get settlement data into our ledger reliably?

## Decision Drivers

- Every settled payment must be matched before its seller is paid out; unmatched items must be
  visible, not silently skipped
- The acquirer's files are occasionally late, duplicated or corrected by a later file
- Settlement data is financial evidence; we must keep the raw files for 10 years
- The payments team is four engineers; this must not become a project

## Considered Options

1. A nightly job that fetches the files over SFTP, stores them, parses them and reconciles line by
   line against our payments
2. Wait for the acquirer's API and reconcile manually from the files until then
3. Buy a reconciliation tool and feed it the files

## Decision Outcome

Chosen option: **1, a nightly SFTP job**, because it is a few days of work, it keeps the raw evidence,
and it does not depend on the acquirer's roadmap.

- The job runs at 06:30 CET and retries every 30 minutes until 11:00. If no file has arrived by then,
  it pages the payments on-call and the payout run for that day waits for reconciliation.
- Every file is stored unchanged in an object storage bucket with object lock (10-year retention)
  before parsing. The file's SHA-256 is recorded so a re-delivered file is detected and skipped.
- Each line is matched on the acquirer's transaction reference, which we store at authorisation. The
  result per payment is `matched`, `amount_mismatch` or `unknown`.
- Matched lines produce ledger entries for the settled amount and the fees
  ([Keep a double-entry ledger with immutable entries](../../../ledger/docs/adr/20250707-keep-a-double-entry-ledger-with-immutable-entries.md)).
  Mismatches and unknowns go to a reconciliation queue that the operations team works through in
  the back office.

An excerpt of the file format we parse, from the acquirer's specification v2.3:

| Column | Example | Notes |
| --- | --- | --- |
| `TXN_REF` | `A7Q2-0091-3382` | our match key |
| `TXN_DATE` | `20251019` | authorisation date, `YYYYMMDD` |
| `GROSS_AMT` | `000000019990` | 12 digits, minor units, no sign |
| `IC_FEE` | `000000000040` | interchange |
| `SCHEME_FEE` | `000000000012` | |
| `NET_AMT` | `000000019938` | gross minus fees |
| `RECORD_TYPE` | `SALE`, `RFND`, `CHBK`, `REVR` | `REVR` reverses an earlier line |

### Consequences

- Good, because sellers are paid out only on settled money, with fees accounted for.
- Good, because the raw files are kept as evidence for audits and disputes.
- Bad, because reconciliation is one day behind by design. Payouts are at least two days after
  capture.
- Bad, because the parser depends on a fixed-width numeric format the acquirer changes with a notice
  of 30 days. We subscribed the payments team mailbox to their change notices.
- Bad, because SFTP credentials and the acquirer's host key are one more secret to rotate (every 90
  days, SEC-22).

### Confirmation

- A daily reconciliation report: matched share (target ≥ 99.8 %), mismatches, unknowns.
- An alert when a file is missing at 09:00 CET.

## Pros and Cons of the Options

### Nightly SFTP job

- Good, because it is cheap and independent of the acquirer's roadmap.
- Bad, because it is batch and fragile against format changes.

### Wait for the API, reconcile manually

- Good, because there is no throwaway integration.
- Bad, because manual reconciliation of 8,000 lines a day is a full-time job, and the API date is
  uncertain.

### Reconciliation tool

- Good, because it handles many formats and acquirers.
- Bad, because the quotes started at €4,000 a month, and we would still need the SFTP fetch and the
  ledger integration.

## More Information

- Acquirer file specification v2.3: attached to PAY-140.
- The matched share was 99.93 % on average over the eleven months the integration ran.
