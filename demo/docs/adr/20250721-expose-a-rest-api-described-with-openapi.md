---
title: Expose a REST API described with OpenAPI
status: accepted
date: 2025-07-21
tags: [api]
deciders: [Priya Raman, Sofia Esposito, Amara Okafor]
---

## Context and Problem Statement

Marketplaces integrate with us through an API: they create payments when a buyer checks out, query
their status, issue refunds, register sellers and schedule payouts. The pilot merchants' engineering
teams range from two people at a crafts marketplace to forty at a ticket resale platform. All of them
already integrate with at least one other payment provider.

The API is a product. Its style will be visible in every integration, the SDKs we publish, the
documentation and the support load. Changing it after merchants have integrated means running two
versions for years. What style and contract format should the public API use?

## Decision Drivers

- **Familiarity for integrators.** Merchants should recognise the patterns from the providers they
  already use. Time to first successful test payment is the metric our sales team cares about; the
  target is under one day.
- **Safe retries.** Payment creation and refunds are retried by clients over unreliable networks. The
  style must make idempotency natural.
- **A machine-readable contract** that drives documentation, SDK generation and contract tests, so
  that the three never disagree.
- **Long-term evolvability** without breaking existing integrations.
- **Caching and observability** at the HTTP layer (CDN, load balancer logs, rate limiting per route).

## Considered Options

1. REST (resource-oriented JSON over HTTPS) described by an OpenAPI 3.1 document
2. GraphQL, with a published schema
3. gRPC with a JSON gateway for web clients

## Decision Outcome

Chosen option: **1, REST with OpenAPI 3.1**, because it is what every integrator already knows, it maps
cleanly onto idempotent HTTP semantics and the OpenAPI document can be the single source of truth for
docs, SDKs and contract tests.

The GraphQL option was evaluated in more depth because the merchant portal team wanted it; that
evaluation is recorded separately in
[Use GraphQL for the public API](./20250728-use-graphql-for-the-public-api.md) (rejected).

Conventions, enforced by a Spectral ruleset in CI:

- Resources are plural nouns (`/v1/payments`, `/v1/payments/{id}/refunds`). Actions that are not CRUD
  are sub-resources (`POST /v1/payments/{id}/capture`), not verbs in query strings.
- Every `POST` accepts an `Idempotency-Key` header
  (see [Require idempotency keys on mutating requests](../../packages/payments/docs/adr/20250811-require-idempotency-keys-on-mutating-requests.md)).
- Money is an integer in minor units plus an ISO 4217 currency: `{"amount": 1999, "currency": "EUR"}`.
  Never floats, never strings with decimals.
- Identifiers are prefixed and opaque: `pay_8Kx2…`, `rfd_…`, `sel_…`. Prefixes make support tickets
  and logs readable.
- Lists use cursor pagination (`starting_after`, `limit` up to 100). No offsets.
- Errors use RFC 9457 problem details with a stable `type` URI and a machine-readable `code`.
- The version is in the path (`/v1`). Within a major version we only make additive changes; new
  required fields, removed fields and changed semantics need `/v2`.

An excerpt of the contract:

```yaml
paths:
  /v1/payments:
    post:
      operationId: createPayment
      parameters:
        - $ref: "#/components/parameters/IdempotencyKey"
      requestBody:
        required: true
        content:
          application/json:
            schema: { $ref: "#/components/schemas/CreatePaymentRequest" }
      responses:
        "201":
          description: The payment was created and authorisation has started.
          content:
            application/json:
              schema: { $ref: "#/components/schemas/Payment" }
        "409": { $ref: "#/components/responses/IdempotencyConflict" }
        "422": { $ref: "#/components/responses/ValidationProblem" }
components:
  schemas:
    Money:
      type: object
      required: [amount, currency]
      properties:
        amount: { type: integer, minimum: 0, description: Minor units, e.g. cents. }
        currency: { type: string, pattern: "^[A-Z]{3}$" }
```

### Consequences

- Good, because integrators can use any HTTP client and the patterns they know from other providers.
  In the API design review, two pilot merchants' engineers built a test payment against the mock
  server in under two hours each.
- Good, because the OpenAPI document drives the reference documentation, the TypeScript and PHP SDKs,
  and contract tests (`schemathesis` against staging on every release).
- Good, because idempotency, caching and rate limits work at the HTTP layer with standard tools.
- Bad, because clients that need data from several resources (a payment with its refunds and its
  seller's payout) make several requests. For server-to-server integrations this has not been a
  problem; for our own merchant portal it may become one. (Link added later: the portal team
  addressed it in [Add a GraphQL BFF for the merchant portal](../../packages/merchant-portal/docs/adr/20251208-add-a-graphql-bff-for-the-merchant-portal.md).)
- Bad, because the contract-first workflow adds a step: the OpenAPI change is reviewed before the
  handler is written. Engineers found this slow at first.

### Confirmation

- Spectral lint and an `oasdiff` breaking-change check run on every pull request that touches
  `api/openapi.yaml`; a breaking change fails the build unless it targets a new major version.
- Contract tests run against staging before each release.
- We track time to first test payment for each new merchant in the onboarding dashboard.

## Pros and Cons of the Options

### REST with OpenAPI 3.1

- Good, because it is familiar and well-tooled.
- Good, because HTTP semantics (methods, status codes, caching) fit payment operations.
- Bad, because of over- and under-fetching for UI clients.

### GraphQL

- Good, because clients fetch exactly what they need in one round trip.
- Bad, because idempotency and per-operation rate limiting need custom conventions.
- Bad, because few of our merchants have used a GraphQL payment API.

### gRPC with a JSON gateway

- Good, because of strong typing and efficient transport for service-to-service calls.
- Bad, because merchants' PHP and Node backends would mostly use the JSON gateway anyway, so we would
  maintain two surfaces.

## More Information

- Style guide and Spectral ruleset: `api/STYLEGUIDE.md`, ticket PAY-38.
- Merchant feedback from the pilot: PAY-121.
