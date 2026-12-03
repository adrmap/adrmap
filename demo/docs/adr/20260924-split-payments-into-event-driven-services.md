---
title: Split the payment core into event-driven services
status: accepted
date: 2026-09-24
tags: [architecture, messaging]
deciders: [Ben Ortiz, Ada Kovács, Farah Haddad]
supersedes: [20260702-adopt-a-modular-monolith]
---

## Context and Problem Statement

Fraud scoring needs to deploy daily, the ledger quarterly. Sharing one release train with
the modular monolith slows both down.

## Decision Outcome

The payment core becomes four services that talk through events on Kafka. Each service owns
its tables; the ledger is the only writer of balances.

```mermaid
sequenceDiagram
    participant C as Checkout
    participant P as Payments
    participant F as Fraud scoring
    participant L as Ledger
    C->>P: CreatePayment
    P->>F: PaymentRequested
    F-->>P: RiskScored (score=12)
    P->>L: PaymentCaptured
    L-->>C: BalanceUpdated
```

Events are versioned Avro records. A consumer acknowledges only after its own transaction
commits:

```rust
pub async fn handle(event: PaymentCaptured, tx: &mut Transaction<'_>) -> Result<()> {
    // Idempotent: the event id is the primary key of the entry.
    sqlx::query!(
        "INSERT INTO ledger_entries (event_id, account, amount) VALUES ($1, $2, $3)
         ON CONFLICT (event_id) DO NOTHING",
        event.id, event.account, event.amount_minor,
    )
    .execute(&mut **tx)
    .await?;
    Ok(())
}
```

### Consequences

- Good, because each service deploys on its own cadence.
- Good, because the event log doubles as an audit trail.
- Bad, because we now operate Kafka and need end-to-end tracing.
