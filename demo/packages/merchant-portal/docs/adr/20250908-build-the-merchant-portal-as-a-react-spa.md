---
title: Build the merchant portal as a React single-page app
status: accepted
date: 2025-09-08
tags: [frontend, api]
deciders: [Sofia Esposito, Priya Raman, Kenji Morimoto]
---

## Context and Problem Statement

Marketplace operators need a web portal: their finance teams look up payments, issue refunds, follow
seller payouts and download monthly statements; their developers manage API keys and webhooks. For the
pilot the portal must cover payments, refunds and API keys. Payouts, statements and team management
follow by the end of 2025.

The portal is built by two frontend engineers (Sofia Esposito and one hire starting in October). Users
are on desktop browsers during office hours; finance teams keep the portal open all day and expect
tables with filters, sorting and CSV export to be fast. There are no SEO or public-page requirements:
everything is behind a login.

How should we build it?

## Decision Drivers

- Two engineers must deliver the pilot scope in five weeks
- Data-heavy, interactive screens (tables, filters, side panels) used for hours at a time
- The portal must not have more privileges than a merchant's API key: one authorisation model
- Low operating cost: no server-side rendering infrastructure to run if we can avoid it
- Hiring: a stack frontend candidates in our market know

## Considered Options

1. A React single-page app (Vite, TypeScript, TanStack Query), served as static files, calling the
   public REST API
2. Next.js with server-side rendering and its own server-side data layer
3. Server-rendered HTML from the Rust core with htmx for interactivity

## Decision Outcome

Chosen option: **1, a React SPA on the public API**, because it is the fastest path for two frontend
engineers to an interactive, data-heavy portal, it adds no server we have to run, and it reuses the
public API's authorisation instead of creating a second one.

- The app is served from object storage behind the CDN. Static hosting costs a few euros a month.
- Users log in to the portal's auth service, which sets an `HttpOnly`, `Secure`, `SameSite=Strict`
  session cookie for `portal.quaybridge.example`. The API gateway exchanges the session for a
  short-lived, merchant-scoped token. No token is ever visible to JavaScript.
- Every request from the portal is an ordinary public API request, so the portal can do exactly what
  the merchant's API key could do, nothing more.
- Server state lives in TanStack Query, not in a global store. Tables keep their filters in the URL
  so finance users can share links.

```ts
// src/payments/usePayments.ts
export function usePayments(filters: PaymentFilters) {
  return useQuery({
    queryKey: ["payments", filters],
    queryFn: ({ signal }) =>
      api.get<PaymentList>("/v1/payments", { params: toQuery(filters), signal }),
    placeholderData: keepPreviousData, // keep the table on screen while the next page loads
    staleTime: 15_000,
  });
}
```

### Consequences

- Good, because the portal is static files: no servers, no scaling, no runtime to patch.
- Good, because there is a single authorisation model, enforced by the API.
- Good, because every gap the portal hits in the public API is a gap merchants will hit too, and we
  find it first.
- Bad, because some screens need several API calls. The payment detail page needs the payment, its
  refunds, its disputes, the seller and the seller's next payout: five requests. We start with
  parallel requests and will measure.
- Bad, because the first load downloads the whole app (target: under 250 kB gzipped for the initial
  route, enforced in CI with a bundle size check).
- Neutral: CSV exports of more than 10,000 rows cannot be built in the browser comfortably. Large
  exports become an asynchronous API job (PAY-170).

### Confirmation

- Bundle size check in CI.
- Real-user monitoring of page load (LCP) and API latency per screen, reviewed monthly. If the
  payment detail page's p75 LCP exceeds 2.5 s, the team revisits the data-loading approach.

## Pros and Cons of the Options

### React SPA on the public API

- Good, because of speed of delivery, no runtime and one authorisation model.
- Bad, because of chatty pages and a client-side bundle.

### Next.js with SSR

- Good, because server components could aggregate data close to the API and render faster first
  pages.
- Bad, because it is a Node.js runtime to operate, with its own authorisation path to the API, for
  pages nobody needs to see before logging in.

### Rust server-rendered HTML with htmx

- Good, because it would reuse backend engineers and avoid a client bundle.
- Bad, because rich, filterable tables and side panels are hard to make pleasant this way, and the
  frontend engineers we can hire expect React.

## More Information

- Portal scope for the pilot: MX-3. Design system decisions are tracked in the design repository,
  not here.
- The page-load concern above led to
  [Add a GraphQL BFF for the merchant portal](./20251208-add-a-graphql-bff-for-the-merchant-portal.md).
