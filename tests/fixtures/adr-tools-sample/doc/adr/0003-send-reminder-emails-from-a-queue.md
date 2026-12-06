# 3. Send reminder emails from a queue

Date: 2016-03-04

## Status

Proposed

Amended by [6. Send reminders in a daily batch](0006-send-reminders-in-a-daily-batch.md)

## Context

Reminder emails are sent inside the request that confirms a booking. When the mail server is
slow, so is the booking page.

The worker is a decision worth writing down (see [ADR 1](0001-record-architecture-decisions.md)),
because it is the first process next to the booking service. It reads the session the same way
the service does ([sessions](./0002-keep-sessions-in-process-memory.md#context)).

Background: the [adr-tools example](https://github.com/npryce/adr-tools/blob/master/doc/adr/0001-record-architecture-decisions.md)
and the [ADR index](../README.md).

## Decision

Put a message on a queue and let a small worker send the email.

## Consequences

- Booking no longer waits for the mail server.
- One more process to deploy and watch.
