//! Renders a [`Project`] into a static website, held in memory as a [`Site`].
//!
//! `build` writes the [`Site`] to disk, `preview` serves it over HTTP, so both
//! show exactly the same pages. Layout:
//!
//! ```text
//! index.html               overview: ADR count by status, latest decision
//! adr/<id>/index.html      one page per ADR
//! assets/style.css
//! assets/filter.js         the metadata filters (pure functions, used by app.js)
//! assets/app.js            client-side navigation, the mobile menu, the search and Mermaid rendering
//! assets/vendor/minisearch.js   the search engine (MIT, see THIRD_PARTY_LICENSES)
//! search-index.js          the search index, see [`search`]
//! assets/logo.<ext>       the `project.logo` of adrmap.toml, when set
//! assets/favicon.<ext>    the `project.favicon`; without one the logo, else the built-in icon
//! assets/mermaid.min.js    only when an ADR has a Mermaid diagram; only those pages load it
//! adr/<rel>                the attachments of the ADR directories (images, PDFs, ...)
//! ```
//!
//! An attachment `docs/adr/img/arch.png` lands at `adr/img/arch.png`, so `./img/arch.png` in an
//! ADR works as `../img/arch.png` from `adr/<id>/index.html` (see [`crate::markdown`]).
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

use crate::adr::{Adr, Status};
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

/// A link to another ADR, by title.
#[derive(Debug, Serialize)]
struct AdrLink<'a> {
    id: &'a str,
    /// The id when there is no such ADR.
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
    let index = env.get_template("index.html")?.render(context! {
        project_name => name,
        root => Value::from_safe_string("./".to_string()),
        groups => groups.clone(),
        adr_count => project.adrs.len(),
        status_counts => Serde(&status_counts),
        latest => project.adrs.first().map(Serde),
    })?;
    site.add("index.html", index);

    let by_id: BTreeMap<&str, &Adr> = project.adrs.iter().map(|a| (a.id.as_str(), a)).collect();
    let link = |id: &'a str| match by_id.get(id) {
        Some(adr) => AdrLink {
            id,
            title: &adr.title,
            exists: true,
        },
        None => AdrLink {
            id,
            title: id,
            exists: false,
        },
    };
    let template = env.get_template("adr.html")?;
    let mut any_mermaid = false;
    for adr in &project.adrs {
        let body = markdown::render(&adr.body, &ADR_PAGE);
        any_mermaid |= body.has_mermaid;
        let supersedes: Vec<AdrLink> = adr.supersedes.iter().map(|id| link(id)).collect();
        let superseded_by: Vec<AdrLink> = project
            .superseded_by
            .get(&adr.id)
            .into_iter()
            .flatten()
            .map(|id| link(id))
            .collect();
        let page = template
            .render(context! {
                project_name => name,
                root => Value::from_safe_string("../../".to_string()),
                adr => Serde(adr),
                body_html => body.html,
                has_mermaid => body.has_mermaid,
                supersedes => Serde(&supersedes),
                superseded_by => Serde(&superseded_by),
                groups => groups.clone(),
                active => &adr.id,
            })
            .with_context(|| format!("cannot render ADR {}", adr.id))?;
        site.add(Path::new("adr").join(&adr.id).join("index.html"), page);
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
    fn groups_nothing_into_no_groups() {
        assert!(group_by_month(&[]).is_empty());
    }
}
