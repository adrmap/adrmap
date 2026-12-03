//! ADR body templates: the built-in ones and a project's own template file.
//!
//! A template is only the Markdown body; the frontmatter is always generated
//! from the ADR's fields. The body is rendered with minijinja, so it can use
//! `{{ title }}`, `{{ date }}`, `{{ status }}`, `{{ tags }}` and `{{ deciders }}`.

use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use minijinja::{context, Environment};

use crate::adr::{split_frontmatter, Adr};
use crate::config::Config;

/// The name of the template used when neither `--template` nor `adr.template` is set.
pub const DEFAULT: &str = "madr";

/// The built-in templates: name and body.
pub const BUILTIN: &[(&str, &str)] = &[
    ("madr", include_str!("../templates/adr/madr.md")),
    ("nygard", include_str!("../templates/adr/nygard.md")),
];

#[derive(Debug, Clone, PartialEq)]
pub enum TemplateSource {
    /// The name of a built-in template.
    Builtin(&'static str),
    /// A template file, relative to the project root (or absolute).
    File(PathBuf),
}

/// The template name or path to use: `--template`, else `adr.template`, else MADR.
pub fn chosen<'a>(flag: Option<&'a str>, config: &'a Config) -> &'a str {
    flag.or(config.adr.template.as_deref()).unwrap_or(DEFAULT)
}

/// Turns a built-in template name or a file path (relative to `root`) into a source.
pub fn resolve(root: &Path, name_or_path: &str) -> Result<TemplateSource> {
    let name = name_or_path.trim();
    if let Some((builtin, _)) = BUILTIN.iter().find(|(n, _)| *n == name) {
        return Ok(TemplateSource::Builtin(builtin));
    }
    if !name.is_empty() && root.join(name).is_file() {
        return Ok(TemplateSource::File(PathBuf::from(name)));
    }
    let names: Vec<&str> = BUILTIN.iter().map(|(n, _)| *n).collect();
    bail!(
        "unknown template `{name}`: not a built-in template and no such file \
         (built-in templates: {}; or give the path of a Markdown file)",
        names.join(", ")
    )
}

/// The body of a new ADR: the template rendered with the ADR's fields.
pub fn render_body(root: &Path, source: &TemplateSource, adr: &Adr) -> Result<String> {
    let (name, src) = match source {
        TemplateSource::Builtin(name) => {
            let body = BUILTIN.iter().find(|(n, _)| n == name).map(|(_, b)| *b);
            (name.to_string(), body.unwrap_or_default().to_string())
        }
        TemplateSource::File(path) => {
            let abs = root.join(path);
            let src = std::fs::read_to_string(&abs)
                .with_context(|| format!("cannot read template {}", abs.display()))?;
            (path.display().to_string(), src)
        }
    };
    // A frontmatter in the template file is dropped: the code writes its own.
    let src = match split_frontmatter(&src) {
        Some((_, body)) => body.trim_start_matches(['\r', '\n']),
        None => src.strip_prefix('\u{feff}').unwrap_or(&src),
    };
    let env = Environment::new();
    let mut body = env
        .render_str(
            src,
            context! {
                title => &adr.title,
                date => adr.date.format("%Y-%m-%d").to_string(),
                status => adr.status.as_str(),
                tags => &adr.tags,
                deciders => &adr.deciders,
            },
        )
        .with_context(|| format!("cannot render template {name}"))?;
    // minijinja drops the last newline of the template; keep it.
    if src.ends_with('\n') && !body.ends_with('\n') {
        body.push('\n');
    }
    Ok(body)
}

/// The project's own template files: `adr.template` if it is a file, and every
/// `template.md` in the ADR directories. Paths relative to `root`, `/`-separated.
pub fn project_templates(root: &Path, config: &Config) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    let mut add = |path: String| {
        let path = path.replace('\\', "/");
        let key = std::fs::canonicalize(root.join(&path)).ok();
        let dup = found
            .iter()
            .any(|p| std::fs::canonicalize(root.join(p)).ok() == key);
        if !dup {
            found.push(path);
        }
    };
    if let Some(t) = &config.adr.template {
        if !BUILTIN.iter().any(|(n, _)| n == t) && root.join(t).is_file() {
            add(t.clone());
        }
    }
    for dir in crate::repo::adr_dirs(root, config).unwrap_or_default() {
        let dir = crate::validate::display_path(&dir.path);
        let path = format!("{}/template.md", dir.trim_end_matches(['/', '\\']));
        if root.join(&path).is_file() {
            add(path);
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adr::Status;

    fn adr(title: &str) -> Adr {
        Adr {
            id: "20261201-x".into(),
            package: None,
            path: PathBuf::from("docs/adr/20261201-x.md"),
            title: title.into(),
            status: Status::Draft,
            date: chrono::NaiveDate::from_ymd_opt(2026, 12, 1).unwrap(),
            tags: vec!["db".into()],
            deciders: Vec::new(),
            supersedes: Vec::new(),
            body: String::new(),
        }
    }

    #[test]
    fn resolves_builtins() {
        let root = Path::new(".");
        assert_eq!(
            resolve(root, "madr").unwrap(),
            TemplateSource::Builtin("madr")
        );
        assert_eq!(
            resolve(root, "nygard").unwrap(),
            TemplateSource::Builtin("nygard")
        );
    }

    #[test]
    fn resolves_a_file_relative_to_the_root() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(tmp.path().join("docs/adr")).unwrap();
        std::fs::write(tmp.path().join("docs/adr/template.md"), "# x\n").unwrap();
        assert_eq!(
            resolve(tmp.path(), "docs/adr/template.md").unwrap(),
            TemplateSource::File(PathBuf::from("docs/adr/template.md"))
        );
    }

    #[test]
    fn unknown_template_lists_the_builtins() {
        let tmp = tempfile::tempdir().unwrap();
        for name in ["foo", "docs/adr/nope.md", ""] {
            let err = resolve(tmp.path(), name).unwrap_err().to_string();
            assert!(err.contains("built-in templates: madr, nygard"), "{err}");
        }
    }

    #[test]
    fn chosen_prefers_the_flag_then_the_config() {
        let mut config = Config::default();
        assert_eq!(chosen(None, &config), "madr");
        config.adr.template = Some("nygard".into());
        assert_eq!(chosen(None, &config), "nygard");
        assert_eq!(chosen(Some("madr"), &config), "madr");
    }

    #[test]
    fn renders_variables_and_drops_a_frontmatter() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(
            tmp.path().join("t.md"),
            "---\ntitle: ignored\n---\n\n# {{ title }}\n\nOn {{ date }}, {{ status }}, {{ tags | join(\", \") }}\n",
        )
        .unwrap();
        let source = TemplateSource::File(PathBuf::from("t.md"));
        let body = render_body(tmp.path(), &source, &adr("Use Kafka")).unwrap();
        assert_eq!(body, "# Use Kafka\n\nOn 2026-12-01, draft, db\n");
    }

    #[test]
    fn renders_the_builtins() {
        let root = Path::new(".");
        let madr = render_body(root, &TemplateSource::Builtin("madr"), &adr("X")).unwrap();
        assert!(
            madr.starts_with("## Context and Problem Statement\n"),
            "{madr}"
        );
        let nygard = render_body(root, &TemplateSource::Builtin("nygard"), &adr("X")).unwrap();
        for section in ["## Context", "## Decision", "## Consequences"] {
            assert!(nygard.contains(section), "{nygard}");
        }
    }
}
