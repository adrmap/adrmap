# The website

The site has two panels. On the left is a timeline of every ADR, newest first and grouped by month
("2026 December"), each entry with its title, date and a color-coded status badge. On the right is the
selected ADR. The home page shows an overview: the project name, the number of ADRs by status and
the latest decision. The ADR you are reading is highlighted in the timeline.

Clicking a link loads the ADR in place, without a full page reload. The address bar changes to
`…/adr/<id>/`, and the browser's back and forward buttons work. Every ADR also has its own complete
page, so links can be shared and refreshed, and the site works with JavaScript off and when opened
from `file://`. In those cases links are ordinary page loads. On narrow screens the timeline folds
away behind a **Menu** button.

## Themes

`[theme] style` in `adrmap.toml` picks one of five built-in looks. Every style has the same features:
timeline, search, filters, dark mode, logo and `primary_color`. Only the design and the home page
differ. The other `[theme]` settings are in [Configuration](configuration.md).

```toml
[theme]
style = "timeline"   # default | docs | timeline | dashboard | editorial
```

| Style | Look |
|---|---|
| `default` | Today's simple two-panel site (also used when `style` is unset). |
| `docs` | A documentation-site look: top bar with the search in the middle, quiet sidebar, roomy type. The home page shows status chips and the recent decisions as cards. |
| `timeline` | The timeline is the hero: a line with status-coloured dots and cards in the sidebar, the whole history as one large timeline on the home page, and a metadata card on top of every ADR. |
| `dashboard` | App-like: a compact dark sidebar and a home page with status tiles, recent decisions, a tag cloud, the deciders and a card grid. |
| `editorial` | Typography first: system serif fonts, a narrow column, minimal chrome, and the metadata in a margin column on wide screens. |

| Style | Home page | ADR page |
|---|---|---|
| `default` | <img src="themes/default/1-home-desktop-light.png" alt="default style, home page" width="400"> | <img src="themes/default/2-adr-desktop-light.png" alt="default style, ADR page" width="400"> |
| `docs` | <img src="themes/docs/1-home-desktop-light.png" alt="docs style, home page" width="400"> | <img src="themes/docs/2-adr-desktop-light.png" alt="docs style, ADR page" width="400"> |
| `timeline` | <img src="themes/timeline/1-home-desktop-light.png" alt="timeline style, home page" width="400"> | <img src="themes/timeline/2-adr-desktop-light.png" alt="timeline style, ADR page" width="400"> |
| `dashboard` | <img src="themes/dashboard/1-home-desktop-light.png" alt="dashboard style, home page" width="400"> | <img src="themes/dashboard/2-adr-desktop-light.png" alt="dashboard style, ADR page" width="400"> |
| `editorial` | <img src="themes/editorial/1-home-desktop-light.png" alt="editorial style, home page" width="400"> | <img src="themes/editorial/2-adr-desktop-light.png" alt="editorial style, ADR page" width="400"> |

See each style live on the demo site: [default](https://adrmap.github.io/adrmap/),
[docs](https://adrmap.github.io/adrmap/themes/docs/),
[timeline](https://adrmap.github.io/adrmap/themes/timeline/),
[dashboard](https://adrmap.github.io/adrmap/themes/dashboard/),
[editorial](https://adrmap.github.io/adrmap/themes/editorial/).
More screenshots (dark mode, search with filters, mobile) are in [docs/themes](themes/README.md). They
are made from the demo project in `demo/` with `python3 scripts/theme-screenshots.py`.

## Dark mode

The site follows the system's light or dark setting. The switch in the header picks **System**,
**Light** or **Dark**; the choice is saved in the browser (`localStorage`) and kept across reloads,
without a light flash on load. Code blocks, Mermaid diagrams and status badges have colours for both.

## Search

The search box on top of the timeline finds ADRs by title and full text, right in the browser:
no server is needed, so it works from `file://` and on GitHub Pages too. Press <kbd>/</kbd> to jump
to it. As you type, the timeline narrows to the matching ADRs, best match first; a match in the title
ranks above a match in the body, and the matched words of the title are highlighted. The search
forgives typos (`postgrs` finds "Use Postgres") and matches word prefixes (`postg`). <kbd>Enter</kbd>
opens the first result, <kbd>Esc</kbd> clears the search and brings the whole timeline back.

`build` writes the index to `search-index.js` (title, status, date, tags, deciders and the body as
plain text of every ADR, and the values the filters offer); `preview` regenerates it on every change. The search engine is
[MiniSearch](https://github.com/lucaong/minisearch) (MIT, see [THIRD_PARTY_LICENSES](../THIRD_PARTY_LICENSES)),
embedded in the binary like every other asset. `adrmap mcp` searches the same index the same way for
coding agents ([AI agents](ai-agents.md#search_adrs)).

## Filters

Under the search box, **Filters** opens a panel that narrows the timeline by package (in a
[monorepo](monorepo.md)), status, tags, deciders and a date range (both ends included). The values come from the ADRs, with the number of ADRs for
each. Values of one kind are alternatives (`accepted` or `proposed`), different kinds must all match
(`accepted` and tagged `db`), and the search only finds ADRs inside the filtered set. The active
filters show as chips under the panel: remove them one by one, or all at once with
**Clear filters**.

The filters live in the URL, so a filtered view can be bookmarked and shared, survives a refresh and
stays as you move between ADRs:

```text
https://example.org/adrs/?status=accepted&tag=db
https://example.org/adrs/?decider=Alice&from=2026-11-01&to=2026-11-30
https://example.org/adrs/?package=backend
```

Repeat a parameter for more values (`?tag=db&tag=infra`). On an ADR page the tags and deciders are
links to the timeline filtered by them. Without JavaScript the panel is not shown.
