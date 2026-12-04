---
title: Orchestrate payment capture with a saga
status: accepted
date: 2026-04-20
tags: [architecture, reliability, messaging]
deciders: [Priya Raman, Lukas Brandt, Ingrid Solberg]
---

## Context and Problem Statement

Until February, capturing a payment was one database transaction: update the payment, book the ledger
entries, accrue the seller's payout. Since the ledger became its own service with its own database
([Extract the ledger into its own service](../../../ledger/docs/adr/20260216-extract-the-ledger-into-its-own-service.md)),
the same flow spans the acquirer, two services and Kafka, and no single transaction covers it:

```mermaid
sequenceDiagram
    autonumber
    participant M as Merchant
    participant P as Payments (saga)
    participant A as Acquirer (via vault proxy)
    participant K as Kafka
    participant L as Ledger
    M->>P: POST /v1/payments/{id}/capture
    P->>P: state = CAPTURE_REQUESTED (outbox: capture.requested)
    P->>A: Capture 199.90 EUR
    A-->>P: Captured, ref A7Q2-0091
    P->>K: payment.captured (via outbox)
    K->>L: payment.captured
    L->>L: Book buyer → merchant → seller split
    L->>K: ledger.booking.completed
    K->>P: ledger.booking.completed
    P->>P: state = CAPTURED
    P-->>M: webhook payment.captured
    Note over P,L: If booking fails (unknown seller account,<br/>currency not enabled), Payments compensates:<br/>refund at the acquirer, state = CAPTURE_REVERSED
```

During the first three weeks after the extraction we found 37 payments that the acquirer had captured
but the ledger had never booked, because the ledger rejected the event (a seller deleted between
authorisation and capture) and nobody acted on the rejection. The money was in our settlement account
with no owner in the books. How do we keep a multi-step capture consistent across services?

## Decision Drivers

- No captured money without ledger entries, and no ledger entries without captured money, for longer
  than a bounded time (target: 5 minutes)
- Every payment's progress must be visible in one place, for support and for audits
- Failures that need a human must surface as work items, not as log lines
- Peak load: 380 captures per second expected for Black Friday 2026
- The payments team (7 engineers) must be able to change the flow without coordinating a release
  with the ledger team

## Considered Options

1. An orchestrated saga: the payments service drives each payment through an explicit state machine,
   reacts to events, and runs compensations
2. Choreography: every service reacts to the previous service's events, no central coordinator
3. A workflow engine (Temporal) running the capture flow as durable workflow code

## Decision Outcome

Chosen option: **1, an orchestrated saga inside the payments service**, because payments already owns
the payment's lifecycle, the state machine makes every in-between state explicit and queryable, and it
needs no new infrastructure.

The state machine is ordinary Rust, persisted in the `payments.payment` row. Each transition writes
the new state and the outgoing command or event to the outbox in one transaction:

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, sqlx::Type)]
#[sqlx(type_name = "capture_state", rename_all = "SCREAMING_SNAKE_CASE")]
pub enum CaptureState {
    Authorized,
    CaptureRequested,
    CapturedAtAcquirer,
    Captured,
    CaptureReversing,
    CaptureReversed,
    NeedsAttention,
}

impl CaptureState {
    pub fn on(self, event: &SagaEvent) -> Result<(CaptureState, Vec<Command>), InvalidTransition> {
        use CaptureState::*;
        Ok(match (self, event) {
            (Authorized, SagaEvent::CaptureRequested { amount }) =>
                (CaptureRequested, vec![Command::CaptureAtAcquirer { amount: *amount }]),
            (CaptureRequested, SagaEvent::AcquirerCaptured { reference }) =>
                (CapturedAtAcquirer, vec![Command::PublishCaptured { reference: reference.clone() }]),
            (CapturedAtAcquirer, SagaEvent::LedgerBooked) => (Captured, vec![Command::NotifyMerchant]),
            (CapturedAtAcquirer, SagaEvent::LedgerRejected { reason }) =>
                (CaptureReversing, vec![Command::RefundAtAcquirer { reason: reason.clone() }]),
            (CaptureReversing, SagaEvent::AcquirerRefunded) =>
                (CaptureReversed, vec![Command::NotifyMerchant]),
            (state, SagaEvent::DeadlineExceeded) if state != Captured =>
                (NeedsAttention, vec![Command::OpenOpsCase]),
            (state, event) => return Err(InvalidTransition::new(state, event)),
        })
    }
}
```

- **Deadlines.** Every non-final state has a deadline (acquirer capture: 2 minutes, ledger booking: 5
  minutes, refund: 1 hour). A sweeper finds payments past their deadline and sends `DeadlineExceeded`,
  which moves them to `NeedsAttention` and opens a case in the operations back office.
- **Compensation.** If the ledger rejects a booking, the saga refunds the capture at the acquirer and
  tells the merchant with a `payment.capture_reversed` webhook. We prefer returning money to the buyer
  over holding money we cannot account for.
- **Idempotency.** Commands to the acquirer carry the payment ID as the acquirer's idempotency
  reference; events carry IDs that consumers deduplicate on. A redelivered event that does not match
  the current state is acknowledged and ignored, with a metric.
- **Ownership.** The ledger only books or rejects. It does not know the saga exists.

### Consequences

- Good, because every in-flight capture has an explicit state and a deadline. "Captured but not
  booked" becomes a dashboard number, not a reconciliation surprise.
- Good, because the flow is plain code in one service, tested with table-driven tests over the
  transition function.
- Good, because no new infrastructure is needed.
- Bad, because the payments service now knows the shape of the whole flow; adding a step owned by
  another team (for example, risk scoring before capture) means changing the saga.
- Bad, because compensations are visible to buyers: a reversed capture shows up on their statement as
  a charge and a refund. We expect this for fewer than 1 in 50,000 payments.
- Bad, because the sweeper and the state machine are code we maintain ourselves, including its
  persistence and timeouts, which a workflow engine would have given us.

### Confirmation

- Metric and alert: payments in `CapturedAtAcquirer` for more than 5 minutes (alert at 10) and any
  payment in `NeedsAttention`.
- The daily reconciliation between acquirer settlement and ledger shows zero captured-but-unbooked
  payments older than one day.
- The transition function has 100 % branch coverage, enforced in CI for this module.

## Pros and Cons of the Options

### Orchestrated saga in the payments service

- Good, because of explicit states, deadlines and one owner.
- Bad, because the orchestrator couples to every step.

### Choreography

- Good, because services stay decoupled and new consumers need no change in payments.
- Bad, because nobody owns the flow; the 37 unbooked payments were exactly a choreography failure.
- Bad, because answering "where is this payment stuck?" needs events from several services.

### Temporal

- Good, because durable timers, retries and history come built in, and workflow code reads like the
  happy path.
- Bad, because it is a stateful cluster (or a cloud service holding payment metadata outside the EU,
  in the offering we evaluated) that the platform team would operate for one workflow.
- Bad, because workflow code must be deterministic and versioned carefully; the team has no
  experience with this and the Rust SDK was still pre-release when we evaluated it.
- We will look again if we end up with more than three flows of this kind.

## More Information

- The 37 unbooked payments: [INC-2026-011](https://wiki.quaybridge.example/postmortems/inc-2026-011).
- Black Friday load test of the saga at 450 captures per second: PAY-377.
- Events and topics: [Adopt Kafka as the event backbone](../../../../docs/adr/20260202-adopt-kafka-as-the-event-backbone.md).
