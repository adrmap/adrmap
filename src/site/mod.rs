//! Renders a [`Project`] into a static website, held in memory as a [`Site`].
//!
//! `build` writes the [`Site`] to disk, `preview` serves it over HTTP, so both
//! show exactly the same pages. Layout:
//!
//! ```text
//! index.html               overview: ADR count by status, latest decision
//! adr/<id>/index.html      one page per ADR; adr/<package>/<id>/index.html in a package (see [`adr_url`])
//! assets/style.css
//! assets/filter.js         the metadata filters (pure functions, used by app.js)
//! assets/app.js            client-side navigation, the mobile menu, the search and Mermaid rendering
//! assets/vendor/minisearch.js   the search engine (MIT, see THIRD_PARTY_LICENSES)
//! search-index.js          the search index, see [`search`]
//! assets/logo.<ext>       the `project.logo` of adrmap.toml, when set
//! assets/favicon.<ext>    the `project.favicon`; without one the logo, else the built-in icon
//! assets/mermaid.min.js    only when an ADR has a Mermaid diagram; only those pages load it
//! adr/<rel>                the attachments of the ADR directories (images, PDFs, ...);
//!                          adr/<package>/<rel> for those of a package
//! ```
//!
//! An attachment `docs/adr/img/arch.png` lands at `adr/img/arch.png`, so `./img/arch.png` in an
//! ADR works as `../img/arch.png` from `adr/<id>/index.html` (see [`crate::markdown`]); the same
//! holds one level deeper for a package, `adr/<package>/img/…` and `adr/<package>/<id>/`.
//!
//! Every page carries the sidebar timeline (ADRs by month, newest first), rendered at build time,
//! so the site works without JavaScript. Every link is relative, so the site works from `file://`
//! and from any sub-path.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use minijinja::value::{Serde, Value};
use minijinja::{context, Environment};
use serde::Serialize;

use crate::adr::{Adr, AdrKey, Status};
use crate::config::is_hex_color;
use crate::markdown::{self, RenderCtx};
use crate::repo::Project;
use crate::validate::Diagnostic;

pub mod search;

const LAYOUT: &str = include_str!("../../templates/layout.html");
const INDEX: &str = include_str!("../../templates/index.html");
const ADR: &str = include_str!("../../templates/adr.html");
const STYLE: &str = include_str!("../../assets/style.css");
const FILTER_JS: &str = include_str!("../../assets/filter.js");
const APP_JS: &str = include_str!("../../assets/app.js");
const MINISEARCH_JS: &str = include_str!("../../assets/vendor/minisearch.js");
const MERMAID_JS: &str = include_str!("../../assets/vendor/mermaid.min.js");
const FAVICON_SVG: &str = include_str!("../../assets/favicon.svg");

/// The stylesheets of the `[theme] style`s, by name; loaded after style.css. `default` has none.
const THEME_CSS: [(&str, &str); 4] = [
    ("docs", include_str!("../../assets/themes/docs.css")),
    ("timeline", include_str!("../../assets/themes/timeline.css")),
    (
        "dashboard",
        include_str!("../../assets/themes/dashboard.css"),
    ),
    (
        "editorial",
        include_str!("../../assets/themes/editorial.css"),
    ),
];

/// The longest excerpt on the home page, in characters.
const EXCERPT_LEN: usize = 170;

/// The first paragraph of an ADR body as plain text, for the home page: headings, lists, tables,
/// code, quotes and HTML are skipped; emphasis and link markup is removed; cut at [`EXCERPT_LEN`].
fn excerpt(body: &str) -> String {
    let mut text = String::new();
    let mut in_fence = false;
    for line in body.lines() {
        let line = line.trim();
        if line.starts_with("```") || line.starts_with("~~~") {
            in_fence = !in_fence;
            continue;
        }
        let skipped = line.is_empty() || line.starts_with(['#', '|', '!', '-', '*', '+', '>', '<']);
        if in_fence || skipped {
            if !text.is_empty() && !in_fence {
                break;
            }
            continue;
        }
        if !text.is_empty() {
            text.push(' ');
        }
        text.push_str(line);
    }
    // `[text](url)` becomes `text`; `*`, `_` and backticks go.
    let mut plain = String::new();
    let mut in_url = false;
    let mut prev = ' ';
    for c in text.chars() {
        match c {
            '(' if prev == ']' => in_url = true,
            ')' if in_url => in_url = false,
            _ if in_url => {}
            '*' | '`' | '_' | '[' | ']' => {}
            c => plain.push(c),
        }
        prev = c;
    }
    if plain.chars().count() > EXCERPT_LEN {
        let cut: String = plain.chars().take(EXCERPT_LEN - 1).collect();
        format!("{}…", cut.trim_end())
    } else {
        plain
    }
}

/// An ADR on the home page: the ADR with its excerpt.
#[derive(Debug, Serialize)]
struct Card<'a> {
    adr: &'a Adr,
    excerpt: String,
}

/// The cards of one month, newest first, like [`MonthGroup`].
#[derive(Debug, Serialize)]
struct CardGroup<'a> {
    label: String,
    cards: Vec<Card<'a>>,
}

/// A tag or a decider and the number of ADRs that have it.
#[derive(Debug, Serialize)]
struct NameCount {
    name: String,
    count: usize,
}

/// How often each value occurs, most frequent first (ties alphabetically).
fn counts<'a>(values: impl Iterator<Item = &'a String>) -> Vec<NameCount> {
    let mut map: BTreeMap<&String, usize> = BTreeMap::new();
    for v in values {
        *map.entry(v).or_default() += 1;
    }
    let mut out: Vec<NameCount> = map
        .into_iter()
        .map(|(name, count)| NameCount {
            name: name.clone(),
            count,
        })
        .collect();
    out.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.name.cmp(&b.name)));
    out
}

/// Where an ADR page is (`adr/<id>/index.html`) relative to the copy of its ADR directory (`adr/`).
const ADR_PAGE: RenderCtx = RenderCtx { link_prefix: "../" };

/// Every status, in lifecycle order (the order of the overview on the home page).
const STATUSES: [Status; 6] = [
    Status::Draft,
    Status::Proposed,
    Status::Accepted,
    Status::Rejected,
    Status::Deprecated,
    Status::Superseded,
];

/// The ADRs of one month in the sidebar timeline.
#[derive(Debug, Serialize)]
pub struct MonthGroup<'a> {
    /// E.g. `2026 December`.
    pub label: String,
    /// Newest first.
    pub adrs: Vec<&'a Adr>,
}

/// Groups ADRs by month, newest month first; inside a month newest first (ties by id, descending,
/// like [`Project::load`]).
pub fn group_by_month(adrs: &[Adr]) -> Vec<MonthGroup<'_>> {
    let mut sorted: Vec<&Adr> = adrs.iter().collect();
    sorted.sort_by(|a, b| b.date.cmp(&a.date).then_with(|| b.id.cmp(&a.id)));
    let mut groups: Vec<MonthGroup> = Vec::new();
    for adr in sorted {
        let label = adr.date.format("%Y %B").to_string();
        match groups.last_mut() {
            Some(group) if group.label == label => group.adrs.push(adr),
            _ => groups.push(MonthGroup {
                label,
                adrs: vec![adr],
            }),
        }
    }
    groups
}

/// The page of an ADR, relative to the site root: `adr/<id>/index.html` for a global ADR,
/// `adr/<package>/<id>/index.html` for one of a package. Every link to an ADR page is made here.
pub fn adr_url(key: &AdrKey) -> String {
    format!("adr/{key}/index.html")
}

/// The link from the page of ADR `from` to the page of `to`: `../<id>/index.html` within a
/// package (or among global ADRs), through the site root otherwise.
fn adr_link(from: &AdrKey, to: &AdrKey) -> String {
    if from.package == to.package {
        format!("../{}/index.html", to.stem)
    } else {
        format!("{}{}", page_root(from), adr_url(to))
    }
}

/// The way from an ADR page back to the site root: `../../` or, in a package, `../../../`.
fn page_root(key: &AdrKey) -> String {
    "../".repeat(adr_url(key).matches('/').count())
}

/// The key of an ADR as the templates see it (`package`, `id`), for the `adr_url` and `adr_key`
/// filters.
fn template_key(adr: &Value) -> Result<AdrKey, minijinja::Error> {
    let field = |name: &str| -> Result<Option<String>, minijinja::Error> {
        let value = adr.get_attr(name)?;
        Ok(value.as_str().map(str::to_string))
    };
    let stem = field("id")?.ok_or_else(|| {
        minijinja::Error::new(minijinja::ErrorKind::InvalidOperation, "not an ADR")
    })?;
    Ok(AdrKey {
        package: field("package")?,
        stem,
    })
}

/// `&`, `<`, `>`, `"` and `'` as HTML entities.
fn escape_html(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#x27;"),
            c => out.push(c),
        }
    }
    out
}

/// A link to another ADR, by title.
/// Its `id` and `package` make the target's URL with the `adr_url` filter.
#[derive(Debug, Serialize)]
struct AdrLink<'a> {
    id: String,
    package: Option<String>,
    /// As written in `supersedes` when there is no such ADR.
    title: &'a str,
    exists: bool,
}

#[derive(Debug, Serialize)]
struct StatusCount {
    status: Status,
    count: usize,
}

/// The rendered website: file contents by path relative to the site root.
#[derive(Debug, Default)]
pub struct Site {
    pub files: BTreeMap<PathBuf, Vec<u8>>,
}

impl Site {
    fn add(&mut self, path: impl Into<PathBuf>, content: impl Into<Vec<u8>>) {
        self.files.insert(path.into(), content.into());
    }

    /// Copies the image at `path` to `assets/<name>.<ext>` and returns that
    /// path; `None` when there is no such file.
    fn add_image(&mut self, path: Option<&Path>, name: &str) -> Result<Option<String>> {
        let Some(path) = path.filter(|p| p.is_file()) else {
            return Ok(None);
        };
        let content =
            std::fs::read(path).with_context(|| format!("cannot read {}", path.display()))?;
        // Only a plain extension: the path goes into the HTML unescaped.
        let ext = path.extension().and_then(|e| e.to_str());
        let rel = match ext.filter(|e| e.bytes().all(|b| b.is_ascii_alphanumeric())) {
            Some(ext) => format!("assets/{name}.{}", ext.to_ascii_lowercase()),
            None => format!("assets/{name}"),
        };
        self.add(rel.as_str(), content);
        Ok(Some(rel))
    }

    /// Writes every file into `out_dir`.
    pub fn write_to(&self, out_dir: &Path) -> Result<()> {
        for (rel, content) in &self.files {
            let path = out_dir.join(rel);
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent)
                    .with_context(|| format!("cannot create {}", parent.display()))?;
            }
            std::fs::write(&path, content)
                .with_context(|| format!("cannot write {}", path.display()))?;
        }
        Ok(())
    }
}

/// Renders the whole site into memory. `diagnostics` are shown in a warning
/// banner on top of every page: `preview` passes them, `build` passes none.
pub fn render<'a>(project: &'a Project, diagnostics: &[Diagnostic]) -> Result<Site> {
    let mut env = environment()?;
    let problems: Vec<String> = diagnostics.iter().map(|d| d.to_string()).collect();
    let errors = diagnostics.iter().filter(|d| d.is_adr_error()).count();
    env.add_global("problems", Value::from(problems));
    env.add_global("problem_errors", errors);
    let config = &project.config;
    let name = &config.project.name;
    // Serialized once: every page shares the same sidebar data.
    let groups = Value::from(Serde(group_by_month(&project.adrs)));
    let mut site = Site::default();

    site.add("assets/style.css", STYLE);
    // An unknown style is a diagnostic: the default look here.
    let theme = config.theme.style.as_deref();
    let theme = THEME_CSS.iter().find(|(name, _)| Some(*name) == theme);
    if let Some((name, css)) = theme {
        site.add(format!("assets/themes/{name}.css"), *css);
    }
    env.add_global("style", theme.map(|(name, _)| *name));
    site.add("assets/filter.js", FILTER_JS);
    site.add("assets/app.js", APP_JS);
    site.add("assets/vendor/minisearch.js", MINISEARCH_JS);
    site.add("search-index.js", search::index_script(&project.adrs));
    // Theming. A missing file or a bad colour is a diagnostic: left out here, so preview still works.
    let logo = site.add_image(config.project.logo.as_deref(), "logo")?;
    let favicon = site.add_image(config.project.favicon.as_deref(), "favicon")?;
    let favicon = favicon.or_else(|| logo.clone()).unwrap_or_else(|| {
        site.add("assets/favicon.svg", FAVICON_SVG);
        "assets/favicon.svg".to_string()
    });
    env.add_global("logo", logo.map(Value::from_safe_string));
    env.add_global("favicon", Value::from_safe_string(favicon));
    let primary_color = config.theme.primary_color.as_deref();
    env.add_global("primary_color", primary_color.filter(|c| is_hex_color(c)));
    // Before the pages: an attachment never replaces a page.
    for (src, rel) in &project.assets {
        let content =
            std::fs::read(src).with_context(|| format!("cannot read {}", src.display()))?;
        site.add(Path::new("adr").join(rel), content);
    }

    let status_counts: Vec<StatusCount> = STATUSES
        .iter()
        .map(|&status| StatusCount {
            status,
            count: project.adrs.iter().filter(|a| a.status == status).count(),
        })
        .collect();
    let card_groups: Vec<CardGroup> = group_by_month(&project.adrs)
        .into_iter()
        .map(|group| CardGroup {
            label: group.label,
            cards: group
                .adrs
                .into_iter()
                .map(|adr| Card {
                    adr,
                    excerpt: excerpt(&adr.body),
                })
                .collect(),
        })
        .collect();
    let cards: Vec<&Card> = card_groups.iter().flat_map(|g| &g.cards).collect();
    let index = env.get_template("index.html")?.render(context! {
        project_name => name,
        root => Value::from_safe_string("./".to_string()),
        groups => groups.clone(),
        adr_count => project.adrs.len(),
        status_counts => Serde(&status_counts),
        latest => project.adrs.first().map(Serde),
        cards => Serde(&cards),
        card_groups => Serde(&card_groups),
        tag_counts => Serde(counts(project.adrs.iter().flat_map(|a| a.tags.iter()))),
        decider_counts => Serde(counts(project.adrs.iter().flat_map(|a| a.deciders.iter()))),
    })?;
    site.add("index.html", index);

    let by_key: BTreeMap<AdrKey, &Adr> = project.adrs.iter().map(|a| (a.key(), a)).collect();
    let link = |key: AdrKey, written: &'a str| {
        let adr = by_key.get(&key);
        AdrLink {
            title: adr.map_or(written, |a| a.title.as_str()),
            exists: adr.is_some(),
            id: key.stem,
            package: key.package,
        }
    };
    let template = env.get_template("adr.html")?;
    let mut any_mermaid = false;
    for adr in &project.adrs {
        let body = markdown::render(&adr.body, &ADR_PAGE);
        any_mermaid |= body.has_mermaid;
        let key = adr.key();
        let targets = adr.supersedes_keys(|k| by_key.contains_key(k));
        let supersedes: Vec<AdrLink> = targets
            .into_iter()
            .zip(&adr.supersedes)
            .map(|(target, written)| link(target, written))
            .collect();
        let superseded_by: Vec<AdrLink> = project
            .superseded_by
            .get(&key)
            .into_iter()
            .flatten()
            .map(|newer| link(newer.clone(), ""))
            .collect();
        let page = template
            .render(context! {
                project_name => name,
                root => Value::from_safe_string(page_root(&key)),
                adr => Serde(adr),
                body_html => body.html,
                has_mermaid => body.has_mermaid,
                supersedes => Serde(&supersedes),
                superseded_by => Serde(&superseded_by),
                groups => groups.clone(),
                active => key.to_string(),
            })
            .with_context(|| format!("cannot render ADR {key}"))?;
        site.add(adr_url(&key), page);
    }
    if any_mermaid {
        site.add("assets/mermaid.min.js", MERMAID_JS);
    }
    Ok(site)
}

fn environment() -> Result<Environment<'static>> {
    let mut env = Environment::new();
    env.add_template("layout.html", LAYOUT)?;
    env.add_template("index.html", INDEX)?;
    env.add_template("adr.html", ADR)?;
    // Escaped by hand: the auto-escaping would also turn the `/` into `&#x2f;`.
    env.add_filter("adr_url", |adr: Value| {
        template_key(&adr).map(|k| Value::from_safe_string(escape_html(&adr_url(&k))))
    });
    env.add_filter("adr_link", |to: Value, from: Value| {
        let (to, from) = (template_key(&to)?, template_key(&from)?);
        Ok::<_, minijinja::Error>(Value::from_safe_string(escape_html(&adr_link(&from, &to))))
    });
    env.add_filter("adr_key", |adr: Value| {
        template_key(&adr).map(|k| Value::from_safe_string(escape_html(&k.to_string())))
    });
    Ok(env)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn adr(id: &str, date: &str) -> Adr {
        let src = format!("---\ntitle: {id}\nstatus: accepted\ndate: {date}\n---\n");
        Adr::parse(Path::new(&format!("docs/adr/{id}.md")), &src).unwrap()
    }

    #[test]
    fn groups_by_month_newest_first() {
        let adrs = [
            adr("a", "2026-11-10"),
            adr("b", "2026-12-01"),
            adr("c", "2025-12-31"),
            adr("d", "2026-11-25"),
            adr("e", "2026-12-01"),
        ];
        let groups = group_by_month(&adrs);
        let shape: Vec<(&str, Vec<&str>)> = groups
            .iter()
            .map(|g| {
                let ids = g.adrs.iter().map(|a| a.id.as_str()).collect();
                (g.label.as_str(), ids)
            })
            .collect();
        assert_eq!(
            shape,
            [
                ("2026 December", vec!["e", "b"]),
                ("2026 November", vec!["d", "a"]),
                ("2025 December", vec!["c"]),
            ]
        );
    }

    #[test]
    fn adr_urls_and_page_roots() {
        let global = AdrKey::parse("20261201-use-postgres");
        let package = AdrKey::parse("backend/20261201-use-postgres");
        assert_eq!(adr_url(&global), "adr/20261201-use-postgres/index.html");
        assert_eq!(
            adr_url(&package),
            "adr/backend/20261201-use-postgres/index.html"
        );
        assert_eq!(page_root(&global), "../../");
        assert_eq!(page_root(&package), "../../../");
        let other = AdrKey::parse("frontend/20261202-x");
        assert_eq!(
            adr_link(&package, &other),
            "../../../adr/frontend/20261202-x/index.html"
        );
        assert_eq!(
            adr_link(&other, &global),
            "../../../adr/20261201-use-postgres/index.html"
        );
        assert_eq!(
            adr_link(&global, &package),
            "../../adr/backend/20261201-use-postgres/index.html"
        );
        assert_eq!(adr_link(&global, &AdrKey::parse("y")), "../y/index.html");
    }

    #[test]
    fn excerpt_is_the_first_paragraph_as_plain_text() {
        let body = "## Context\n\nWe use **[Kafka](https://kafka.apache.org)** for `events`,\nsince 2026.\n\nMore text.\n";
        assert_eq!(excerpt(body), "We use Kafka for events, since 2026.");
        let skips =
            "# T\n\n- a list\n\n| a | b |\n\n```rust\nlet x = 1;\n\nlet y = 2;\n```\n\nThe text.\n";
        assert_eq!(excerpt(skips), "The text.");
        assert_eq!(excerpt("## Only a heading\n"), "");
        let long = excerpt(&"word ".repeat(100));
        assert!(long.chars().count() <= EXCERPT_LEN, "{long}");
        assert!(long.ends_with('…'), "{long}");
    }

    #[test]
    fn counts_most_frequent_first() {
        let values: Vec<String> = ["b", "a", "c", "a", "b", "a"].map(String::from).into();
        let shape: Vec<(String, usize)> = counts(values.iter())
            .into_iter()
            .map(|c| (c.name, c.count))
            .collect();
        assert_eq!(shape, [("a".into(), 3), ("b".into(), 2), ("c".into(), 1)]);
    }

    #[test]
    fn groups_nothing_into_no_groups() {
        assert!(group_by_month(&[]).is_empty());
    }
}
