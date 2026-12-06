# 6. Send reminders in a daily batch

## Status

Accepted

Amends [3. Send reminder emails from a queue](0003-send-reminder-emails-from-a-queue.md)

## Context

One message per booking floods the queue on busy days, and customers get several reminders in a
row when they book more than one slot.

## Decision

The worker collects the reminders of a day and sends one email per customer each morning.

## Consequences

Fewer emails. A reminder can now arrive up to a day later than the booking.
