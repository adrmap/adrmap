# 3. Send reminder emails from a queue

Date: 2016-03-04

## Status

Proposed

## Context

Reminder emails are sent inside the request that confirms a booking. When the mail server is
slow, so is the booking page.

## Decision

Put a message on a queue and let a small worker send the email.

## Consequences

- Booking no longer waits for the mail server.
- One more process to deploy and watch.
