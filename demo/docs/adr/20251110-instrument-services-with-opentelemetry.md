---
title: Instrument everything with OpenTelemetry
status: accepted
date: 2025-11-10
tags: [observability, infrastructure, cost]
deciders: [Tomasz Wierzbicki, Chidi Eze, Priya Raman]
---

## Context and Problem Statement

On 2025-11-03 the monthly payout run took 3 hours instead of 25 minutes, and 2,700 payment webhooks
were delivered between 9 and 14 minutes late (INC-2025-031). It took four engineers most of the
afternoon to find out why: the payments outbox poller was competing with the payout run for database
connections, and RabbitMQ was fine all along. We had logs (unstructured, in three formats), a few
Prometheus metrics, and no way to follow one payment from the API request through the outbox, the
broker and the webhook delivery.

We are now live with 40 merchants and about 300,000 payments a month, and we plan to extract services
in 2026. Without request tracing, every incident that crosses a component boundary will look like
this one. How should we instrument the platform?

## Decision Drivers

- **Follow one payment end to end**, across HTTP, the outbox, the broker and future services.
- **No lock-in.** Observability vendors change pricing often; switching should mean changing an
  exporter, not re-instrumenting code.
- **Cost.** Our budget for observability is €3,000 per month in 2026.
- **Low effort for engineers.** Instrumentation should mostly come from libraries, not hand-written
  spans in every function.
- **No sensitive data in telemetry**: no IBANs, emails or names in attributes.

## Considered Options

1. OpenTelemetry SDKs in every component, an OpenTelemetry Collector, and a backend chosen
   separately
2. A commercial APM vendor's proprietary agent
3. Structured logs with a correlation ID only, no tracing

## Decision Outcome

Chosen option: **1, OpenTelemetry end to end**, because it is the only option that gives us tracing
across process boundaries without tying our code to one vendor.

- The Rust services use `tracing` with `tracing-opentelemetry` and the OTLP exporter. HTTP (axum,
  reqwest), sqlx and lapin (RabbitMQ) are instrumented by middleware, not by hand.
- Trace context travels in the W3C `traceparent` header over HTTP and as a message header on the
  broker, and is stored in the outbox row, so a consumer's span links to the request that created the
  event.
- Every span and log line carries `merchant.id` and, where available, `payment.id`. Those IDs are
  opaque. Personal data never goes into attributes; a collector processor drops known sensitive keys
  as a safety net.
- Each node runs a collector agent; a central collector gateway does tail sampling and exports to the
  backend. We start with a self-hosted Grafana stack (Tempo, Loki, Mimir) on object storage, because
  it fits the budget at our volume.

Tail sampling keeps everything that matters and a fraction of the rest:

```yaml
processors:
  tail_sampling:
    decision_wait: 10s
    policies:
      - name: errors
        type: status_code
        status_code: { status_codes: [ERROR] }
      - name: slow-requests
        type: latency
        latency: { threshold_ms: 800 }
      - name: payouts-and-refunds
        type: string_attribute
        string_attribute: { key: quaybridge.flow, values: [payout, refund] }
      - name: baseline
        type: probabilistic
        probabilistic: { sampling_percentage: 10 }
  attributes/scrub:
    actions:
      - { key: user.email, action: delete }
      - { key: http.request.header.authorization, action: delete }
      - { key: seller.iban, action: delete }
```

### Consequences

- Good, because an incident like INC-2025-031 becomes a trace search: slow outbox spans next to the
  payout run's connection waits.
- Good, because switching the backend means reconfiguring the collector's exporter.
- Good, because the service extraction planned for 2026 gets tracing for free when each new service
  uses the same instrumentation crate (`quaybridge-telemetry`).
- Bad, because we now run Tempo, Loki and Mimir. Estimated at 0.3 of a platform engineer.
- Bad, because tail sampling means a trace of a perfectly normal payment may not exist. Support
  cannot rely on traces to answer merchant questions; they use the payment's event history instead.
- Bad, because the Rust OpenTelemetry crates still change between minor versions. We pin versions
  and upgrade deliberately.

### Confirmation

- Every service exposes a trace for at least 99 % of sampled requests from ingress to database
  (measured by the share of spans with a parent).
- The game day in December 2025 reproduces INC-2025-031 in staging; the on-call engineer must find
  the cause from telemetry alone within 30 minutes.
- Monthly observability cost is reported in the platform review; the alarm threshold is €3,000.

## Pros and Cons of the Options

### OpenTelemetry end to end

- Good, because it is vendor-neutral and covers traces, metrics and logs.
- Good, because of broad library support.
- Bad, because we operate a backend and the collector pipeline.

### Commercial APM agent

- Good, because it is fast to set up and polished.
- Bad, because quotes for our host count and expected span volume were €7,800 to €11,000 per month,
  growing with every service.
- Bad, because proprietary agents for Rust are less mature than for Java or Node.

### Structured logs with a correlation ID

- Good, because it is cheap and simple.
- Bad, because it shows what happened but not where the time went, which was exactly the question
  in INC-2025-031.

## More Information

- Postmortem: [INC-2025-031, late webhooks during the November payout run](https://wiki.quaybridge.example/postmortems/inc-2025-031).
- The outbox contention found here also fed into
  [Stream domain events with change data capture](./20260511-stream-domain-events-with-change-data-capture.md).
- Instrumentation crate and conventions: PLAT-77.
