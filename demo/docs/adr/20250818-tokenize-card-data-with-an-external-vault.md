---
title: Tokenize card data with an external vault
status: accepted
date: 2025-08-18
tags: [security, compliance, integrations]
deciders: [Kenji Morimoto, Nadia Rahimi, Amara Okafor, Priya Raman]
---

## Context

To authorise a card payment, the primary account number (PAN), expiry date and CVC must reach the
acquirer. Under PCI DSS v4.0, every system that stores, processes or transmits card data, and every
system connected to one, is in the cardholder data environment (CDE) and in scope for the full set of
requirements: network segmentation, quarterly scans, key management with an HSM, file integrity
monitoring, strict access control, annual assessment by a Qualified Security Assessor, and more.

As a payment service provider we will need an annual PCI DSS assessment regardless. What we can choose
is how large the CDE is. In August 2025 the whole platform is one monolith on one Kubernetes cluster
([Build the core as a modular monolith](./20250616-build-the-core-as-a-modular-monolith.md)). If card
data touches it, the entire cluster, the CI/CD pipeline that deploys to it and every engineer with
production access are in scope.

We have one security engineer (Kenji Morimoto) and five weeks until the pilot.

Card vault providers offer hosted card fields (iframes rendered in the buyer's browser) that send the
card data directly to the vault and give us back a token. When we authorise, we send the token to the
vault's forwarding proxy, which replaces it with the real PAN on the way to the acquirer.

```mermaid
sequenceDiagram
    autonumber
    participant B as Buyer's browser
    participant V as Card vault (hosted fields + proxy)
    participant Q as Quaybridge core
    participant A as Acquirer
    B->>V: PAN, expiry, CVC (inside vault iframe)
    V-->>B: card token tok_…
    B->>Q: POST /v1/payments {card_token}
    Q->>V: Authorise request with tok_… (via forwarding proxy)
    V->>A: Authorise request with PAN
    A-->>V: Approved, auth code
    V-->>Q: Approved, auth code
    Q-->>B: 201 Created, status=authorized
```

## Decision

We will never let card data reach Quaybridge systems. Card data is captured with the vault provider's
hosted fields, stored only in the provider's vault, and sent to acquirers only through the provider's
forwarding proxy. Our systems store and process tokens, the last four digits, the card brand and the
expiry month and year.

We selected the provider after comparing three (SEC-8). The selection criteria were PCI DSS Level 1
service provider status, EU data residency, network tokenization support, proxy latency (p99 under
60 ms added from Frankfurt) and the ability to export the vault to another PCI-compliant provider at
contract end. Export rights were a hard requirement: we will not be locked in by our customers' card
data.

Contracted pricing for the first two years:

| Item | Price |
| --- | --- |
| Platform fee | €4,500 / month |
| Token creation | €0.010 per card stored |
| Proxied request | €0.015 per authorisation, capture or refund |
| Network token lifecycle | included |

## Status

Accepted on 2025-08-18. Revisited in March 2026 when volume made the fees noticeable, see the
consequences below.

## Consequences

- Our CDE shrinks to the configuration of the hosted fields and the proxy. The monolith, Kubernetes,
  CI/CD and laptops are out of scope for the requirements on stored card data. Kenji estimates the
  annual assessment effort at around 25 person-days instead of roughly 120.
- A breach of our database exposes tokens, which are useless outside our vault account. This is a
  meaningful reduction in impact, not just in paperwork.
- Every authorisation, capture and refund takes an extra network hop. Measured on the sandbox: +28 ms
  p50, +51 ms p99.
- The vault provider is a critical dependency. If it is down, we cannot take card payments. Their SLA
  is 99.95 % with a status page and incident credits. We will monitor the proxy separately and alert
  on error rates above 0.5 % over 5 minutes.
- Cost grows linearly with volume. At 1 million payments a month with an average of 1.6 proxied calls
  per payment, fees are around €28,500 a month before token creation. We agreed to revisit the economics when we pass 2
  million payments a month.
- Engineers can debug payment flows with production data without special access, because there is no
  card data to protect. This matters more than it sounds for a nine-person team.

## Follow-up

- In March 2026, at 2.4 million payments a month, we evaluated bringing the vault in-house to cut the
  fees and decided against it:
  [Build an in-house card vault](./20260330-build-an-in-house-card-vault.md) (rejected).
- Provider evaluation: SEC-8. Data processing agreement and export clause: LEGAL-4.
