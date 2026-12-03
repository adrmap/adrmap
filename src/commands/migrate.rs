//! `adrmap migrate [--dry-run] [--force]`: converts a log4brains project in place.
//! The ADRs get a YAML frontmatter, `.log4brains.yml` becomes `adrmap.toml` (the old file is
//! kept as `.log4brains.yml.bak`).

use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};

use crate::commands::supersede::shown;
use crate::config::CONFIG_FILE;
use crate::migrate::log4brains::{parse_l4b_config, CONFIG_FILE as L4B_CONFIG};
use crate::migrate::{plan, Outcome, Plan};

pub fn run(root: &Path, dry_run: bool, force: bool) -> Result<()> {
    if root.join(CONFIG_FILE).exists() && !force {
        bail!("{CONFIG_FILE} already exists (already migrated?), nothing was changed; use --force to migrate anyway");
    }
    let l4b_path = root.join(L4B_CONFIG);
    let src = std::fs::read_to_string(&l4b_path).with_context(|| {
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
    let plan = plan(&l4b, files);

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
        for (file, content) in plan.migrated() {
            std::fs::write(&file.path, content)
                .with_context(|| format!("cannot write {}", file.path.display()))?;
        }
        std::fs::write(root.join(CONFIG_FILE), &config_toml)
            .with_context(|| format!("cannot write {CONFIG_FILE}"))?;
        let bak = format!("{L4B_CONFIG}.bak");
        std::fs::rename(&l4b_path, root.join(&bak))
            .with_context(|| format!("cannot rename {L4B_CONFIG} to {bak}"))?;
        println!("Created {CONFIG_FILE}, renamed {L4B_CONFIG} to {bak}");
        println!();
    }
    report_summary(root, &plan);
    Ok(())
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
                println!("{path}");
                println!("  title:      {}", adr.title);
                println!("  status:     {}", adr.status);
                println!("  date:       {}", adr.date.format("%Y-%m-%d"));
                println!("  tags:       {}", list(&adr.tags));
                println!("  deciders:   {}", list(&adr.deciders));
                if !adr.supersedes.is_empty() {
                    println!("  supersedes: {}", adr.supersedes.join(", "));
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
    println!(
        "Summary: {migrated} migrated, {skipped} skipped, {warned} with warnings, {ignored} ignored"
    );
}
