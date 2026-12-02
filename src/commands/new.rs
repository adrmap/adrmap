//! `adrmap new`: creates an ADR from a template (see `crate::templates`).
//! Without a title, in a terminal, it asks for the fields and opens the file in `$EDITOR`.

use std::fs::OpenOptions;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use chrono::{Local, NaiveDate};
use clap::Args;

use crate::adr::{Adr, Status};
use crate::commands::supersede::mark_superseded;
use crate::config::{Config, CONFIG_FILE};
use crate::editor::open_in_editor;
use crate::prompt::{self, NewInput};
use crate::repo::Project;
use crate::slug::slugify;
use crate::templates;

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
    /// madr | nygard | path of a template file [default: adr.template in adrmap.toml, madr]
    #[arg(long, value_name = "NAME|PATH")]
    pub template: Option<String>,
    /// Open the new ADR in $VISUAL / $EDITOR [default: only when asked interactively]
    #[arg(long, conflicts_with = "no_edit")]
    pub edit: bool,
    /// Do not open an editor
    #[arg(long)]
    pub no_edit: bool,
    /// An older ADR this one supersedes (id or unique part of it); it becomes `superseded`
    #[arg(long, value_name = "ADR")]
    pub supersedes: Vec<String>,
}

pub fn run(root: &Path, args: NewArgs) -> Result<()> {
    let flags = NewInput {
        title: args
            .title
            .as_deref()
            .map(str::trim)
            .unwrap_or_default()
            .to_string(),
        status: args.status,
        tags: clean(args.tags),
        deciders: clean(args.deciders),
    };
    let interactive = flags.title.is_empty();
    let input = if !interactive {
        flags
    } else if prompt::is_interactive() {
        prompt::ask(flags)?
    } else {
        bail!(
            "please provide a title, e.g.: adrmap new \"Use Postgres\", \
             or run it in an interactive terminal"
        );
    };
    let (path, shown) = create(
        root,
        input,
        args.date,
        args.dir,
        args.template.as_deref(),
        &args.supersedes,
    )?;
    if args.edit || (interactive && !args.no_edit) {
        if let Err(err) = open_in_editor(&path) {
            eprintln!("warning: {err:#}; the ADR was kept");
        }
    }
    println!("{shown}");
    Ok(())
}

/// Writes the ADR and returns its path, plus the path to print (relative to `root`, with `/`).
fn create(
    root: &Path,
    input: NewInput,
    date: Option<NaiveDate>,
    dir: Option<PathBuf>,
    template: Option<&str>,
    supersedes: &[String],
) -> Result<(PathBuf, String)> {
    let title = input.title.as_str();
    let slug = slugify(title);
    if slug.is_empty() {
        bail!("cannot make a file name from the title `{title}`: it has no letters or digits");
    }
    // With `--dir`, adrmap.toml is optional, as before.
    let config = if dir.is_some() && !root.join(CONFIG_FILE).exists() {
        Config::default()
    } else {
        Config::load(root)?
    };
    let dir = match dir {
        Some(dir) => dir,
        None => match config.adr.dirs.first() {
            Some(dir) => PathBuf::from(dir),
            None => bail!("adr.dirs in adrmap.toml is empty, add a directory or use --dir"),
        },
    };
    let template = templates::resolve(root, templates::chosen(template, &config))?;
    let date = date.unwrap_or_else(|| Local::now().date_naive());
    // Resolved before anything is written, so a bad reference creates no file.
    let project = if supersedes.is_empty() {
        None
    } else {
        Some(Project::load(root)?.project)
    };
    let mut superseded: Vec<&Adr> = Vec::new();
    if let Some(project) = &project {
        for reference in supersedes {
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
    let mut adr = Adr {
        id: base.clone(),
        path: abs_dir.join(format!("{base}.md")),
        title: title.to_string(),
        status: input.status,
        date,
        tags: input.tags,
        deciders: input.deciders,
        supersedes: superseded.iter().map(|a| a.id.clone()).collect(),
        body: String::new(),
    };
    adr.body = templates::render_body(root, &template, &adr)?;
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
                let shown = format!("{}/{id}.md", dir.trim_end_matches(['/', '\\']));
                return Ok((path, shown));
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
