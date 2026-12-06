# 5. Keep sessions in Redis

Date: 2016-04-01

## Status

Accepted

Supersedes [2. Keep sessions in process memory](0002-keep-sessions-in-process-memory.md)

## Context

The booking service now runs as three instances behind a load balancer, and every deploy logs
users out. [The old decision][old] did not plan for more than one instance.

## Decision

Sessions move to a shared Redis, with a 30-day expiry.

## Consequences

Deploys and restarts keep users logged in. Redis becomes a dependency of the login path.

[old]: 0002-keep-sessions-in-process-memory.md
