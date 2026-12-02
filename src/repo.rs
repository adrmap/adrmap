//! Loading a project: the config and every ADR in its ADR directories.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use anyhow::{anyhow, Context, Result};

use crate::adr::Adr;
use crate::config::Config;
use crate::validate::{display_path, validate, Diagnostic};

/// Markdown files in an ADR directory that are not ADRs (index.md: the log4brains home page).
const IGNORED_FILES: &[&str] = &["readme.md", "template.md", "index.md"];

#[derive(Debug)]
pub struct Project {
    pub config: Config,
    /// Newest first.
    pub adrs: Vec<Adr>,
    /// The attachments (images, PDFs, ...): every file in the ADR directories and their
    /// subdirectories that is not Markdown or hidden, as (path, path relative to its ADR directory).
    pub assets: Vec<(PathBuf, PathBuf)>,
    /// The inverse of `supersedes`: ADR id → ids of the ADRs that supersede it, newest first.
    pub superseded_by: HashMap<String, Vec<String>>,
}

/// A loaded project plus every problem found in its ADRs. Invalid ADRs are left
/// out of `project.adrs`; the caller decides whether errors are fatal.
#[derive(Debug)]
pub struct LoadResult {
    pub project: Project,
    /// Errors and warnings, sorted by file; paths relative to the project root.
    pub diagnostics: Vec<Diagnostic>,
}

impl Project {
    /// Loads the config and every ADR. Only a broken config or an unreadable ADR
    /// directory is an `Err`; problems in single ADRs become diagnostics.
    pub fn load(root: &Path) -> Result<LoadResult> {
        let mut config = Config::load(root)?;
        if config.project.name.trim().is_empty() {
            config.project.name = dir_name(root);
        }

        let mut adrs: Vec<Adr> = Vec::new();
        let mut diagnostics = config.diagnostics(root);
        // From here on relative to the working directory, like the ADR paths.
        for image in [&mut config.project.logo, &mut config.project.favicon] {
            *image = image.as_ref().map(|p| root.join(p));
        }
        let mut seen: HashMap<String, PathBuf> = HashMap::new();
        // The configured template file is not an ADR, wherever it is.
        let template = config.adr.template.as_ref().map(|t| root.join(t));
        let mut assets = Vec::new();
        let out_dir = root.join(&config.build.out_dir);
        for dir in &config.adr.dirs {
            let dir = root.join(dir);
            collect_assets(&dir, Path::new(""), &out_dir, &mut assets)?;
            for path in adr_files(&dir)? {
                if template.as_deref().is_some_and(|t| same_file(t, &path)) {
                    continue;
                }
                let src = match std::fs::read_to_string(&path) {
                    Ok(src) => src,
                    Err(err) => {
                        diagnostics.push(Diagnostic::error(
                            &path,
                            None,
                            format!("cannot read: {err}"),
                        ));
                        continue;
                    }
                };
                let adr = match Adr::parse(&path, &src) {
                    Ok(adr) => adr,
                    Err(errors) => {
                        diagnostics.extend(errors);
                        continue;
                    }
                };
                if let Some(other) = seen.get(&adr.id) {
                    diagnostics.push(Diagnostic::error(
                        &path,
                        None,
                        format!(
                            "duplicate ADR id `{}`, also used by {}",
                            adr.id,
                            display_path(relative(root, other))
                        ),
                    ));
                    continue;
                }
                seen.insert(adr.id.clone(), path);
                adrs.push(adr);
            }
        }
        adrs.sort_by(|a, b| b.date.cmp(&a.date).then_with(|| b.id.cmp(&a.id)));

        assets.sort_by(|a: &(PathBuf, PathBuf), b| a.1.cmp(&b.1));

        diagnostics.extend(validate(&adrs));
        for d in &mut diagnostics {
            d.path = relative(root, &d.path).to_path_buf();
        }
        // Stable: keeps the order of the problems within one file.
        diagnostics.sort_by(|a, b| a.path.cmp(&b.path));

        let superseded_by = superseded_by(&adrs);
        Ok(LoadResult {
            project: Project {
                config,
                adrs,
                assets,
                superseded_by,
            },
            diagnostics,
        })
    }

    /// Finds an ADR by its id (`20261101-use-mysql`), its slug (`use-mysql`) or a unique part of
    /// its id (`mysql`). A path to the file (`docs/adr/20261101-use-mysql.md`) works too.
    /// Several matches on the same level are an error that lists them.
    pub fn resolve(&self, reference: &str) -> Result<&Adr> {
        let reference = reference.trim();
        let key = match reference.strip_suffix(".md") {
            Some(_) => Path::new(reference)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or(reference),
            None => reference,
        };
        let slug = |id: &str| match id.split_once('-') {
            Some((date, slug)) if date.len() == 8 && date.bytes().all(|b| b.is_ascii_digit()) => {
                slug.to_string()
            }
            _ => id.to_string(),
        };
        let levels: [&dyn Fn(&Adr) -> bool; 3] =
            [&|a| a.id == key, &|a| slug(&a.id) == key, &|a| {
                !key.is_empty() && a.id.contains(key)
            }];
        for matches in levels {
            let mut found: Vec<&Adr> = self.adrs.iter().filter(|a| matches(a)).collect();
            match found.len() {
                0 => continue,
                1 => return Ok(found[0]),
                _ => {
                    found.sort_by(|a, b| a.id.cmp(&b.id));
                    let ids: Vec<&str> = found.iter().map(|a| a.id.as_str()).collect();
                    return Err(anyhow!(
                        "ambiguous ADR reference `{reference}`, candidates: {}",
                        ids.join(", ")
                    ));
                }
            }
        }
        Err(anyhow!("ADR not found: {reference}"))
    }
}

/// ADR id → ids of the ADRs that list it in `supersedes`, in the order of `adrs`.
fn superseded_by(adrs: &[Adr]) -> HashMap<String, Vec<String>> {
    let mut map: HashMap<String, Vec<String>> = HashMap::new();
    for adr in adrs {
        for old in &adr.supersedes {
            let newer = map.entry(old.clone()).or_default();
            if !newer.contains(&adr.id) {
                newer.push(adr.id.clone());
            }
        }
    }
    map
}

/// `path` relative to the project root, for messages: `docs/adr/x.md`, not `./docs/adr/x.md`.
pub fn relative<'a>(root: &Path, path: &'a Path) -> &'a Path {
    path.strip_prefix(root).unwrap_or(path)
}

/// The `*.md` files of an ADR directory, sorted, without README.md, template.md and index.md.
fn adr_files(dir: &Path) -> Result<Vec<PathBuf>> {
    let entries = std::fs::read_dir(dir)
        .with_context(|| format!("cannot read ADR directory {}", dir.display()))?;
    let mut files = Vec::new();
    for entry in entries {
        let path = entry?.path();
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        let name = name.to_ascii_lowercase();
        if path.is_file() && name.ends_with(".md") && !IGNORED_FILES.contains(&name.as_str()) {
            files.push(path);
        }
    }
    files.sort();
    Ok(files)
}

fn same_file(a: &Path, b: &Path) -> bool {
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => a == b,
    }
}

/// Adds the attachments under `dir` (`rel` below the ADR directory) to `assets`: every file but
/// Markdown and hidden ones (`.DS_Store`, `.git/`), and nothing from the site's own output.
fn collect_assets(
    dir: &Path,
    rel: &Path,
    out_dir: &Path,
    assets: &mut Vec<(PathBuf, PathBuf)>,
) -> Result<()> {
    let entries = std::fs::read_dir(dir)
        .with_context(|| format!("cannot read ADR directory {}", dir.display()))?;
    for entry in entries {
        let entry = entry?;
        let name = entry.file_name();
        if name.to_string_lossy().starts_with('.') {
            continue;
        }
        let path = entry.path();
        let rel = rel.join(&name);
        // Symlinked directories are not followed (no cycles); symlinked files are.
        let file_type = entry.file_type()?;
        if file_type.is_dir() {
            if path != out_dir {
                collect_assets(&path, &rel, out_dir, assets)?;
            }
        } else if path.is_file()
            && !path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("md"))
        {
            assets.push((path, rel));
        }
    }
    Ok(())
}

/// The last component of `path` (resolved, so `.` works), or "adrmap".
pub fn dir_name(path: &Path) -> String {
    std::fs::canonicalize(path)
        .ok()
        .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
        .unwrap_or_else(|| "adrmap".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(path: &Path, content: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, content).unwrap();
    }

    fn adr(title: &str, date: &str) -> String {
        format!("---\ntitle: {title}\nstatus: accepted\ndate: {date}\n---\nBody\n")
    }

    #[test]
    fn loads_adrs_newest_first_and_skips_non_adrs() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        write(&root.join("adrmap.toml"), "[project]\nname = \"demo\"\n");
        let dir = root.join("docs/adr");
        write(&dir.join("20260101-old.md"), &adr("Old", "2026-01-01"));
        write(&dir.join("20261201-new.md"), &adr("New", "2026-12-01"));
        write(&dir.join("README.md"), "# ADRs\n");
        write(&dir.join("template.md"), "# Template\n");
        write(&dir.join("notes.txt"), "not markdown");
        write(&dir.join("img/arch.png"), "png");
        write(
            &dir.join("img/notes.md"),
            "# not an ADR, not an attachment\n",
        );
        write(&dir.join(".DS_Store"), "");
        write(&dir.join(".hidden/x.png"), "");

        let loaded = Project::load(root).unwrap();
        assert_eq!(loaded.diagnostics, []);
        let assets: Vec<&PathBuf> = loaded.project.assets.iter().map(|(_, rel)| rel).collect();
        assert_eq!(
            assets,
            [
                &Path::new("img").join("arch.png"),
                &PathBuf::from("notes.txt")
            ]
        );
        assert_eq!(loaded.project.assets[0].0, dir.join("img").join("arch.png"));
        let project = loaded.project;
        assert_eq!(project.config.project.name, "demo");
        let ids: Vec<_> = project.adrs.iter().map(|a| a.id.as_str()).collect();
        assert_eq!(ids, ["20261201-new", "20260101-old"]);
    }

    #[test]
    fn skips_the_configured_template_file() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        write(
            &root.join("adrmap.toml"),
            "[adr]\ntemplate = \"./docs/adr/my-template.md\"\n",
        );
        let dir = root.join("docs/adr");
        write(&dir.join("20260101-ok.md"), &adr("Ok", "2026-01-01"));
        write(&dir.join("my-template.md"), "# {{ title }}\n");

        let loaded = Project::load(root).unwrap();
        assert_eq!(loaded.diagnostics, []);
        assert_eq!(loaded.project.adrs.len(), 1);
    }

    #[test]
    fn missing_adr_dir_is_an_error() {
        let tmp = tempfile::tempdir().unwrap();
        write(&tmp.path().join("adrmap.toml"), "");
        let err = Project::load(tmp.path()).unwrap_err();
        assert!(err.to_string().contains("cannot read ADR directory"));
    }

    #[test]
    fn collects_every_problem_and_keeps_the_valid_adrs() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        write(&root.join("adrmap.toml"), "");
        let dir = root.join("docs/adr");
        write(&dir.join("20260101-ok.md"), &adr("Ok", "2026-01-01"));
        write(&dir.join("20260102-no-frontmatter.md"), "# Hi\n");
        write(
            &dir.join("20260103-bad-status.md"),
            "---\ntitle: X\nstatus: foo\ndate: 2026-01-03\nsupersedes: [20990101-nincs]\n---\n",
        );
        write(&dir.join("odd-name.md"), &adr("Odd", "2026-01-04"));

        let loaded = Project::load(root).unwrap();
        let ids: Vec<_> = loaded.project.adrs.iter().map(|a| a.id.as_str()).collect();
        assert_eq!(ids, ["odd-name", "20260101-ok"]);
        assert!(loaded.diagnostics[0].is_error());
        let lines: Vec<String> = loaded.diagnostics.iter().map(|d| d.to_string()).collect();
        assert_eq!(lines.len(), 3, "{lines:#?}");
        assert!(lines[0].starts_with("docs/adr/20260102-no-frontmatter.md: missing frontmatter"));
        assert!(lines[1].starts_with("docs/adr/20260103-bad-status.md: unknown status \"foo\""));
        assert!(lines[2].starts_with("docs/adr/odd-name.md: warning: file name"));
    }

    fn project(adrs: &[(&str, &str)]) -> Project {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        write(&root.join("adrmap.toml"), "");
        for (id, supersedes) in adrs {
            write(
                &root.join(format!("docs/adr/{id}.md")),
                &format!("---\ntitle: {id}\nstatus: accepted\ndate: 2026-01-01\nsupersedes: [{supersedes}]\n---\n"),
            );
        }
        Project::load(root).unwrap().project
    }

    #[test]
    fn resolve_by_id_slug_and_unique_part() {
        let p = project(&[
            ("20261101-use-mysql", ""),
            ("20261201-use-postgres", ""),
            ("20261202-dont-use-mysql", ""),
        ]);
        let id = |r: &str| p.resolve(r).unwrap().id.clone();
        assert_eq!(id("20261101-use-mysql"), "20261101-use-mysql");
        // The slug wins over `dont-use-mysql`, which also contains it.
        assert_eq!(id("use-mysql"), "20261101-use-mysql");
        assert_eq!(id("postgres"), "20261201-use-postgres");
        assert_eq!(
            id("docs/adr/20261201-use-postgres.md"),
            "20261201-use-postgres"
        );
    }

    #[test]
    fn resolve_errors() {
        let p = project(&[("20261101-use-mysql", ""), ("20261202-dont-use-mysql", "")]);
        assert_eq!(
            p.resolve("mysql").unwrap_err().to_string(),
            "ambiguous ADR reference `mysql`, candidates: 20261101-use-mysql, 20261202-dont-use-mysql"
        );
        assert_eq!(
            p.resolve("oracle").unwrap_err().to_string(),
            "ADR not found: oracle"
        );
        assert!(p.resolve("").is_err());
    }

    #[test]
    fn computes_superseded_by() {
        let p = project(&[
            ("20260101-a", ""),
            ("20260102-b", "20260101-a"),
            ("20260103-c", "20260101-a, 20260101-a"),
        ]);
        assert_eq!(p.superseded_by["20260101-a"], ["20260103-c", "20260102-b"]);
        assert!(!p.superseded_by.contains_key("20260102-b"));
    }

    #[test]
    fn duplicate_ids_across_dirs_are_an_error() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        write(&root.join("adrmap.toml"), "[adr]\ndirs = [\"a\", \"b\"]\n");
        write(&root.join("a/20260101-x.md"), &adr("A", "2026-01-01"));
        write(&root.join("b/20260101-x.md"), &adr("B", "2026-01-01"));

        let loaded = Project::load(root).unwrap();
        assert_eq!(loaded.project.adrs.len(), 1);
        assert_eq!(
            loaded.diagnostics[0].to_string(),
            "b/20260101-x.md: duplicate ADR id `20260101-x`, also used by a/20260101-x.md"
        );
    }
}
