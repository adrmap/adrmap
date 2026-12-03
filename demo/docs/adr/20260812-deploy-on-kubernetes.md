---
title: Deploy services on managed Kubernetes
status: accepted
date: 2026-08-12
tags: [infrastructure, operations]
deciders: [Farah Haddad, Ben Ortiz]
supersedes: []
---

## Context and Problem Statement

We run on hand-managed VMs; deploys are slow and environments drift.

## Decision Outcome

All services run on the managed Kubernetes offering of our cloud provider, deployed with
Helm charts from CI. Each service gets its own namespace, and resource limits are mandatory.

### Consequences

- Good, because environments are reproducible.
- Bad, because the team needs Kubernetes skills; we budget training time.
