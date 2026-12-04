---
title: Require idempotency keys on mutating requests
status: accepted
date: 2025-08-11
tags: [api, reliability]
deciders: [Priya Raman, Lukas Brandt, Sofia Esposito]
---

## Context and Problem Statement

A merchant's backend calls `POST /v1/payments` when a buyer clicks "Pay". If the connection drops
after we have sent the authorisation to the acquirer but before the merchant receives our response,
the merchant does not know whether the payment exists. The safe-looking reaction, retrying, charges
the buyer twice. Mobile apps retry on their own, load balancers retry on connection resets, and our
own SDKs will retry on timeouts.

The pilot merchant with the most traffic told us that with their previous provider they refunded
about 40 duplicate charges a month, each one a support ticket and sometimes a chargeback. Duplicate
charges are the fastest way to lose a marketplace's trust in us.

The same applies to refunds (`POST /v1/payments/{id}/refunds`), payouts and seller creation. How do we
make retries of mutating requests safe?

## Decision Drivers

- A retried request must never create a second payment, refund or payout
- Clients must be able to retry blindly after a timeout, without first querying state
- The mechanism must be simple to explain in our API reference and match what integrators know
- It must hold under concurrency: two identical requests arriving at the same time
- Storage cost should be bounded

## Considered Options

1. An `Idempotency-Key` header, required on every `POST`, with the response stored per key
2. Natural deduplication: reject a payment with the same merchant order reference and amount within a
   time window
3. Two-step creation: the client first reserves an ID (`POST /v1/payment_intents`), then confirms it
   with `PUT`

## Decision Outcome

Chosen option: **1, a required `Idempotency-Key` header on every `POST`**, because it makes every retry
safe without guessing at business semantics, and most integrators already know the pattern.

Rules:

- The key is a client-chosen string of up to 255 characters; we recommend a UUID v4. It is scoped to
  the merchant (API key's account), so two merchants may use the same key.
- The first request with a key is processed and its response (status code and body) is stored. Any
  later request with the same key and **the same request body** receives the stored response, with a
  header `Idempotent-Replayed: true`.
- A request with the same key but a **different body** fails with `422` and the problem type
  `idempotency-key-reuse`. This catches client bugs that reuse keys.
- A request with a key whose first request is **still in progress** fails with `409` and
  `Retry-After: 1`. We do not wait or queue.
- Keys are kept for 24 hours. A retry after that is treated as a new request.
- `5xx` responses are not stored, so the client can retry them. Everything else, including `402`
  declines, is stored: retrying a declined payment with the same key returns the decline.

The key is claimed inside the same database transaction that creates the payment, so a crash between
the two is impossible:

```sql
CREATE TABLE payments.idempotency_keys (
    merchant_id   uuid        NOT NULL,
    key           text        NOT NULL CHECK (length(key) BETWEEN 1 AND 255),
    request_hash  bytea       NOT NULL,          -- SHA-256 of method, path and canonical JSON body
    status        text        NOT NULL CHECK (status IN ('in_progress', 'completed')),
    response_code smallint,
    response_body jsonb,
    created_at    timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (merchant_id, key)
);
CREATE INDEX idempotency_keys_created_at ON payments.idempotency_keys (created_at);
```

```rust
pub async fn claim(tx: &mut PgTransaction<'_>, m: MerchantId, key: &str, hash: &[u8])
    -> Result<Claim, ApiError>
{
    let inserted = sqlx::query!(
        "INSERT INTO payments.idempotency_keys (merchant_id, key, request_hash, status)
         VALUES ($1, $2, $3, 'in_progress')
         ON CONFLICT (merchant_id, key) DO NOTHING",
        m.0, key, hash,
    )
    .execute(&mut **tx)
    .await?
    .rows_affected() == 1;
    if inserted {
        return Ok(Claim::New);
    }
    let row = sqlx::query!(
        "SELECT request_hash, status, response_code, response_body
         FROM payments.idempotency_keys WHERE merchant_id = $1 AND key = $2",
        m.0, key,
    )
    .fetch_one(&mut **tx)
    .await?;
    match (row.request_hash == hash, row.status.as_str()) {
        (false, _) => Err(ApiError::IdempotencyKeyReuse),
        (true, "in_progress") => Err(ApiError::IdempotencyInProgress),
        (true, _) => Ok(Claim::Replay(row.response_code.unwrap(), row.response_body.unwrap())),
    }
}
```

The calls to the acquirer happen after the claim commits, so the `in_progress` row is visible to a
concurrent retry; the response is stored when the payment reaches its first final state.

### Consequences

- Good, because a retried `POST` can never create a second payment, refund or payout.
- Good, because the SDKs can retry timeouts and `5xx` automatically with a generated key.
- Good, because it is the convention most of our integrators already know.
- Bad, because integrators must send a header they might forget. We reject `POST` requests without it
  (`400`, problem type `idempotency-key-missing`) instead of making it optional, which adds friction
  during integration but keeps production safe.
- Bad, because the table grows with every mutating request. At the pilot's volume that is about
  200,000 rows a day; a cleanup job deletes rows older than 25 hours every 10 minutes.
- Neutral: a key only protects against retries of the same request. A buyer clicking "Pay" twice
  produces two requests with two keys unless the merchant's frontend prevents it. Our integration
  guide explains how to derive the key from the merchant's order ID.

### Confirmation

- An integration test fires 50 concurrent identical requests and asserts exactly one payment and 49
  replayed or `409` responses; it runs on every build.
- We track duplicate charges reported by merchants (support tag `duplicate-charge`). Target: zero
  caused by retries.

## Pros and Cons of the Options

### `Idempotency-Key` header

- Good, because it is generic, explicit and safe under concurrency.
- Bad, because it requires client cooperation and storage.

### Natural deduplication by order reference

- Good, because clients need to do nothing.
- Bad, because legitimate repeated payments (a buyer paying for two identical tickets in separate
  orders with a reused reference) would be blocked, and the time window is arbitrary.

### Two-step creation

- Good, because creation and confirmation are separate, which also suits 3-D Secure flows.
- Bad, because every integration needs two calls, and the `PUT` confirmation still needs protection
  against concurrent duplicates.

## More Information

- Part of the API conventions in
  [Expose a REST API described with OpenAPI](../../../../docs/adr/20250721-expose-a-rest-api-described-with-openapi.md).
- Pilot merchant interview notes on duplicate charges: PAY-63.
