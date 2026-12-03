---
title: Adopt a modular monolith for the payment core
status: superseded
date: 2026-07-02
tags: [architecture]
deciders: [Ben Ortiz, Ada Kovács]
supersedes: []
---

## Context and Problem Statement

We want clear module boundaries without the operational cost of many services.

## Decision Outcome

One deployable, with modules for checkout, payments, fraud scoring and the ledger,
talking only through published interfaces.

![Context map of the payment core](./img/context-map.svg)

### Consequences

- Good, because one deploy pipeline, one database.
- Bad, because a slow module (fraud scoring) shares the release cadence of the rest.
