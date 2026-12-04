# Monorepos

When several packages of a repository have their own ADRs, adrmap puts them all on one site.

**Discovery.** Without `dirs` and `[[adr.packages]]` under `[adr]` in `adrmap.toml`, every build
looks for the ADR directories itself: every `docs/adr` directory of the repository, at any depth.
It skips what `.gitignore` ignores (e.g. `node_modules/`, also outside a git checkout), hidden
directories (`.git/`) and the site's output.

```text
docs/adr/                     global ADRs (no package)
packages/backend/docs/adr/    package "backend"
packages/frontend/docs/adr/   package "frontend"
node_modules/x/docs/adr/      ignored (.gitignore: node_modules)
```

`adrmap build` then reports `Rendered 4 ADRs from 3 locations`. A new ADR directory is picked up on
the next build (restart `adrmap preview` to watch it).

**Package name.** The name of the directory holding `docs/adr`: `packages/backend/docs/adr` →
`backend`. The root `docs/adr` has no package. Two directories with the same name
(`apps/api/docs/adr`, `services/api/docs/adr`) are an error: name them yourself.

**Configured packages.** To choose the names or use other directories, list them; then nothing is
discovered (the same holds when `dirs` is set):

```toml
[adr]
dirs = ["docs/adr"]               # global ADRs, optional

[[adr.packages]]
name = "backend"
dir = "services/api/decisions"

[[adr.packages]]
name = "frontend"
dir = "web/docs/adr"
```

**On the website** each package ADR has its package as a badge in the timeline and on its page,
and the [filters](website.md#filters) offer a package filter. Its page is `adr/<package>/<id>/`, so two
packages may have ADRs with the same file name (`adr/backend/20261201-use-postgres/` and
`adr/frontend/20261201-use-postgres/`). Global ADRs keep `adr/<id>/`, so a repository with only
`docs/adr` has the same URLs as before.

**References.** In `supersedes` and on the command line an ADR of another package is
`package/id`:

```yaml
supersedes: [backend/20261101-use-mysql]   # in a frontend ADR
```

A plain id means the ADR of the same package, or, when there is none, the global ADR with that id.
An unknown package or id is a [validation](ci-and-publishing.md#validation) error. `adrmap new --supersedes` and
`adrmap supersede` write the plain id within a package and `package/id` across packages.

```sh
adrmap new "Use GraphQL" --package frontend --supersedes backend/use-rest
adrmap status backend/use-mysql deprecated
```

`adrmap init` in a repository that already has several `docs/adr` directories (or one in a package)
creates only `adrmap.toml`, without `dirs`, and lists what it found; no new ADR. `adrmap migrate`
turns the `packages` of `.log4brains.yml` into `[[adr.packages]]` with their names.
