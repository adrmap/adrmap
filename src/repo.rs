//! Loading a project: the config and every ADR in its ADR directories.

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};

use anyhow::{anyhow, bail, Context, Result};
use ignore::WalkBuilder;

use crate::adr::{Adr, AdrKey};
use crate::config::Config;
use crate::validate::{display_path, validate, Diagnostic};

/// Markdown files in an ADR directory that are not ADRs (index.md: the log4brains home page).
const IGNORED_FILES: &[&str] = &["readme.md", "template.md", "index.md"];

/// The pattern of discovered ADR directories: `docs/adr` anywhere in the repository.
const ADR_DIR_PATTERN: &str = "docs/adr";

/// An ADR directory and the package its ADRs belong to (`None`: global ADRs).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdrDir {
    pub package: Option<String>,
    /// Relative to the project root.
    pub path: PathBuf,
}

#[derive(Debug)]
pub struct Project {
    pub config: Config,
    /// The ADR directories, configured or discovered; global ones first.
    pub dirs: Vec<AdrDir>,
    /// Newest first.
    pub adrs: Vec<Adr>,
    /// The attachments (images, PDFs, ...): every file in the ADR directories and their
    /// subdirectories that is not Markdown or hidden, as (path, path relative to its ADR
    /// directory, below the package name for a package: `backend/img/arch.png`).
    pub assets: Vec<(PathBuf, PathBuf)>,
    /// The inverse of `supersedes`: ADR → the ADRs that supersede it, newest first.
    pub superseded_by: HashMap<AdrKey, Vec<AdrKey>>,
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
        let mut seen: HashMap<AdrKey, PathBuf> = HashMap::new();
        // The configured template file is not an ADR, wherever it is.
        let template = config.adr.template.as_ref().map(|t| root.join(t));
        let mut assets = Vec::new();
        let out_dir = root.join(&config.build.out_dir);
        let dirs = adr_dirs(root, &config)?;
        if dirs.is_empty() {
            bail!(
                "no ADR directory found: there is no {ADR_DIR_PATTERN} in {}; create one, \
                 or set adr.dirs in {}",
                root.display(),
                crate::config::CONFIG_FILE
            );
        }
        for adr_dir in &dirs {
            let dir = root.join(&adr_dir.path);
            let prefix = Path::new(adr_dir.package.as_deref().unwrap_or(""));
            collect_assets(&dir, prefix, &out_dir, &mut assets)?;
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
                let mut adr = match Adr::parse(&path, &src) {
                    Ok(adr) => adr,
                    Err(errors) => {
                        diagnostics.extend(errors);
                        continue;
                    }
                };
                adr.package = adr_dir.package.clone();
                if let Some(other) = seen.get(&adr.key()) {
                    diagnostics.push(Diagnostic::error(
                        &path,
                        None,
                        format!(
                            "duplicate ADR id `{}`, also used by {}",
                            adr.key(),
                            display_path(relative(root, other))
                        ),
                    ));
                    continue;
                }
                seen.insert(adr.key(), path);
                adrs.push(adr);
            }
        }
        adrs.sort_by(|a, b| {
            b.date
                .cmp(&a.date)
                .then_with(|| b.id.cmp(&a.id))
                .then_with(|| b.package.cmp(&a.package))
        });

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
                dirs,
                adrs,
                assets,
                superseded_by,
            },
            diagnostics,
        })
    }

    /// Finds an ADR by its id (`20261101-use-mysql`), its slug (`use-mysql`) or a unique part of
    /// its id (`mysql`); `backend/…` looks only in the package `backend`. A path to the file
    /// (`docs/adr/20261101-use-mysql.md`) works too. Several matches on the same level are an error
    /// that lists them.
    pub fn resolve(&self, reference: &str) -> Result<&Adr> {
        let reference = reference.trim();
        let (candidates, key): (Vec<&Adr>, &str) = match reference.strip_suffix(".md") {
            Some(_) => {
                let path = Path::new(reference);
                if let Some(adr) = self.adrs.iter().find(|a| same_file(&a.path, path)) {
                    return Ok(adr);
                }
                let stem = path.file_stem().and_then(|s| s.to_str());
                (self.adrs.iter().collect(), stem.unwrap_or(reference))
            }
            None => match reference.split_once('/') {
                Some((package, rest)) => {
                    let in_package: Vec<&Adr> = self
                        .adrs
                        .iter()
                        .filter(|a| a.package.as_deref() == Some(package))
                        .collect();
                    if in_package.is_empty() {
                        return Err(match self.packages().as_slice() {
                            [] => anyhow!("unknown package `{package}` in `{reference}`: this project has no packages"),
                            names => anyhow!(
                                "unknown package `{package}` in `{reference}`, packages: {}",
                                names.join(", ")
                            ),
                        });
                    }
                    (in_package, rest)
                }
                None => (self.adrs.iter().collect(), reference),
            },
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
            let mut found: Vec<&Adr> = candidates.iter().copied().filter(|a| matches(a)).collect();
            match found.len() {
                0 => continue,
                1 => return Ok(found[0]),
                _ => {
                    found.sort_by_key(|a| a.key());
                    let keys: Vec<String> = found.iter().map(|a| a.key().to_string()).collect();
                    return Err(anyhow!(
                        "ambiguous ADR reference `{reference}`, candidates: {}",
                        keys.join(", ")
                    ));
                }
            }
        }
        Err(anyhow!("ADR not found: {reference}"))
    }

    /// The package names of the project's ADR directories, sorted.
    pub fn packages(&self) -> Vec<&str> {
        package_names(&self.dirs)
    }

    /// The supersede history of `adr`: every ADR linked to it through `supersedes`, in both
    /// directions and transitively. A `supersedes` entry naming an unknown ADR is no link.
    pub fn history(&self, adr: &Adr) -> History<'_> {
        let by_key: HashMap<AdrKey, &Adr> = self.adrs.iter().map(|a| (a.key(), a)).collect();
        // The ADRs `adr` supersedes, known ones only, each once.
        let older = |adr: &Adr| {
            let mut keys = adr.supersedes_keys(|k| by_key.contains_key(k));
            keys.retain(|k| by_key.contains_key(k));
            let mut seen = HashSet::new();
            keys.retain(|k| seen.insert(k.clone()));
            keys
        };

        // Breadth-first over both directions; `seen` also stops a cycle.
        let mut seen = HashSet::from([adr.key()]);
        let mut queue = VecDeque::from([adr.key()]);
        while let Some(key) = queue.pop_front() {
            let newer = self.superseded_by.get(&key).into_iter().flatten().cloned();
            for next in older(by_key[&key]).into_iter().chain(newer) {
                if seen.insert(next.clone()) {
                    queue.push_back(next);
                }
            }
        }

        let adrs: Vec<&Adr> = self
            .adrs
            .iter()
            .rev()
            .filter(|a| seen.contains(&a.key()))
            .collect();
        let edges: Vec<(AdrKey, AdrKey)> = adrs
            .iter()
            .flat_map(|a| older(a).into_iter().map(|old| (a.key(), old)))
            .collect();
        let current = adrs
            .iter()
            .map(|a| a.key())
            .filter(|k| !edges.iter().any(|(_, old)| old == k))
            .collect();

        // Peel off the ADRs that nothing in the rest supersedes, or that supersede nothing in the
        // rest: what is left lies on a cycle.
        let mut left = seen;
        loop {
            let on_cycle: HashSet<AdrKey> = left
                .iter()
                .filter(|&k| {
                    edges
                        .iter()
                        .any(|(new, old)| old == k && left.contains(new))
                        && edges
                            .iter()
                            .any(|(new, old)| new == k && left.contains(old))
                })
                .cloned()
                .collect();
            if on_cycle.len() == left.len() {
                break;
            }
            left = on_cycle;
        }
        let cycle = adrs
            .iter()
            .map(|a| a.key())
            .filter(|k| left.contains(k))
            .collect();

        History {
            adrs,
            edges,
            current,
            cycle,
        }
    }
}

/// The supersede history of one ADR ([`Project::history`]).
#[derive(Debug)]
pub struct History<'a> {
    /// Oldest first.
    pub adrs: Vec<&'a Adr>,
    /// `(newer, older)`: `newer` supersedes `older`.
    pub edges: Vec<(AdrKey, AdrKey)>,
    /// The ADRs no other one supersedes: the decisions in force. Oldest first.
    pub current: Vec<AdrKey>,
    /// The ADRs on a supersede cycle (invalid data), oldest first; empty without one.
    pub cycle: Vec<AdrKey>,
}

/// The package names of `dirs`, sorted, each once.
pub fn package_names(dirs: &[AdrDir]) -> Vec<&str> {
    let mut names: Vec<&str> = dirs.iter().filter_map(|d| d.package.as_deref()).collect();
    names.sort();
    names.dedup();
    names
}

/// The ADR directories of a project: `adr.dirs` (global) and `adr.packages` of the config, or,
/// when neither is set, the discovered ones ([`discover_adr_dirs`]) outside the site's output.
/// A package name that is not usable in a URL or two packages with the same name are an error.
pub fn adr_dirs(root: &Path, config: &Config) -> Result<Vec<AdrDir>> {
    let dirs = if config.adr.discovers() {
        let out_dir = root.join(&config.build.out_dir);
        let mut found = discover_adr_dirs(root);
        found.retain(|d| !root.join(&d.path).starts_with(&out_dir));
        found
    } else {
        let global = config.adr.dirs.iter().flatten().map(|dir| AdrDir {
            package: None,
            path: PathBuf::from(dir),
        });
        let packages = config.adr.packages.iter().map(|p| AdrDir {
            package: Some(p.name.trim().to_string()),
            path: PathBuf::from(&p.dir),
        });
        global.chain(packages).collect()
    };
    let mut seen: HashMap<&str, &Path> = HashMap::new();
    for dir in &dirs {
        let Some(name) = dir.package.as_deref() else {
            continue;
        };
        if name.is_empty() || name.starts_with('.') || name.contains(['/', '\\', '?', '#', '%']) {
            bail!(
                "invalid package name `{name}` ({}): it must not be empty, start with `.` or \
                 contain `/`, `\\`, `?`, `#` or `%`",
                display_path(&dir.path)
            );
        }
        if let Some(other) = seen.insert(name, &dir.path) {
            bail!(
                "two ADR directories of package `{name}`: {} and {}; name the packages with \
                 [[adr.packages]] in {}",
                display_path(other),
                display_path(&dir.path),
                crate::config::CONFIG_FILE
            );
        }
    }
    Ok(dirs)
}

/// Every `docs/adr` directory below `root`, skipping what `.gitignore` ignores (also outside a
/// git repository), hidden directories (`.git/`) and directories inside an ADR directory. The
/// package is the name of the directory holding `docs/adr` (`packages/backend/docs/adr` →
/// `backend`); `root/docs/adr` has none. Global first, then by path.
pub fn discover_adr_dirs(root: &Path) -> Vec<AdrDir> {
    let base = root.to_path_buf();
    let walker = WalkBuilder::new(root)
        .hidden(true)
        .git_ignore(true)
        .git_global(false)
        .require_git(false)
        .filter_entry(move |entry| {
            let rel = entry.path().strip_prefix(&base).unwrap_or(entry.path());
            // Not inside an ADR directory: its subdirectories are attachments.
            !rel.ancestors()
                .skip(1)
                .any(|a| a.ends_with(ADR_DIR_PATTERN))
        })
        .build();
    let mut found = Vec::new();
    for entry in walker.flatten() {
        if !entry.file_type().is_some_and(|t| t.is_dir()) {
            continue;
        }
        let rel = entry.path().strip_prefix(root).unwrap_or(entry.path());
        if !rel.ends_with(ADR_DIR_PATTERN) {
            continue;
        }
        let holder = rel.parent().and_then(Path::parent).unwrap_or(Path::new(""));
        let package = holder.file_name().map(|n| n.to_string_lossy().into_owned());
        found.push(AdrDir {
            package,
            path: rel.to_path_buf(),
        });
    }
    found.sort_by(|a, b| {
        a.package
            .is_some()
            .cmp(&b.package.is_some())
            .then_with(|| a.path.cmp(&b.path))
    });
    found
}

/// ADR → the ADRs that list it in `supersedes`, in the order of `adrs`.
fn superseded_by(adrs: &[Adr]) -> HashMap<AdrKey, Vec<AdrKey>> {
    let keys: HashSet<AdrKey> = adrs.iter().map(Adr::key).collect();
    let mut map: HashMap<AdrKey, Vec<AdrKey>> = HashMap::new();
    for adr in adrs {
        for old in adr.supersedes_keys(|k| keys.contains(k)) {
            let newer = map.entry(old).or_default();
            if !newer.contains(&adr.key()) {
                newer.push(adr.key());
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

pub fn same_file(a: &Path, b: &Path) -> bool {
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
        write(
            &tmp.path().join("adrmap.toml"),
            "[adr]\ndirs = [\"docs/adr\"]\n",
        );
        let err = Project::load(tmp.path()).unwrap_err();
        assert!(err.to_string().contains("cannot read ADR directory"));
        // Discovery that finds nothing.
        write(&tmp.path().join("adrmap.toml"), "");
        let err = Project::load(tmp.path()).unwrap_err();
        assert!(
            err.to_string().starts_with("no ADR directory found"),
            "{err}"
        );
    }

    fn dirs_of(found: &[AdrDir]) -> Vec<(Option<&str>, String)> {
        found
            .iter()
            .map(|d| (d.package.as_deref(), display_path(&d.path)))
            .collect()
    }

    #[test]
    fn discovers_docs_adr_dirs_and_respects_gitignore() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        write(&root.join(".gitignore"), "node_modules\n/build/\n");
        for dir in [
            "docs/adr",
            "packages/backend/docs/adr",
            "packages/frontend/docs/adr",
            "node_modules/foo/docs/adr",
            "build/docs/adr",
            ".hidden/docs/adr",
            // Inside an ADR directory: attachments, not another package.
            "docs/adr/files/docs/adr",
            // Not the pattern.
            "packages/other/adr",
            "packages/other/doc/adr",
        ] {
            write(&root.join(dir).join("x.md"), "");
        }
        assert_eq!(
            dirs_of(&discover_adr_dirs(root)),
            [
                (None, "docs/adr".to_string()),
                (Some("backend"), "packages/backend/docs/adr".to_string()),
                (Some("frontend"), "packages/frontend/docs/adr".to_string()),
            ]
        );
    }

    #[test]
    fn configured_dirs_turn_discovery_off() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        write(&root.join("docs/adr/x.md"), "");
        write(&root.join("packages/backend/docs/adr/x.md"), "");
        let config = |src: &str| Config::parse(src).unwrap();
        let found = |src: &str| dirs_of(&adr_dirs(root, &config(src)).unwrap()).len();
        assert_eq!(found(""), 2);
        assert_eq!(found("[adr]\ndirs = [\"docs/adr\"]\n"), 1);
        let packages = adr_dirs(
            root,
            &config("[[adr.packages]]\nname = \"api\"\ndir = \"services/api/adr\"\n"),
        )
        .unwrap();
        assert_eq!(
            dirs_of(&packages),
            [(Some("api"), "services/api/adr".to_string())]
        );
    }

    #[test]
    fn duplicate_or_invalid_package_names_are_an_error() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        write(&root.join("packages/backend/docs/adr/x.md"), "");
        write(&root.join("services/backend/docs/adr/x.md"), "");
        let err = adr_dirs(root, &Config::default()).unwrap_err().to_string();
        assert!(
            err.starts_with("two ADR directories of package `backend`: packages/backend/docs/adr and services/backend/docs/adr"),
            "{err}"
        );
        let config = Config::parse("[[adr.packages]]\nname = \"a?b\"\ndir = \"x\"\n").unwrap();
        let err = adr_dirs(root, &config).unwrap_err().to_string();
        assert!(err.starts_with("invalid package name `a?b`"), "{err}");
    }

    fn monorepo() -> (tempfile::TempDir, Project) {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        write(&root.join("adrmap.toml"), "");
        let adr = |rel: &str, supersedes: &str| {
            write(
                &root.join(rel),
                &format!("---\ntitle: T\nstatus: accepted\ndate: 2026-12-01\nsupersedes: [{supersedes}]\n---\n"),
            )
        };
        adr("docs/adr/20261001-global.md", "");
        adr("packages/backend/docs/adr/20261101-use-mysql.md", "");
        adr(
            "packages/backend/docs/adr/20261201-use-postgres.md",
            "20261101-use-mysql",
        );
        adr(
            "packages/frontend/docs/adr/20261201-use-postgres.md",
            "backend/20261101-use-mysql",
        );
        let loaded = Project::load(root).unwrap();
        assert_eq!(loaded.diagnostics, []);
        (tmp, loaded.project)
    }

    #[test]
    fn loads_a_monorepo_with_packages() {
        let (_tmp, p) = monorepo();
        let mut keys: Vec<String> = p.adrs.iter().map(|a| a.key().to_string()).collect();
        keys.sort();
        assert_eq!(
            keys,
            [
                "20261001-global",
                "backend/20261101-use-mysql",
                "backend/20261201-use-postgres",
                "frontend/20261201-use-postgres",
            ]
        );
        assert_eq!(p.packages(), ["backend", "frontend"]);
        let k = AdrKey::parse;
        assert_eq!(
            p.superseded_by[&k("backend/20261101-use-mysql")],
            [
                k("frontend/20261201-use-postgres"),
                k("backend/20261201-use-postgres")
            ]
        );
    }

    #[test]
    fn resolve_across_packages() {
        let (_tmp, p) = monorepo();
        let key = |r: &str| p.resolve(r).unwrap().key().to_string();
        assert_eq!(
            key("backend/20261201-use-postgres"),
            "backend/20261201-use-postgres"
        );
        assert_eq!(key("frontend/postgres"), "frontend/20261201-use-postgres");
        assert_eq!(key("mysql"), "backend/20261101-use-mysql");
        assert_eq!(key("global"), "20261001-global");
        assert_eq!(
            p.resolve("use-postgres").unwrap_err().to_string(),
            "ambiguous ADR reference `use-postgres`, candidates: backend/20261201-use-postgres, frontend/20261201-use-postgres"
        );
        assert_eq!(
            p.resolve("nincs/x").unwrap_err().to_string(),
            "unknown package `nincs` in `nincs/x`, packages: backend, frontend"
        );
        assert_eq!(
            p.resolve("frontend/mysql").unwrap_err().to_string(),
            "ADR not found: frontend/mysql"
        );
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
        assert!(lines[0].starts_with("docs/adr/20260102-no-frontmatter.md:1: missing frontmatter"));
        assert!(lines[1].starts_with("docs/adr/20260103-bad-status.md:3: unknown status \"foo\""));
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
        let k = AdrKey::parse;
        assert_eq!(
            p.superseded_by[&k("20260101-a")],
            [k("20260103-c"), k("20260102-b")]
        );
        assert!(!p.superseded_by.contains_key(&k("20260102-b")));
    }

    /// The history of `reference`: ADR keys oldest first, edges, current, cycle.
    fn history(
        p: &Project,
        reference: &str,
    ) -> (Vec<String>, Vec<String>, Vec<String>, Vec<String>) {
        let h = p.history(p.resolve(reference).unwrap());
        let keys = |keys: &[AdrKey]| keys.iter().map(ToString::to_string).collect();
        (
            h.adrs.iter().map(|a| a.key().to_string()).collect(),
            h.edges
                .iter()
                .map(|(new, old)| format!("{new}>{old}"))
                .collect(),
            keys(&h.current),
            keys(&h.cycle),
        )
    }

    #[test]
    fn history_of_a_chain_from_its_middle() {
        // c supersedes b, b supersedes a; d is unrelated.
        let p = project(&[
            ("20260101-a", ""),
            ("20260102-b", "20260101-a"),
            ("20260103-c", "20260102-b"),
            ("20260104-d", ""),
        ]);
        let (adrs, edges, current, cycle) = history(&p, "20260102-b");
        assert_eq!(adrs, ["20260101-a", "20260102-b", "20260103-c"]);
        assert_eq!(edges, ["20260102-b>20260101-a", "20260103-c>20260102-b"]);
        assert_eq!(current, ["20260103-c"]);
        assert!(cycle.is_empty());
        // The same history from either end.
        assert_eq!(history(&p, "20260101-a").0, adrs);
        assert_eq!(history(&p, "20260103-c").0, adrs);
    }

    #[test]
    fn history_without_links_is_the_adr_alone() {
        let p = project(&[("20260101-a", ""), ("20260102-b", "")]);
        let (adrs, edges, current, cycle) = history(&p, "20260101-a");
        assert_eq!(adrs, ["20260101-a"]);
        assert!(edges.is_empty());
        assert_eq!(current, ["20260101-a"]);
        assert!(cycle.is_empty());
    }

    #[test]
    fn history_with_branches_has_every_node_and_edge() {
        // d supersedes b and e; f also supersedes b; b supersedes a. Unknown targets are no links.
        let p = project(&[
            ("20260101-a", ""),
            ("20260102-b", "20260101-a, 20990101-nincs"),
            ("20260103-e", ""),
            ("20260104-d", "20260102-b, 20260103-e, 20260102-b"),
            ("20260105-f", "20260102-b"),
        ]);
        let (adrs, edges, current, cycle) = history(&p, "20260103-e");
        assert_eq!(
            adrs,
            [
                "20260101-a",
                "20260102-b",
                "20260103-e",
                "20260104-d",
                "20260105-f"
            ]
        );
        assert_eq!(
            edges,
            [
                "20260102-b>20260101-a",
                "20260104-d>20260102-b",
                "20260104-d>20260103-e",
                "20260105-f>20260102-b",
            ]
        );
        assert_eq!(current, ["20260104-d", "20260105-f"]);
        assert!(cycle.is_empty());
    }

    #[test]
    fn history_stops_at_a_cycle_and_names_it() {
        // a and b supersede each other; c supersedes a, and a supersedes the old z.
        let p = project(&[
            ("20260100-z", ""),
            ("20260101-a", "20260102-b, 20260100-z"),
            ("20260102-b", "20260101-a"),
            ("20260103-c", "20260101-a"),
        ]);
        let (adrs, edges, current, cycle) = history(&p, "20260102-b");
        assert_eq!(
            adrs,
            ["20260100-z", "20260101-a", "20260102-b", "20260103-c"]
        );
        assert_eq!(edges.len(), 4, "{edges:?}");
        assert_eq!(current, ["20260103-c"]);
        assert_eq!(cycle, ["20260101-a", "20260102-b"]);

        // An ADR that supersedes itself.
        let p = project(&[("20260101-a", "20260101-a")]);
        let (adrs, _, current, cycle) = history(&p, "20260101-a");
        assert_eq!(adrs, ["20260101-a"]);
        assert!(current.is_empty());
        assert_eq!(cycle, ["20260101-a"]);
    }

    #[test]
    fn history_across_packages() {
        let (_tmp, p) = monorepo();
        let (adrs, edges, current, cycle) = history(&p, "frontend/20261201-use-postgres");
        assert_eq!(
            adrs,
            [
                "backend/20261101-use-mysql",
                "backend/20261201-use-postgres",
                "frontend/20261201-use-postgres",
            ]
        );
        assert_eq!(
            edges,
            [
                "backend/20261201-use-postgres>backend/20261101-use-mysql",
                "frontend/20261201-use-postgres>backend/20261101-use-mysql",
            ]
        );
        assert_eq!(
            current,
            [
                "backend/20261201-use-postgres",
                "frontend/20261201-use-postgres"
            ]
        );
        assert!(cycle.is_empty());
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
