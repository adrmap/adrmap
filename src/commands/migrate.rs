//! `adrmap migrate [--dry-run] [--force] [--from log4brains|adr-tools]`: converts a log4brains
//! or an adr-tools project in place.
//!
//! - log4brains: the ADRs get a YAML frontmatter, `.log4brains.yml` becomes `adrmap.toml` (the old
//!   file is kept as `.log4brains.yml.bak`).
//! - adr-tools: the ADRs get a YAML frontmatter and are renamed from `NNNN-slug.md` to
//!   `YYYYMMDD-slug.md` (without a `Date:` line: the date of the first commit, or today), and the
//!   links between them follow; `adrmap.toml` points to their folder (`.adr-dir`, or `doc/adr`).

use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use clap::ValueEnum;

use crate::commands::supersede::shown;
use crate::config::CONFIG_FILE;
use crate::migrate::adr_tools::{
    first_commit_date, parse_adr_dir, split_number, ADR_DIR_FILE, DEFAULT_DIR,
};
use crate::migrate::log4brains::{parse_l4b_config, CONFIG_FILE as L4B_CONFIG};
use crate::migrate::{plan, plan_adr_tools, FallbackDate, Outcome, Plan};

/// The tool a project is migrated from (`--from`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum MigrateFrom {
    Log4brains,
    AdrTools,
}

/// The project found in the root.
#[derive(Debug, PartialEq, Eq)]
enum Source {
    Log4brains,
    /// The ADR folder, relative to the root, with `/`.
    AdrTools {
        dir: String,
    },
}

pub fn run(root: &Path, dry_run: bool, force: bool, from: Option<MigrateFrom>) -> Result<()> {
    if root.join(CONFIG_FILE).exists() && !force {
        bail!("{CONFIG_FILE} already exists (already migrated?), nothing was changed; use --force to migrate anyway");
    }
    let source = detect(root, from)?;
    let plan = match &source {
        Source::Log4brains => plan_log4brains(root)?,
        Source::AdrTools { dir } => {
            let name = project_name(root);
            let mut files = Vec::new();
            for path in markdown_files(&root.join(dir))? {
                let src = std::fs::read_to_string(&path)
                    .with_context(|| format!("cannot read {}", path.display()))?;
                files.push((path, src));
            }
            let today = chrono::Local::now().date_naive();
            plan_adr_tools(&name, dir, files, &|path| {
                let rel = crate::repo::relative(root, path);
                first_commit_date(root, rel)
                    .map_or(FallbackDate::Today(today), FallbackDate::GitHistory)
            })
        }
    };

    if dry_run {
        println!("Dry run: nothing is written.");
        println!();
    }
    report_files(root, &plan);
    let config_toml = plan.config.to_toml()?;
    if dry_run {
        println!("{CONFIG_FILE} to be created:");
        for line in config_toml.lines() {
            println!("  {line}");
        }
        println!();
    } else {
        // Every new file first, then the old names: a failed write leaves the old ADRs in place.
        for (file, content) in plan.migrated() {
            let target = file.target();
            std::fs::write(target, content)
                .with_context(|| format!("cannot write {}", target.display()))?;
        }
        for (file, _) in plan.migrated() {
            if file.new_path.is_some() {
                std::fs::remove_file(&file.path)
                    .with_context(|| format!("cannot remove {}", file.path.display()))?;
            }
        }
        std::fs::write(root.join(CONFIG_FILE), &config_toml)
            .with_context(|| format!("cannot write {CONFIG_FILE}"))?;
        match source {
            Source::Log4brains => {
                let bak = format!("{L4B_CONFIG}.bak");
                std::fs::rename(root.join(L4B_CONFIG), root.join(&bak))
                    .with_context(|| format!("cannot rename {L4B_CONFIG} to {bak}"))?;
                println!("Created {CONFIG_FILE}, renamed {L4B_CONFIG} to {bak}");
            }
            Source::AdrTools { .. } => println!("Created {CONFIG_FILE}"),
        }
        println!();
    }
    report_summary(root, &plan);
    Ok(())
}

/// Which project to migrate: `--from`, or the one found in `root`.
fn detect(root: &Path, from: Option<MigrateFrom>) -> Result<Source> {
    let log4brains = root.join(L4B_CONFIG).is_file();
    let adr_tools = adr_tools_dir(root)?;
    match (from, log4brains, adr_tools) {
        (Some(MigrateFrom::Log4brains), ..) | (None, true, None) => Ok(Source::Log4brains),
        (Some(MigrateFrom::AdrTools), _, dir) => Ok(Source::AdrTools {
            dir: dir.unwrap_or_else(|| DEFAULT_DIR.to_string()),
        }),
        (None, false, Some(dir)) => Ok(Source::AdrTools { dir }),
        (None, true, Some(_)) => bail!(
            "both log4brains and adr-tools found, use --from log4brains or --from adr-tools"
        ),
        (None, false, None) => bail!(
            "no log4brains ({L4B_CONFIG}) or adr-tools ({ADR_DIR_FILE}, {DEFAULT_DIR}) project found; \
             run adrmap migrate in the root of the project (cannot read {L4B_CONFIG})"
        ),
    }
}

/// The ADR folder of an adr-tools project: the first line of `.adr-dir`, or `doc/adr` when it
/// has at least one `NNNN-*.md` file.
fn adr_tools_dir(root: &Path) -> Result<Option<String>> {
    let adr_dir = root.join(ADR_DIR_FILE);
    if adr_dir.is_file() {
        let src = std::fs::read_to_string(&adr_dir)
            .with_context(|| format!("cannot read {ADR_DIR_FILE}"))?;
        return match parse_adr_dir(&src) {
            Some(dir) => Ok(Some(dir)),
            None => bail!("{ADR_DIR_FILE} is empty: its first line must be the ADR folder"),
        };
    }
    let dir = root.join(DEFAULT_DIR);
    if !dir.is_dir() {
        return Ok(None);
    }
    let numbered = markdown_files(&dir)?.iter().any(|p| {
        p.file_stem()
            .and_then(|s| s.to_str())
            .is_some_and(|s| split_number(s).is_some())
    });
    Ok(numbered.then(|| DEFAULT_DIR.to_string()))
}

fn plan_log4brains(root: &Path) -> Result<Plan> {
    let src = std::fs::read_to_string(root.join(L4B_CONFIG)).with_context(|| {
        format!("cannot read {L4B_CONFIG}, run adrmap migrate in the root of a log4brains project")
    })?;
    let l4b = parse_l4b_config(&src).with_context(|| format!("{L4B_CONFIG}: invalid config"))?;
    let mut files = Vec::new();
    for dir in &l4b.adr_dirs {
        for path in markdown_files(&root.join(dir))? {
            let src = std::fs::read_to_string(&path)
                .with_context(|| format!("cannot read {}", path.display()))?;
            files.push((path, src, l4b.package_of(dir)));
        }
    }
    Ok(plan(&l4b, files))
}

/// The name of the project: the name of the root folder.
fn project_name(root: &Path) -> String {
    root.canonicalize()
        .ok()
        .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
        .unwrap_or_else(|| "ADRs".to_string())
}

/// The `*.md` files of a directory, sorted.
fn markdown_files(dir: &Path) -> Result<Vec<PathBuf>> {
    let entries = std::fs::read_dir(dir)
        .with_context(|| format!("cannot read ADR folder {}", dir.display()))?;
    let mut files = Vec::new();
    for entry in entries {
        let path = entry?.path();
        let is_md = path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("md"));
        if path.is_file() && is_md {
            files.push(path);
        }
    }
    files.sort();
    Ok(files)
}

fn report_files(root: &Path, plan: &Plan) {
    for file in &plan.files {
        let path = shown(root, &file.path);
        match &file.outcome {
            Outcome::Migrated { adr, .. } => {
                match &file.new_path {
                    Some(new) => println!("{path} → {}", shown(root, new)),
                    None => println!("{path}"),
                }
                println!("  title:      {}", adr.title);
                println!("  status:     {}", adr.status);
                println!("  date:       {}", adr.date.format("%Y-%m-%d"));
                println!("  tags:       {}", list(&adr.tags));
                println!("  deciders:   {}", list(&adr.deciders));
                if !adr.supersedes.is_empty() {
                    println!("  supersedes: {}", adr.supersedes.join(", "));
                }
                match file.links_rewritten {
                    0 => {}
                    1 => println!("  links:      1 rewritten to the new name"),
                    n => println!("  links:      {n} rewritten to the new names"),
                }
            }
            Outcome::Skipped(reason) => println!("{path}: skipped: {reason}"),
            Outcome::Ignored(reason) => println!("{path}: ignored: {reason}"),
        }
        for warning in &file.warnings {
            println!("  warning: {warning}");
        }
    }
    println!();
}

fn list(items: &[String]) -> String {
    if items.is_empty() {
        "-".to_string()
    } else {
        items.join(", ")
    }
}

fn report_summary(root: &Path, plan: &Plan) {
    let mut to_fix: Vec<String> = Vec::new();
    for file in &plan.files {
        if let Outcome::Skipped(reason) = &file.outcome {
            to_fix.push(format!("{}: {reason}", shown(root, &file.path)));
        }
    }
    if !plan.diagnostics.is_empty() {
        println!("Validation of the migrated ADRs:");
        for d in &plan.diagnostics {
            let d = crate::validate::Diagnostic {
                path: crate::repo::relative(root, &d.path).to_path_buf(),
                ..d.clone()
            };
            println!("  {d}");
            if d.is_error() {
                to_fix.push(d.to_string());
            }
        }
        println!();
    }
    if !to_fix.is_empty() {
        println!("Fix by hand:");
        for line in &to_fix {
            println!("  {line}");
        }
        println!();
    }
    let count = |f: fn(&Outcome) -> bool| plan.files.iter().filter(|p| f(&p.outcome)).count();
    let migrated = count(|o| matches!(o, Outcome::Migrated { .. }));
    let skipped = count(|o| matches!(o, Outcome::Skipped(_)));
    let ignored = count(|o| matches!(o, Outcome::Ignored(_)));
    let warned = plan.files.iter().filter(|f| !f.warnings.is_empty()).count();
    let renamed = match plan.renames.len() {
        0 => String::new(),
        n => format!(", {n} renamed"),
    };
    let links: usize = plan.files.iter().map(|f| f.links_rewritten).sum();
    let links = match links {
        0 => String::new(),
        1 => ", 1 link rewritten".to_string(),
        n => format!(", {n} links rewritten"),
    };
    println!(
        "Summary: {migrated} migrated, {skipped} skipped, {warned} with warnings, {ignored} ignored{renamed}{links}"
    );
}
