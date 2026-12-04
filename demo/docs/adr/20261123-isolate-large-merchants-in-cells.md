---
title: Isolate large merchants in cells
status: draft
date: 2026-11-23
tags: [architecture, infrastructure, reliability]
deciders: [Mateo Álvarez, Tomasz Wierzbicki, Lukas Brandt]
---

> **Draft.** Mateo is still collecting numbers from the Black Friday weekend (2026-11-27 to 30) and
> from the second failover drill. Not up for review yet; comments on the problem statement are
> welcome in PLAT-290.

## Context and Problem Statement

All merchants share one deployment of every service, one database per service and one Kafka
cluster. That was the right choice for a long time, and it still is for most of our 410 merchants.
It is becoming a problem for the largest ones:

- **Blast radius.** On 2026-10-08 a ticket resale merchant (our second largest, about 14 % of
  volume) ran an on-sale with 120,000 buyers queuing. Their burst of 1,100 payment requests per
  second saturated the payments database's connection pool, and p99 latency for *every* merchant
  went from 180 ms to 2.4 s for 11 minutes (INC-2026-041). Rate limiting per merchant stopped the
  worst of it, but limiting a merchant during their most important sale is not a product we want to
  sell.
- **Contracts.** Two enterprise prospects ask for performance isolation from other tenants, and one
  asks for its data to live in a dedicated database.
- **Failover granularity.** [Active-passive across two regions](./20260622-run-active-passive-across-two-regions.md)
  fails over everyone or no one. A problem that affects one merchant's data cannot be contained.

The question for this ADR: should we split the platform into **cells**, complete and independent
copies of the stack that each serve a subset of merchants, and if so, how do requests find their
cell?

## Decision Drivers (so far)

- Bound the impact of a single merchant's load or a single bad deployment to one cell
- Keep the ledger's single-writer property per merchant
- Do not make onboarding a small merchant more expensive than today
- Keep the number of things the platform team operates manageable: today one stack per region

## Sketch of the option we are leaning towards

```mermaid
C4Context
    title Quaybridge with cells (sketch)
    Person(buyer, "Buyer", "Pays on a marketplace")
    System_Ext(marketplace, "Marketplace", "Merchant's backend")
    System(router, "Cell router", "Maps merchant ID to cell; stateless, in both regions")
    Boundary(cells, "Cells: same Terraform modules and Helm charts") {
        System(cell0, "Cell 0 (shared)", "All other merchants: payments, ledger, payouts, own databases and Kafka")
        System(cell1, "Cell 1", "Merchant A")
        System(cell2, "Cell 2", "Merchants B and C")
    }
    System_Ext(vault, "Card vault", "Shared by all cells")
    Rel(buyer, marketplace, "Checks out")
    Rel(marketplace, router, "Quaybridge API", "HTTPS")
    Rel(router, cell0, "routes")
    Rel(router, cell1, "routes")
    Rel(router, cell2, "routes")
    Rel(cell1, vault, "authorises via")
    UpdateLayoutConfig($c4ShapeInRow="3", $c4BoundaryInRow="1")
```

- The **cell router** is a thin layer in front of the API. It reads the merchant from the API key or
  the session and forwards to the merchant's cell. The mapping lives in a small, replicated table.
- **Cell 0** is today's platform. Most merchants stay there.
- **Dedicated cells** are created from the same Terraform modules and Helm charts for merchants above
  a volume threshold (for discussion: 500,000 payments a month) or with a contractual requirement.
- Moving a merchant between cells uses the same export and replay tooling we built for the ledger
  extraction.

## Considered Options (to be worked out)

1. Cells as sketched above
2. Per-merchant bulkheads inside the shared stack: separate connection pools, queues and rate
   limits per large merchant, without separate databases
3. Shard each service's database by merchant independently
   (compare [Partition ledger entries by month](../../packages/ledger/docs/adr/20261109-partition-ledger-entries-by-month.md),
   which addresses table size, not isolation)

## Open questions

- [x] Do the large merchants' payment patterns justify it? Yes: the top 5 merchants are 46 % of volume.
- [x] Can the ledger tolerate per-cell databases? Yes, accounts never span merchants.
- [ ] What does a cell cost at minimum? First estimate: €9,000 a month per dedicated cell including
      the standby region. Needs validation against the November bill.
- [ ] Cross-cell reporting: finance and the data warehouse need one view across cells. Does the
      warehouse sink per cell work, or do we need a shared reporting topic?
- [ ] Payouts are batched per bank file across merchants today. Per cell, or a shared payout service?
- [ ] What does option 2 buy us for a fraction of the effort? Chidi is prototyping per-merchant
      connection pool limits in the payments service (PLAT-293).
- [ ] How many cells can five platform engineers operate? Our guess is ten; we need a better answer.

## More Information

- Postmortem: [INC-2026-041, latency for all merchants during a single merchant's on-sale](https://wiki.quaybridge.example/postmortems/inc-2026-041).
- Discussion and data collection: PLAT-290.
