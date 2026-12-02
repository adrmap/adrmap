//! `adrmap new`: creates an ADR from the built-in template.

use std::fs::OpenOptions;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use chrono::{Local, NaiveDate};
use clap::Args;

use crate::adr::{Adr, Status};
use crate::commands::supersede::mark_superseded;
use crate::config::Config;
use crate::repo::Project;
use crate::slug::slugify;

const MADR_BODY: &str = include_str!("../../templates/adr/madr.md");

#[derive(Debug, Args)]
pub struct NewArgs {
    /// Title of the ADR, e.g. "Use Postgres"
    pub title: Option<String>,
    /// draft | proposed | accepted | rejected | deprecated | superseded
    #[arg(long, default_value = "draft")]
    pub status: Status,
    /// Comma-separated tags, e.g. db,storage
    #[arg(long, value_delimiter = ',', value_name = "TAGS")]
    pub tags: Vec<String>,
    /// Comma-separated deciders, e.g. Alice,Bob
    #[arg(long, value_delimiter = ',', value_name = "DECIDERS")]
    pub deciders: Vec<String>,
    /// Date of the decision (YYYY-MM-DD) [default: today]
    #[arg(long, value_name = "YYYY-MM-DD")]
    pub date: Option<NaiveDate>,
    /// ADR directory [default: the first of adr.dirs in adrmap.toml]
    #[arg(long, value_name = "DIR")]
    pub dir: Option<PathBuf>,
    /// An older ADR this one supersedes (id or unique part of it); it becomes `superseded`
    #[arg(long, value_name = "ADR")]
    pub supersedes: Vec<String>,
}

pub fn run(root: &Path, args: NewArgs) -> Result<()> {
    let title = args.title.as_deref().map(str::trim).unwrap_or_default();
    if title.is_empty() {
        bail!("please provide a title, e.g.: adrmap new \"Use Postgres\"");
    }
    let slug = slugify(title);
    if slug.is_empty() {
        bail!("cannot make a file name from the title `{title}`: it has no letters or digits");
    }
    let dir = match args.dir {
        Some(dir) => dir,
        None => {
            let config = Config::load(root)?;
            match config.adr.dirs.first() {
                Some(dir) => PathBuf::from(dir),
                None => bail!("adr.dirs in adrmap.toml is empty, add a directory or use --dir"),
            }
        }
    };
    let date = args.date.unwrap_or_else(|| Local::now().date_naive());
    // Resolved before anything is written, so a bad reference creates no file.
    let project = if args.supersedes.is_empty() {
        None
    } else {
        Some(Project::load(root)?.project)
    };
    let mut superseded: Vec<&Adr> = Vec::new();
    if let Some(project) = &project {
        for reference in &args.supersedes {
            let old = project.resolve(reference)?;
            if !superseded.iter().any(|a| a.id == old.id) {
                superseded.push(old);
            }
        }
    }

    let abs_dir = root.join(&dir);
    std::fs::create_dir_all(&abs_dir)
        .with_context(|| format!("cannot create {}", abs_dir.display()))?;

    let base = format!("{}-{slug}", date.format("%Y%m%d"));
    let adr = Adr {
        id: base.clone(),
        path: abs_dir.join(format!("{base}.md")),
        title: title.to_string(),
        status: args.status,
        date,
        tags: clean(args.tags),
        deciders: clean(args.deciders),
        supersedes: superseded.iter().map(|a| a.id.clone()).collect(),
        body: MADR_BODY.to_string(),
    };
    let content = adr.to_markdown();

    // Never overwrite: on a clash try `-2`, `-3`, ...
    for n in 1.. {
        let id = if n == 1 {
            base.clone()
        } else {
            format!("{base}-{n}")
        };
        let path = abs_dir.join(format!("{id}.md"));
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(mut file) => {
                file.write_all(content.as_bytes())
                    .with_context(|| format!("cannot write {}", path.display()))?;
                for old in &superseded {
                    mark_superseded(old)?;
                }
                // `/` on every OS, like `init`: the same output for scripts everywhere.
                let dir = dir.to_string_lossy();
                println!("{}/{id}.md", dir.trim_end_matches(['/', '\\']));
                return Ok(());
            }
            Err(err) if err.kind() == ErrorKind::AlreadyExists => continue,
            Err(err) => {
                return Err(err).with_context(|| format!("cannot create {}", path.display()))
            }
        }
    }
    unreachable!()
}

/// Trims the values of a comma-separated list and drops the empty ones.
fn clean(values: Vec<String>) -> Vec<String> {
    values
        .into_iter()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
        .collect()
}
