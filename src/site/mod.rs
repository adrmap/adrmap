//! Renders a [`Project`] into a static website.
//!
//! Layout of the output directory:
//!
//! ```text
//! index.html               list of ADRs, newest first
//! adr/<id>/index.html      one page per ADR
//! assets/style.css
//! ```
//!
//! Every link is relative, so the site works from `file://` and from any sub-path.

use std::path::Path;

use anyhow::{Context, Result};
use minijinja::value::{Serde, Value};
use minijinja::{context, Environment};
use pulldown_cmark::{html, Options, Parser};

use crate::repo::Project;

const LAYOUT: &str = include_str!("../../templates/layout.html");
const INDEX: &str = include_str!("../../templates/index.html");
const ADR: &str = include_str!("../../templates/adr.html");
const STYLE: &str = include_str!("../../assets/style.css");

/// Writes the site into `out_dir` and returns the number of rendered ADRs.
pub fn render_site(project: &Project, out_dir: &Path) -> Result<usize> {
    let env = environment()?;
    let ids: Vec<&str> = project.adrs.iter().map(|a| a.id.as_str()).collect();
    let name = &project.config.project.name;

    write(&out_dir.join("assets/style.css"), STYLE)?;

    let index = env.get_template("index.html")?.render(context! {
        project_name => name,
        root => Value::from_safe_string(String::new()),
        adrs => Serde(&project.adrs),
    })?;
    write(&out_dir.join("index.html"), &index)?;

    let template = env.get_template("adr.html")?;
    for adr in &project.adrs {
        let page = template
            .render(context! {
                project_name => name,
                root => Value::from_safe_string("../../".to_string()),
                adr => Serde(adr),
                body_html => markdown_to_html(&adr.body),
                ids => Serde(&ids),
            })
            .with_context(|| format!("cannot render ADR {}", adr.id))?;
        write(&out_dir.join("adr").join(&adr.id).join("index.html"), &page)?;
    }
    Ok(project.adrs.len())
}

fn environment() -> Result<Environment<'static>> {
    let mut env = Environment::new();
    env.add_template("layout.html", LAYOUT)?;
    env.add_template("index.html", INDEX)?;
    env.add_template("adr.html", ADR)?;
    Ok(env)
}

fn markdown_to_html(markdown: &str) -> String {
    let options = Options::ENABLE_TABLES
        | Options::ENABLE_FOOTNOTES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_TASKLISTS;
    let mut out = String::new();
    html::push_html(&mut out, Parser::new_ext(markdown, options));
    out
}

fn write(path: &Path, content: &str) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("cannot create {}", parent.display()))?;
    }
    std::fs::write(path, content).with_context(|| format!("cannot write {}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_markdown_with_tables() {
        let html = markdown_to_html("## Context\n\n| a | b |\n|---|---|\n| 1 | 2 |\n");
        assert!(html.contains("<h2>Context</h2>"), "{html}");
        assert!(html.contains("<table>"), "{html}");
    }
}
