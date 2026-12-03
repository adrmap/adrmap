---
title: Keep feature flags in config files
status: deprecated
date: 2026-09-03
tags: [operations, process]
deciders: [Eli Novak]
supersedes: []
---

## Context and Problem Statement

We need to ship dark launches without a flag service.

## Decision Outcome

Flags live in `config/flags.yaml`, read at startup. Deprecated since the move to the
hosted flag service: changing a flag should not need a deploy.
