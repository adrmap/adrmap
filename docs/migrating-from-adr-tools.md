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
- **Date**: the `Date: YYYY-MM-DD` line. Without one (or with a date in another format), the date
  the file was first committed (`git log --diff-filter=A --follow`), with the warning
  "date taken from git history"; if the file is not committed or there is no git, the day of the
  migration, with the warning "date missing, using today". Check these dates.
- **Status**: the first word of the first line of the `## Status` section, in any case:
  `accepted`, `proposed`, `rejected`, `deprecated`, `superseded` or `draft`. Anything else
  (e.g. `In discussion`) becomes `draft`, with a warning. No status at all is `draft` too.
- **Supersede links**: `Superseded by [5. ...](0005-....md)` makes the ADR `superseded`, and the ADR
  it links to gets it in its `supersedes` list. `Supersedes [2. ...](0002-....md)` does the same
  from the other side. Either line is enough; adr-tools writes both (`adr new -s` spells them
  `Superceded by` / `Supercedes`, which is understood too). The site then shows
  "Superseded by" on the old ADR and "Supersedes" on the new one.
- **File name**: `NNNN-slug.md` becomes `YYYYMMDD-slug.md`, from the date; the slug is kept. If
  two ADRs end up with the same name, the later one gets `-2`, `-3`, ... The `supersedes` lists
  use the new names.
- **Links between ADRs** in the body follow the new names: `[ADR 1](0001-record-architecture-decisions.md)`
  becomes `[ADR 1](20160212-record-architecture-decisions.md)`. This covers inline links, images
  and reference definitions (`[1]: 0001-....md`); a `./` in front and an anchor (`#context`) are
  kept. Only the link target changes, the rest of the text stays byte for byte. External links
  (`https://.../0001-....md`), absolute links and links to other files (`../README.md`) are left
  alone. On the site, a link to another ADR goes to its page.
- **Other relations**: `Amends`, `Amended by`, `Clarifies`, `Clarified by` and every other
  `adr link` line of the `## Status` section have no adrmap field. They stay in the body as text,
  each in its own paragraph where the `## Status` section was, with the link rewritten:

  ```markdown
  ---
  title: Help scripts
  ...
  ---

  Amends [5. Help comments](20160213-help-comments.md)

  ## Context
  ```

Files whose name does not start with a number (e.g. a `README.md`) are not ADRs: they are left
alone.

## The report

For every ADR the report shows the old and the new name, the extracted `title`, `status` and
`date`, how many of its links are rewritten to the new names, and its warnings. With `--dry-run` it also prints the `adrmap.toml` to be created. Then it
validates the migrated ADRs (the same checks as `adrmap check`) and ends with a summary:

```
doc/adr/0003-send-reminder-emails.md → doc/adr/20160304-send-reminder-emails.md
  title:      Send reminder emails
  status:     proposed
  date:       2016-03-04
  tags:       -
  deciders:   -
  links:      3 rewritten to the new names
doc/adr/0004-split-the-admin-ui.md → doc/adr/20160310-split-the-admin-ui.md
  title:      Split the admin UI
  status:     draft
  date:       2016-03-10
  tags:       -
  deciders:   -
  warning: unknown status `In discussion`, set to draft
doc/adr/0006-send-reminders-in-a-batch.md → doc/adr/20160502-send-reminders-in-a-batch.md
  ...
  warning: no `Date:` line: date taken from git history (2016-05-02)
...
Summary: 6 migrated, 0 skipped, 2 with warnings, 0 ignored, 6 renamed, 5 links rewritten
```

**Skipped** files are not changed and keep their name. adrmap skips an ADR when:

- it has no `# N. Title` heading at the top,
- it already has a YAML frontmatter.

Convert these by hand: add a frontmatter (see [ADR format](adr-format.md)), remove the title, the
`Date:` line and the `## Status` section from the body, and rename the file to `YYYYMMDD-slug.md`.
`adrmap check` reports every file it still cannot read.

## Running it again

If `adrmap.toml` already exists, `adrmap migrate` stops ("already migrated?") and changes nothing.
`--force` migrates anyway and overwrites `adrmap.toml`; ADRs that already have a frontmatter are
skipped.

## Example: adr-tools itself

The ADRs of adr-tools (`doc/adr` of [npryce/adr-tools](https://github.com/npryce/adr-tools)) migrate
cleanly; CI checks this on every change of adrmap:

```sh
git clone https://github.com/npryce/adr-tools /tmp/adr-tools && cd /tmp/adr-tools
adrmap migrate --dry-run   # 0001-... → 20160212-..., the links to rewrite; git status stays clean
adrmap migrate && adrmap check
grep -rn '](0[0-9]\{3\}-' doc/adr   # no match: every link uses the new names
adrmap preview --open
```

`9. Help scripts` keeps `Amends [5. Help comments](20160213-help-comments.md)` at the top of its
body, and `5. Help comments` keeps `Amended by [9. Help scripts](20180626-help-scripts.md)`; both
link to the other ADR's page on the site.

## Known limitations

- Only links in the ADR folder itself are rewritten: `../adr/0002-x.md` or a link from a file
  outside the ADR folder (a `README.md`) keeps the old name; `adrmap check` warns about the ones
  in ADRs ("link target not found"). A link target written with escapes (`0002-a\_b.md`) is not
  rewritten either.
- Relations other than supersede (`Amends`, `Clarifies`, ...) are text in the body, not
  metadata: the site does not show them in the ADR's header.
- A date taken from git history is the date of the commit that added the file, which may be later
  than the decision.
- adr-tools itself does not understand the migrated files: use `adrmap new` and
  `adrmap supersede` from now on.
- There is no command to undo the migration: use git.
