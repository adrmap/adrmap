---
title: Serve the JSON API with node:http, no web framework
status: accepted
date: 2026-03-02
tags: [api, dependencies]
deciders: [Ben Okafor, Chloé Martin]
---

## Context and Problem Statement

The service exposes a few JSON endpoints (`/orders`). Do we use a web framework such as Express or
Fastify?

## Decision Outcome

Chosen option: **`node:http` with a small router** (`src/server.js`). Request bodies are JSON,
responses are JSON with a proper status code; errors are `{"error": "<message>"}`.

### Consequences

- Good: no dependency, nothing to keep up to date.
- Bad: if the API grows past a dozen routes, revisit this decision.
