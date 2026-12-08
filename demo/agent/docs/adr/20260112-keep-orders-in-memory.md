---
title: Keep orders in memory
status: superseded
date: 2026-01-12
tags: [database, persistence]
deciders: [Ana Souza, Ben Okafor]
---

## Context and Problem Statement

The first version of the service must show the order flow to the shop team within a week. Where do we
keep the orders?

## Decision Outcome

Orders live in a `Map` in the process (`src/orders.js`). They are lost on every restart, which is
fine for the prototype.

### Consequences

- Good: no database to run, nothing to install.
- Bad: not usable beyond the prototype. Revisit before the first real customer.
