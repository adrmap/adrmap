---
title: Build an in-house card vault
status: rejected
date: 2026-03-30
tags: [security, compliance, cost]
deciders: [Ingrid Solberg, Kenji Morimoto, Nadia Rahimi, Priya Raman, Amara Okafor]
---

## Context and Problem Statement

When we chose [an external card vault](./20250818-tokenize-card-data-with-an-external-vault.md) we
agreed to look at the economics again above 2 million payments a month. We passed that in March 2026
at 2.4 million card and SEPA payments, of which 1.9 million were card payments. Vault fees for
February were €61,200, now our largest infrastructure cost after compute and ahead of the managed
databases. Finance projects €140,000 to €170,000 a month by the end of 2026 at the current growth
rate.

Kenji Morimoto, with support from finance, proposed bringing card storage and the forwarding proxy
in-house. This ADR evaluates that proposal.

Breakdown of February's vault invoice:

| Item | Volume | Cost |
| --- | --- | --- |
| Platform fee | – | €4,500 |
| Tokens created | 690,000 | €6,900 |
| Proxied authorisations, captures, refunds | 3.32 million | €49,800 |
| **Total** | | **€61,200** |

## Decision Drivers

- **Total cost** over three years, including people, audit and infrastructure, not just the invoice
- **Risk**: the impact of a breach of our systems, and the probability of one
- **Focus**: what our 26 engineers are not building while they build a vault
- **Time to value**: when the savings would start
- **Optionality**: keeping the ability to switch vault providers

## Considered Options

1. Build an in-house vault and proxy (HSM-backed, in a separate, segmented environment)
2. Stay with the current provider and renegotiate
3. Move to a cheaper vault provider

## Decision Outcome

**Rejected: we will not build an in-house card vault.** We chose option 2, renegotiation, and keep
option 3 as our leverage in that negotiation.

The proposal's estimate of savings was correct for the invoice and incomplete for everything else.
Our three-year cost comparison, prepared with finance and compliance (SEC-61):

| Cost item (3 years) | External vault (renegotiated) | In-house vault |
| --- | --- | --- |
| Vendor fees | €3.1 M | €0 |
| Engineering to build (6 engineers × 9 months) | €0 | €0.68 M |
| Engineering to run (2.5 FTE ongoing, incl. on-call) | €0 | €0.81 M |
| Cloud HSMs (2 regions, HA pairs) and segmented infrastructure | €0 | €0.34 M |
| PCI DSS Level 1 assessment, pen tests, ASV scans (scope increase) | €0.12 M | €0.51 M |
| Network tokenization and card updater integrations with the schemes | included | €0.22 M |
| **Total** | **€3.22 M** | **€2.56 M** |

The in-house vault saves around €0.66 million over three years **if everything goes to plan**, with
nothing saved in year one because of the build cost. That is a thin margin for:

- **A large increase in breach impact.** Today an attacker who fully compromised our production
  environment would get tokens. With an in-house vault, the same attacker would be one segmentation
  failure away from card numbers of roughly four million cardholders. The regulatory and
  reputational damage of a card data breach dwarfs the savings.
- **Six engineers for nine months** on infrastructure that does not differentiate us. In the same
  period they could deliver the instant payouts product, which is worth more than the savings on its
  own according to the 2026 plan.
- **Schedule risk.** None of us has built an HSM-backed vault before. Kenji's estimate of nine months
  has, in his words, "wide error bars".

Renegotiation, by contrast, started the day we decided. With a quote from a competing provider in
hand, the current provider agreed to a tiered price that takes effect in May 2026:

| Proxied requests per month | Price per request |
| --- | --- |
| first 2 million | €0.015 |
| 2 to 6 million | €0.009 |
| above 6 million | €0.006 |

That brings the projected December 2026 invoice from about €150,000 down to about €95,000.

### Consequences

- Good, because the CDE stays small and our breach impact stays limited to tokens.
- Good, because six engineers stay on product work.
- Good, because cost per payment falls as volume grows, which was the real problem.
- Bad, because vault fees remain one of our largest costs and grow with volume.
- Bad, because we remain dependent on one provider for card acceptance. The export clause in our
  contract (LEGAL-4) was tested in a dry run in March: the provider delivered an encrypted export of
  the sandbox vault in 4 days.

### Confirmation

Not applicable for a rejected proposal. The cost question will be revisited when monthly vault fees
pass €120,000 after the new pricing, or when the contract comes up for renewal in August 2027,
whichever comes first.

## Pros and Cons of the Options

### In-house vault

- Good, because the variable cost per payment goes towards zero.
- Good, because of full control over tokenization and routing to several acquirers.
- Bad, because of the cost and risk analysis above.

### Renegotiate with the current provider

- Good, because savings start within two months and there is no migration.
- Bad, because we keep a single critical vendor.

### Move to a cheaper provider

- Good, because one provider quoted €0.007 per request flat.
- Bad, because migrating 1.4 million stored cards and re-certifying with the acquirer takes about four
  months, and that provider has no EU-only data residency option yet.

## More Information

- Cost model and assumptions: SEC-61 (finance-reviewed spreadsheet attached to the ticket).
- Instant payouts business case: PROD-23.
