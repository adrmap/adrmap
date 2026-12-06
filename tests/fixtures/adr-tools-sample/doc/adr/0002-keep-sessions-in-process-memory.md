# 2. Keep sessions in process memory

Date: 2016-02-20

## Status

Superseded by [5. Keep sessions in Redis](0005-keep-sessions-in-redis.md)

## Context

The booking service runs as a single instance and logins must be fast.

## Decision

Sessions are kept in a hash map inside the service process.

## Consequences

A restart logs every user out. A second instance would not see the sessions of the first.
