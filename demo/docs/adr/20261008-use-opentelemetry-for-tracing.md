---
title: Use OpenTelemetry for tracing
status: accepted
date: 2026-10-08
tags: [observability, operations]
deciders: [Farah Haddad, Chen Wei]
supersedes: []
---

## Context and Problem Statement

A payment now crosses four services; we cannot follow it through the logs.

## Decision Outcome

Every service exports OpenTelemetry traces over OTLP. The trace id travels in the Kafka
message headers, so one payment is one trace.
