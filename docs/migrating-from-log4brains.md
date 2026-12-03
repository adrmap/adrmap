# Migrating from log4brains

`adrmap migrate` converts a [log4brains](https://github.com/thomvaill/log4brains) project to
adrmap in place. adrmap is not a drop-in replacement: it has its own config file (`adrmap.toml`)
and keeps the ADR metadata in a YAML frontmatter instead of the Markdown body. The migration does
that conversion for you.

## Steps

Run these in the root of the repository (where `.log4brains.yml` is), on a clean working tree, so
`git diff` shows exactly what changed and `git checkout .` undoes it.

```sh
adrmap migrate --dry-run   # 1. see what would change; nothing is written
adrmap migrate             # 2. convert
git diff                   # 3. review
adrmap build               # 4. build the site; it must succeed
```

Fix the files listed under **Fix by hand** in the report (see below), then commit. Once you are
happy, delete `.log4brains.yml.bak` and remove `log4brains` from your `devDependencies`
(`npm i -D adrmap` takes its place, see the README).

## What it converts

**`.log4brains.yml` → `adrmap.toml`**

| log4brains                       | adrmap                     |
| -------------------------------- | -------------------------- |
| `project.name`                   | `[project] name`           |
| `project.adrFolder`              | `[adr] dirs`               |
| `project.packages[]`             | `[[adr.packages]]`: `name`, and `adrFolder` as `dir` |

The ADRs of a package become ADRs of that package on the site (`adr/<package>/<id>/`, see
[Monorepos](../README.md#monorepos)). A package without a `name` becomes a further entry of
`[adr] dirs`. `tz` and the other package fields (`path`) are not used. The old file is renamed to `.log4brains.yml.bak`,
not deleted.

**Every ADR** (`*.md` in the ADR folders): the first `# Title` heading and the metadata list below
it become the frontmatter, and both are removed from the body. Everything else stays byte for byte.

```markdown
# Use Postgres                                ---
                                              title: Use Postgres
- Status: accepted                            status: accepted
- Deciders: Alice, [Bob](https://...)    →    date: 2020-01-01
- Date: 2020-01-01                            tags: [db, sql]
- Tags: db sql                                deciders: [Alice, Bob]
                                              supersedes: []
## Context and Problem Statement              ---
...
                                              ## Context and Problem Statement
                                              ...
```

- Keys are case-insensitive (`Status`, `status`); `-` and `*` bullets both work; HTML comments such
  as `<!-- optional -->` are dropped from the values.
- `Deciders` is comma-separated; links become their text (`[Bob](https://...)` → `Bob`).
- `Tags` are space and/or comma separated, as in log4brains.
- `Status: superseded by [20200105-b](20200105-b.md)` → `status: superseded` here, and this ADR is
  added to the `supersedes` list of `20200105-b`. The site then shows "Superseded by" on the old
  ADR and "Supersedes" on the new one.
- A missing `Date` is taken from the file name (`20200110-use-postgres.md` → `2020-01-10`), with a
  warning.
- A missing `Status` becomes `draft`, with a warning.
- `index.md` and `template.md` in the ADR folders are not ADRs: they are left alone (adrmap ignores
  them when it builds the site).

## The report

For every file the report shows the extracted `title`, `status`, `date`, `tags` and `deciders`, and
its warnings. With `--dry-run` it also prints the `adrmap.toml` to be created. Then it validates the
migrated ADRs (the same checks as `adrmap build`, e.g. a `supersedes` pointing to an unknown ADR)
and ends with a summary:

```
Fix by hand:
  docs/adr/20200101-use-kafka.md: unknown status `in progress` (allowed: draft, proposed, accepted, rejected, deprecated, superseded)
  docs/adr/use-redis.md: no `Date`, and the file name has no YYYYMMDD- prefix

Summary: 4 migrated, 2 skipped, 1 with warnings, 2 ignored
```

**Skipped** files are not changed. adrmap skips an ADR when:

- its status is not one of `draft`, `proposed`, `accepted`, `rejected`, `deprecated`, `superseded`
  (log4brains allows custom ones, adrmap does not),
- it has no (valid) `Date` and its file name does not start with `YYYYMMDD-`,
- it has no `# Title` heading at the top,
- it already has a YAML frontmatter.

Convert these by hand: add a frontmatter (see [ADR format](../README.md#adr-format)) and remove the
title and the metadata list from the body. `adrmap build` reports every file it still cannot read.

## Running it again

If `adrmap.toml` already exists, `adrmap migrate` stops ("already migrated?") and changes nothing.
`--force` migrates anyway and overwrites `adrmap.toml`; ADRs that already have a frontmatter are
skipped, so it is safe on a half-migrated project, but `.log4brains.yml` must be there.

## Known limitations

- Dates and authors are not taken from the git history.
- Only log4brains' default MADR layout is understood: the metadata list must be right below the
  first `# Title`. A list item with another key (e.g. `- Owner: ...`) ends the list; it and the
  items after it stay in the body.
- There is no command to undo the migration: use git.
