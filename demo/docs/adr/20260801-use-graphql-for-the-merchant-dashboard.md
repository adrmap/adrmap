---
title: Use GraphQL for the merchant dashboard
status: rejected
date: 2026-08-01
tags: [api, frontend]
deciders: [Dana Ilić, Eli Novak]
supersedes: []
---

## Context and Problem Statement

The dashboard makes many small requests per screen. A GraphQL gateway could batch them.

## Decision Outcome

Rejected. The dashboard reuses the public REST API instead; we add a few aggregate
endpoints where screens need them. One API surface is easier to secure and document.
