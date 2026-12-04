---
title: Record architecture decisions
status: accepted
date: 2025-06-09
tags: [process]
deciders: [Amara Okafor, Lukas Brandt, Priya Raman]
---

## Context

Quaybridge is three months old. Nine engineers are building a payments platform for online
marketplaces: buyers pay the marketplace, the marketplace keeps its commission and we pay out the
rest to its sellers. Our first pilot merchants go live in September, and we have already made
choices that will be expensive to undo: the language (Rust), the database (PostgreSQL), the shape of
the codebase and the card vault provider we are negotiating with.

So far these choices live in Slack threads, a few Notion pages and in people's heads. Three things
make that a problem now rather than later:

- **We will grow quickly.** The hiring plan takes us from 9 to roughly 25 engineers by spring 2026.
  Every new person will ask why the ledger is append-only or why we do not store card numbers, and
  the answer should not depend on who happens to be in the room.
- **We are regulated.** Our payment institution licence application asks how we manage ICT risk and
  change. Auditors and the national supervisor will ask to see the reasoning behind decisions that
  touch money movement and customer data, not just the result. A written, dated record answers most
  of those questions without a scramble.
- **We already disagree productively.** The modular monolith versus services discussion took four
  meetings, and two weeks later nobody could reconstruct which risks we had accepted.

We looked at keeping decisions in Notion, in the wiki, or in the repository next to the code. The
wiki is where documents go to be forgotten, and Notion pages are not reviewed the way code is.

## Decision

We will keep Architecture Decision Records (ADRs) in the monorepo, as Markdown files reviewed in pull
requests like any other change.

- Decisions that affect more than one package, or the company's risk posture, go in `docs/adr/`.
  Decisions that only affect one package go in that package's `docs/adr/` directory, e.g.
  `packages/ledger/docs/adr/`.
- One decision per file, named `YYYYMMDD-short-title.md`, with a YAML front matter carrying the
  title, status, date, tags and deciders. We use `adrmap` to validate the files in CI and to publish
  the log as an internal website.
- New ADRs start from the MADR template. Short decisions where the options are obvious may use the
  shorter Nygard template; the format matters less than writing it down.
- An ADR is written **before** the work starts, as `draft` while the author is still collecting
  facts and as `proposed` when it is ready for review. A proposed ADR needs approval from the owning
  team's lead and, for cross-cutting decisions, from the CTO. Anyone in engineering may comment.
- Accepted ADRs are not edited except for typos and links. When we change our mind we write a new ADR
  that supersedes the old one, and the old one's status becomes `superseded`. If a decision simply
  stops applying, for example because the system it governed was removed, its status becomes
  `deprecated` with a short note explaining why.
- Rejected proposals are kept. Knowing why we did *not* do something is often the most useful part
  of the log.

We will use a consistent, short list of tags: `architecture`, `api`, `database`, `messaging`,
`security`, `compliance`, `reliability`, `observability`, `infrastructure`, `frontend`,
`performance`, `integrations`, `process` and `cost`. New tags are added by changing this list.

## Status

Accepted on 2025-06-09 by the founding engineering team.

## Consequences

- Writing an ADR costs an author two to four hours for a typical decision. We think that is cheap
  compared with re-arguing the decision six months later, but we will watch whether people skip it
  for decisions that deserve one. The engineering leads review the log once a quarter and ask for
  missing ADRs.
- Pull requests that implement an accepted ADR link to it, so `git log` and the log explain each
  other.
- The record is honest only if it includes the decisions that turned out to be wrong. We commit to
  superseding rather than rewriting.
- Compliance can point the supervisor and auditors at the published log instead of preparing
  separate design documents. Nadia Rahimi (Compliance) will confirm in the first internal audit that
  this is sufficient.
- The first few ADRs will partly be retroactive: we will write up the decisions already made in
  practice (the monolith, PostgreSQL, the ledger model) within the next four weeks, with the options
  we actually considered rather than the ones that look good in hindsight.
