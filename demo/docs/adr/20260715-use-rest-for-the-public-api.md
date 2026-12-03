---
title: Use REST with JSON for the public API
status: accepted
date: 2026-07-15
tags: [api]
deciders: [Chen Wei, Dana Ilić]
supersedes: []
---

## Context and Problem Statement

Merchants integrate with us from every language imaginable; the API must be boring.

## Decision Outcome

Resource-oriented REST, JSON bodies, an OpenAPI 3.1 document as the contract, and
idempotency keys on every `POST`:

```http
POST /v1/payments HTTP/1.1
Idempotency-Key: 9f1c2d1e-5b1a-4c8e-9a51-2e1f0c6b7d10
Content-Type: application/json

{ "amount": 4200, "currency": "EUR", "source": "tok_visa" }
```
