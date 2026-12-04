---
title: Use GraphQL for the public API
status: rejected
date: 2025-07-28
tags: [api, frontend]
deciders: [Priya Raman, Sofia Esposito, Amara Okafor, Kenji Morimoto]
---

## Context and Problem Statement

While we were writing [Expose a REST API described with OpenAPI](./20250721-expose-a-rest-api-described-with-openapi.md),
Sofia Esposito's team proposed GraphQL instead. Their argument: the merchant portal and the public API
should be the same API (we "eat our own dog food"), and the portal's screens are graph-shaped. The
payment detail page alone shows the payment, its refunds, its disputes, the seller and the seller's
next payout. With REST that is five requests; with GraphQL it is one.

We agreed the question deserved a proper look before we commit to REST, because whichever we choose
for the public API is effectively permanent. This ADR records that evaluation. We ran a two-day spike
(PAY-52): Sofia and Priya built the `createPayment`, `payment(id)` and `refundPayment` operations with
`async-graphql` in the core, plus a portal page against it.

## Decision Drivers

- The same drivers as for the REST decision: familiarity for integrators, safe retries, one contract
  for docs and SDKs, evolvability.
- **Portal productivity**, which is a real concern: the portal is the product surface for our
  merchants' finance teams.
- **Security and abuse resistance** of a public, internet-facing endpoint that moves money.

## Considered Options

1. GraphQL as the only public API, used by merchants and the portal
2. REST public API, and the portal uses the same REST API
3. REST public API, and the portal gets whatever internal API suits it, decided later

## Decision Outcome

Rejected: **we will not use GraphQL for the public API.** We chose option 3: REST is the public
contract, and the portal is free to use a different internal interface if REST turns out to slow it
down. The portal team will decide that when they have real screens and real numbers.

The spike was useful precisely because it showed where GraphQL would hurt us:

| Concern | REST | GraphQL (spike findings) |
| --- | --- | --- |
| Idempotent retries | `Idempotency-Key` header on `POST`; caching per key at the gateway | Every mutation goes to `POST /graphql`; we would key on operation name + key + variables and reimplement the gateway's logic in the resolver layer |
| Rate limiting | Per route, at the load balancer | Needs query cost analysis; a single nested query on the spike fetched 2,400 rows |
| Authorisation | Per endpoint, checked once | Per field; the spike missed one resolver (`Seller.bankAccount`) and leaked the IBAN of a seller of another merchant in a test |
| Errors | HTTP status codes, problem details | `200 OK` with an `errors` array; merchants' existing monitoring treats it as success |
| Integrator familiarity | All 3 pilot merchants | 1 of 3 pilot merchants had used GraphQL, none for payments |
| Observability | Route-level metrics and logs | Everything is `POST /graphql`; needs operation-aware instrumentation |
| Portal round trips (payment page) | 5 requests, ~310 ms p50 on staging | 1 request, ~140 ms p50 |

GraphQL clearly wins on the last row. It loses, or needs significant custom work, on everything a
public payments API is judged by. The leaked IBAN in particular was a sobering result for a two-day
spike: field-level authorisation is easy to get wrong and hard to test exhaustively.

### Consequences

- Good, because the public API stays on conventions our integrators and our tooling already handle.
- Good, because we avoid building query cost analysis and field-level authorisation into a
  money-moving endpoint before launch.
- Bad, because the portal will make several REST requests per page, at least at first. Sofia's team
  estimates 10 to 20 % slower page loads on the heaviest pages. They own the follow-up decision.
- Neutral, because nothing here prevents GraphQL as an internal, portal-only layer later. If we do
  that, it must sit **behind** the REST API's authorisation, not next to it.

### Confirmation

Not applicable for a rejected proposal. Kenji Morimoto added the per-field authorisation finding to
the security review checklist for any future GraphQL work (SEC-19).

## Pros and Cons of the Options

### GraphQL as the only public API

- Good, because one API serves merchants and the portal.
- Good, because of fewer round trips and precise fetching.
- Bad, because idempotency, rate limiting, authorisation and error handling all need custom work.
- Bad, because it is unfamiliar to most of our integrators.

### REST for everyone, including the portal

- Good, because there is exactly one API to secure and document.
- Bad, because the portal team carries the cost of chatty pages.

### REST public API, portal interface decided later

- Good, because the public contract is settled now and the portal question is decided with real
  data.
- Bad, because we might end up maintaining a second interface.

## More Information

- Spike branch and notes: PAY-52. Security finding from the spike: SEC-17 (test data only, no
  production exposure; production did not exist yet).
- Follow-up by the portal team:
  [Add a GraphQL BFF for the merchant portal](../../packages/merchant-portal/docs/adr/20251208-add-a-graphql-bff-for-the-merchant-portal.md),
  later replaced by
  [Replace the BFF with generated OpenAPI clients](../../packages/merchant-portal/docs/adr/20260810-replace-the-bff-with-generated-openapi-clients.md).
