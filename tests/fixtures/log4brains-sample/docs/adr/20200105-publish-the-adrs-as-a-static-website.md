# Publish the ADRs as a static website

- Status: accepted
- Deciders: Alice Example, [Carol Example](mailto:carol@example.com)
- Date: 2020-01-05
- Tags: doc ci

Technical Story: the wiki copies were always out of date.

## Context and Problem Statement

Copying the ADRs to the wiki by hand did not work: the copies were never up to date.

## Decision Outcome

Chosen option: build a static website from the ADRs in CI.

```sh
adrmap build
```
