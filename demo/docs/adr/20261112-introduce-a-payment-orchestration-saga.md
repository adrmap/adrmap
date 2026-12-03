---
title: Introduce a saga for payment orchestration
status: proposed
date: 2026-11-12
tags: [architecture, messaging]
deciders: [Ben Ortiz, Dana Ilić]
supersedes: []
---

## Context and Problem Statement

Refunds touch payments, the ledger and the payout service. Today a failure halfway leaves
the three out of step until someone fixes it by hand.

## Decision Outcome

Proposed: an orchestrated saga in the payments service, with a compensating step for each
forward step, persisted so it survives restarts.
