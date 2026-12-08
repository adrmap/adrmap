---
title: Publish order events to a message queue
status: proposed
date: 2026-03-16
tags: [messaging, infrastructure]
deciders: [Chloé Martin]
---

## Context and Problem Statement

The warehouse team wants to know when an order is placed, without polling `/orders`. How do we tell
them?

## Considered Options

- A message queue (RabbitMQ), with an `order.placed` event
- A webhook to the warehouse service
- Let them poll

## Decision Outcome

Proposed: publish an `order.placed` event to RabbitMQ after the order is stored. Not decided yet: the
warehouse team still has to confirm they can consume from RabbitMQ.
