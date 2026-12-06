# Migrating from adr-tools

`adrmap migrate` converts an [adr-tools](https://github.com/npryce/adr-tools) project to adrmap in
place. adr-tools keeps the metadata of an ADR (number, date, status, links) in the Markdown body and
numbers the files (`0001-record-architecture-decisions.md`). adrmap keeps the metadata in a YAML
frontmatter and names the files by date (`20160212-record-architecture-decisions.md`). The migration
does that conversion for you.

## Steps

Run these in the root of the repository, on a clean working tree, so `git status` and `git diff`
show exactly what changed and `git checkout . && git clean -fd` undoes it.

```sh
adrmap migrate --dry-run   # 1. see what would change; nothing is written
adrmap migrate             # 2. convert
git status                 # 3. review: the renamed ADRs and the new adrmap.toml
adrmap check               # 4. validate; it must succeed
adrmap preview --open      # 5. look at the site
```

Fix the files listed under **Fix by hand** in the report (see below), then commit.

adrmap finds the ADR folder like adr-tools does: the first line of `.adr-dir`, or `doc/adr` when
there is no `.adr-dir`. If the repository also has a `.log4brains.yml`, say which one to migrate:
`adrmap migrate --from adr-tools` (or `--from log4brains`).

## What it converts

**`adrmap.toml`** is created with the name of the repository folder as `[project] name` and the ADR
folder as `[adr] dirs`, e.g. `dirs = ["doc/adr"]`. The ADR folder stays where it is, and
`.adr-dir` is kept.

**Every ADR** (`NNNN-*.md` in the ADR folder): the title, the `Date:` line and the `## Status`
section become the frontmatter, and are removed from the body. Everything else stays byte for byte.

```markdown
# 5. Keep sessions in Redis                       ---
                                                  title: Keep sessions in Redis
Date: 2016-04-01                                  status: accepted
                                                  date: 2016-04-01
## Status                                    →    tags: []
                                                  deciders: []
Accepted                                          supersedes: [20160220-keep-sessions-in-process-memory]
                                                  ---
Supersedes [2. Keep sessions ...](0002-...)
                                                  ## Context
## Context                                        ...
...
```

- **Title**: the first `# N. Title` heading, without the number.
- **Date**: the `Date: YYYY-MM-DD` line.
- **Status**: the first word of the first line of the `## Status` section, in any case:
  `accepted`, `proposed`, `rejected`, `deprecated`, `superseded` or `draft`. Anything else
  (e.g. `In discussion`) becomes `draft`, with a warning. No status at all is `draft` too.
- **Supersede links**: `Superseded by [5. ...](0005-....md)` makes the ADR `superseded`, and the ADR
  it links to gets it in its `supersedes` list. `Supersedes [2. ...](0002-....md)` does the same
  from the other side. Either line is enough; adr-tools writes both. The site then shows
  "Superseded by" on the old ADR and "Supersedes" on the new one.
- **File name**: `NNNN-slug.md` becomes `YYYYMMDD-slug.md`, from the `Date:` line; the slug is
  kept. If two ADRs end up with the same name, the later one gets `-2`, `-3`, ... The
  `supersedes` lists use the new names.

Files whose name does not start with a number (e.g. a `README.md`) are not ADRs: they are left
alone.

## The report

For every ADR the report shows the old and the new name, the extracted `title`, `status` and
`date`, and its warnings. With `--dry-run` it also prints the `adrmap.toml` to be created. Then it
validates the migrated ADRs (the same checks as `adrmap check`) and ends with a summary:

```
doc/adr/0004-split-the-admin-ui.md → doc/adr/20160310-split-the-admin-ui.md
  title:      Split the admin UI
  status:     draft
  date:       2016-03-10
  tags:       -
  deciders:   -
  warning: unknown status `In discussion`, set to draft
...
Fix by hand:
  doc/adr/0006-use-redis-for-caching.md: no `Date:` line

Summary: 5 migrated, 1 skipped, 1 with warnings, 0 ignored, 5 renamed
```

**Skipped** files are not changed and keep their name. adrmap skips an ADR when:

- it has no `Date:` line, or the date is not `YYYY-MM-DD`,
- it has no `# N. Title` heading at the top,
- it already has a YAML frontmatter.

Convert these by hand: add a frontmatter (see [ADR format](adr-format.md)), remove the title, the
`Date:` line and the `## Status` section from the body, and rename the file to `YYYYMMDD-slug.md`.
`adrmap check` reports every file it still cannot read.

## Running it again

If `adrmap.toml` already exists, `adrmap migrate` stops ("already migrated?") and changes nothing.
`--force` migrates anyway and overwrites `adrmap.toml`; ADRs that already have a frontmatter are
skipped.

## Known limitations

- Markdown links between ADRs in the body (e.g. "see [3. Use Kafka](0003-use-kafka.md)") are not
  rewritten to the new file names yet: `adrmap check` warns about them ("link target not found").
  Fix them by hand for now.
- Links of the `## Status` section other than `Supersedes` / `Superseded by` (`Amends`,
  `Amended by`, `Clarifies` and other `adr link` relations) have no adrmap field: they stay in the
  body as text, where the `## Status` section was.
- A missing date is not taken from the git history.
- adr-tools itself does not understand the migrated files: use `adrmap new` and
  `adrmap supersede` from now on.
- There is no command to undo the migration: use git.
