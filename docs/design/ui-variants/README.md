# UI variants (design exploration, not for merge)

Four visual directions for the generated site, plus the current look for comparison.
Every variant keeps the same features (timeline sidebar, client-side navigation, search,
filters, dark mode, theming, highlighting, Mermaid, supersede banners).

| Folder | Direction |
|---|---|
| `current/` | Today's site |
| `a-docs/` | A — Docs: documentation-site look, top bar with search |
| `b-timeline/` | B — Timeline: status-coloured timeline, metadata card |
| `c-dashboard/` | C — Dashboard: overview home page, compact dark sidebar |
| `d-editorial/` | D — Editorial: serif typography, margin metadata |

Reproduce:

```sh
cargo build --release
cd demo && ADRMAP_UI_VARIANT=b ../target/release/adrmap preview   # a | b | c | d
python3 scripts/ui-variants/screenshots.py                         # needs `pip install playwright`
```
