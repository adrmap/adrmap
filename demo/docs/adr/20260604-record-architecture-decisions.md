---
title: Record architecture decisions
status: accepted
date: 2026-06-04
tags: [process]
deciders: [Ada Kovács, Ben Ortiz]
supersedes: []
---

## Context and Problem Statement

Northwind Payments grew from one team to five in a year. Decisions about the payment
platform are scattered across chat threads and meeting notes, and new engineers keep
asking *why* things are the way they are.

## Decision Outcome

We record every significant architecture decision as a Markdown ADR in `docs/adr/`,
reviewed in pull requests and published with adrmap.

### Consequences

- Good, because the reasoning travels with the code.
- Bad, because writing an ADR takes some time for every decision.
