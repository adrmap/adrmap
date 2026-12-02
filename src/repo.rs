//! Loading a project: the config and every ADR in its ADR directories.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};

use crate::adr::Adr;
use crate::config::Config;

/// Markdown files in an ADR directory that are not ADRs.
const IGNORED_FILES: &[&str] = &["readme.md", "template.md"];

#[derive(Debug)]
pub struct Project {
    pub config: Config,
    /// Newest first.
    pub adrs: Vec<Adr>,
}

impl Project {
    pub fn load(root: &Path) -> Result<Project> {
        let mut config = Config::load(root)?;
        if config.project.name.trim().is_empty() {
            config.project.name = dir_name(root);
        }

        let mut adrs: Vec<Adr> = Vec::new();
        let mut seen: HashMap<String, usize> = HashMap::new();
        for dir in &config.adr.dirs {
            let dir = root.join(dir);
            for path in adr_files(&dir)? {
                let src = std::fs::read_to_string(&path)
                    .with_context(|| format!("cannot read {}", path.display()))?;
                let adr = Adr::parse(&path, &src)?;
                if let Some(&other) = seen.get(&adr.id) {
                    bail!(
                        "duplicate ADR id `{}`: {} and {}",
                        adr.id,
                        adrs[other].path.display(),
                        adr.path.display()
                    );
                }
                seen.insert(adr.id.clone(), adrs.len());
                adrs.push(adr);
            }
        }
        adrs.sort_by(|a, b| b.date.cmp(&a.date).then_with(|| b.id.cmp(&a.id)));

        Ok(Project { config, adrs })
    }
}

/// The `*.md` files of an ADR directory, sorted, without README.md and template.md.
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

        let project = Project::load(root).unwrap();
        assert_eq!(project.config.project.name, "demo");
        let ids: Vec<_> = project.adrs.iter().map(|a| a.id.as_str()).collect();
        assert_eq!(ids, ["20261201-new", "20260101-old"]);
    }

    #[test]
    fn missing_adr_dir_is_an_error() {
        let tmp = tempfile::tempdir().unwrap();
        write(&tmp.path().join("adrmap.toml"), "");
        let err = Project::load(tmp.path()).unwrap_err();
        assert!(err.to_string().contains("cannot read ADR directory"));
    }
}
