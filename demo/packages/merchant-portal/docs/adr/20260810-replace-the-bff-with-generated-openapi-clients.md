---
title: Replace the BFF with generated OpenAPI clients
status: accepted
date: 2026-08-10
tags: [frontend, api, cost]
deciders: [Sofia Esposito, Priya Raman, Ingrid Solberg]
supersedes: [20251208-add-a-graphql-bff-for-the-merchant-portal]
---

## Context and Problem Statement

Eight months ago we put a GraphQL backend-for-frontend between the portal and the public API
([Add a GraphQL BFF for the merchant portal](./20251208-add-a-graphql-bff-for-the-merchant-portal.md)),
because portal pages needed many sequential REST calls and the API could not expand related
resources. The BFF fixed page load times. It also turned out to be the most expensive part of the
portal to keep correct:

- **Contract drift.** The GraphQL schema is maintained by hand next to the OpenAPI document. Three
  production bugs came from it in six months: a refund's `reason` field shown as empty after the API
  renamed an enum value (MX-188), payout amounts shown in the wrong currency for multi-currency
  sellers (MX-201), and a missing `dispute.evidence_due_by` that made merchants miss a deadline
  (MX-219, two lost disputes worth €3,400).
- **Cost of ownership.** The BFF took an estimated 0.7 of an engineer between January and July:
  schema changes, Node.js upgrades, two on-call pages for memory leaks in a DataLoader cache. The team
  had budgeted 0.5.
- **The gap closed.** In spring the payments team added what enterprise integrators also asked for:
  `expand[]` on retrieve and list endpoints (up to two levels), batch retrieval
  (`GET /v1/payments?ids=…`, up to 100), and a `GET /v1/sellers/{id}/summary` endpoint with balance and
  next payout. With these, every portal screen can load its data in at most two parallel REST calls.

Should the portal keep the BFF, or go back to the public API now that it is good enough?

## Decision Drivers

- Correctness of what finance users see, which depends on not hand-maintaining a second contract
- Page load performance at least as good as with the BFF (p75 LCP ≤ 2.0 s on all main screens)
- Fewer things for a four-person team to operate
- The portal using the public API exactly as merchants do, so the portal team finds API gaps first

## Considered Options

1. Remove the BFF; call the public API from the portal with a TypeScript client generated from the
   OpenAPI document
2. Keep the BFF but generate its schema and resolvers from the OpenAPI document
3. Keep the BFF as it is and invest in contract tests between the BFF and the API

## Decision Outcome

Chosen option: **1, generated OpenAPI clients and no BFF**, because it removes the second contract
entirely and the API now supports the access patterns the BFF existed for.

- The client is generated with `openapi-typescript` from `api/openapi.yaml` at build time, and calls
  go through `openapi-fetch`. Request paths, parameters and response types are checked by the
  TypeScript compiler; a field renamed in the API fails the portal's build, not a merchant's
  reconciliation.
- The OpenAPI document is the only contract. The portal's CI regenerates the client on every change to
  the document, so API pull requests show the portal's type errors before merging.
- Screens use `expand[]` and the summary endpoints. The payment detail page is now one request:

```ts
import createClient from "openapi-fetch";
import type { paths } from "./generated/quaybridge-api";

const api = createClient<paths>({ baseUrl: "/api", credentials: "include" });

export async function loadPaymentDetail(id: string) {
  const { data, error } = await api.GET("/v1/payments/{id}", {
    params: {
      path: { id },
      query: { "expand[]": ["refunds", "disputes", "seller.next_payout"] },
    },
  });
  if (error) throw new ApiProblem(error); // RFC 9457 problem details, typed
  return data; // typed as Payment with the expanded fields present
}
```

- Migration: one screen at a time behind a feature flag, comparing LCP with the BFF version. The BFF
  is switched off when no screen uses it.

### Consequences

- Good, because there is one contract. The three classes of bugs listed above become compile errors.
- Good, because one service less to deploy, patch and be on call for.
- Good, because the portal is again an ordinary API client and its needs show up as API improvements
  that benefit every merchant. `expand[]` was requested by the portal and by four enterprise
  integrators at the same time.
- Bad, because expansion is limited to two levels and to fields the API team chose to make
  expandable. Some future screens may need new API endpoints rather than a portal-only resolver, so
  portal features occasionally wait for the payments team.
- Bad, because the generated types are large (about 9,000 lines). Editor performance is fine, but code
  review of the generated folder is noise; it is excluded from review via `.gitattributes`.

### Confirmation

- Real-user monitoring, compared over two weeks per migrated screen. Final numbers after migration
  (September 2026): payment detail p75 LCP 1.5 s, seller detail 1.7 s, payout batch 2.0 s.
- The BFF deployment was deleted on 2026-09-28 (MX-240).
- Zero hand-written type definitions for API responses in the portal codebase, checked by a lint rule.

## Pros and Cons of the Options

### Generated clients, no BFF

- Good, because of one contract, compile-time checking and nothing to operate.
- Bad, because the portal depends on the API's expansion capabilities.

### BFF with a generated schema

- Good, because portal-specific aggregation stays possible.
- Bad, because generated GraphQL from OpenAPI still needs hand-written resolvers for anything beyond
  one-to-one mapping, and we would still run the service.

### Keep the BFF, add contract tests

- Good, because it is the smallest change.
- Bad, because contract tests catch drift after it happens, in CI, while generation prevents it.
- Bad, because the operating cost stays.

## More Information

- API changes that made this possible: PAY-388 (`expand[]`), PAY-402 (batch retrieval), PAY-415
  (seller summary).
- The REST conventions this builds on:
  [Expose a REST API described with OpenAPI](../../../../docs/adr/20250721-expose-a-rest-api-described-with-openapi.md).
