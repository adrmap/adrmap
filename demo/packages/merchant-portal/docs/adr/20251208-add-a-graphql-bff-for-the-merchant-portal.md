---
title: Add a GraphQL BFF for the merchant portal
status: superseded
date: 2025-12-08
tags: [frontend, api, performance]
deciders: [Sofia Esposito, Priya Raman, Kenji Morimoto]
---

## Context

[The portal is a React SPA on the public REST API](./20250908-build-the-merchant-portal-as-a-react-spa.md),
and we said we would revisit data loading if the payment detail page's p75 LCP went over 2.5 s. Real
user monitoring for November 2025, after general availability:

| Screen | API requests | p75 LCP | p95 LCP |
| --- | ---: | ---: | ---: |
| Payments list | 2 | 1.4 s | 2.6 s |
| Payment detail | 5 (2 sequential) | 2.9 s | 5.1 s |
| Seller detail | 7 (3 sequential) | 3.4 s | 6.0 s |
| Payout batch | 1 + 1 per seller (up to 200) | 4.8 s | 11.2 s |

The sequential requests are the problem: the seller detail page needs the seller before it knows
which payouts and payments to load. Finance users at our largest merchant have asked twice why the
portal is "slower than a spreadsheet".

The public API has no way to expand related resources or fetch several resources by ID in one call.
Adding that is on the API roadmap, but the payments team has prioritised SEPA Direct Debit for Q1 2026.
When we rejected GraphQL for the public API
([Use GraphQL for the public API](../../../../docs/adr/20250728-use-graphql-for-the-public-api.md)),
we left the door open for an internal, portal-only layer, provided it sits behind the REST API's
authorisation rather than next to it.

The merchant experience team is now four engineers, three of them frontend.

## Decision

We will add a backend-for-frontend (BFF) for the portal: a small Node.js service (TypeScript, GraphQL
Yoga) owned by the merchant experience team.

- The BFF exposes a GraphQL schema shaped like the portal's screens. It has **no database and no
  credentials of its own**. Each resolver calls the public REST API with the user's merchant-scoped
  token, so authorisation stays exactly where it is.
- DataLoader batches and deduplicates REST calls within a request; resolvers for lists fetch related
  resources in parallel.
- Query depth is limited to 5 and every query must be a persisted query known at build time. The BFF
  rejects ad-hoc queries in production, which removes most of the abuse concerns of a public GraphQL
  endpoint.
- The BFF runs next to the API gateway in the same cluster, so its calls to the REST API do not
  leave the network.

```graphql
type Seller {
  id: ID!
  displayName: String!
  balance(currency: Currency!): Money!
  nextPayout: Payout
  recentPayments(first: Int = 20, after: String): PaymentConnection!
}

type Query {
  seller(id: ID!): Seller
  payoutBatch(id: ID!): PayoutBatch
}
```

## Status

Accepted on 2025-12-08. Superseded on 2026-08-10 by
[Replace the BFF with generated OpenAPI clients](./20260810-replace-the-bff-with-generated-openapi-clients.md).

## Consequences

- Each screen makes one request from the browser. The sequential REST calls still happen, but inside
  the data centre with about 3 ms per hop instead of 60 to 120 ms from a merchant's office.
- The portal no longer exercises the public API exactly as merchants do. We lose some of the
  "we find API gaps first" benefit, because the BFF papers over them.
- The team runs its first backend service: deployments, on-call for the BFF, Node.js security
  updates. We estimate half an engineer's time.
- The GraphQL schema is a second contract that must follow the REST API. When the REST API adds or
  changes a field, the BFF must change too, by hand.
- Kenji Morimoto reviews the persisted query list on each release against the GraphQL security
  checklist (SEC-19).
- Target after rollout: p75 LCP under 2.0 s on every screen listed above.

## Note on supersession (2026-08-10)

The BFF met its performance target within a month (payment detail p75 LCP 1.6 s, seller detail
1.8 s). Over the following months the costs listed above turned out larger than expected, and the
public API gained the features the BFF was compensating for. See the superseding ADR for the numbers.
