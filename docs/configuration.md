# Configuration

`adrmap.toml` in the repository root; every key is optional:

```toml
[project]
name = "my-project"     # site title (header and browser tab), defaults to the directory name
logo = "docs/logo.svg"  # image in the header, relative to the repository root; unset: no logo
favicon = "docs/icon.png" # browser tab icon; defaults to the logo, else the adrmap icon

[adr]
dirs = ["docs/adr"]     # ADR directories, relative to the repository root; unset (with no
                        # [[adr.packages]]): every docs/adr is discovered, see Monorepos
template = "madr"       # template of new ADRs: madr | nygard | path of a file

[[adr.packages]]        # a package of a monorepo with its ADR directory; repeat for more
name = "backend"
dir = "packages/backend/docs/adr"

[build]
out_dir = ".adrmap/out" # where `adrmap build` writes the site

[theme]
primary_color = "#e4572e" # colour of links and highlights, #rgb or #rrggbb (light and dark mode)
style = "default"       # look of the site: default | docs | timeline | dashboard | editorial,
                        # see Themes
```

The logo and favicon are copied into the site (`assets/logo.<ext>`, `assets/favicon.<ext>`), so
they show from `file://` too. A logo or favicon that does not exist, a `primary_color` that is not
`#rgb`/`#rrggbb`, or an unknown `style` is an error like an invalid ADR: `build` fails with exit code 1
(`adrmap.toml: project.logo: file not found: docs/nincs.svg`), `preview` shows it in the warning
banner and leaves the setting out. Pick a `primary_color` readable on both white and dark
backgrounds.

More on the settings: ADR directories and packages in [Monorepos](monorepo.md), templates in
[ADR format → Templates](adr-format.md#templates), the styles in [The website → Themes](website.md#themes).
