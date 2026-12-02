//! `adrmap build`: renders the static website.

use std::path::{Path, PathBuf};

use anyhow::Result;

use crate::repo::Project;
use crate::site;

pub fn run(root: &Path, out: Option<PathBuf>) -> Result<()> {
    let project = Project::load(root)?;
    let out_dir = out.unwrap_or_else(|| root.join(&project.config.build.out_dir));
    site::render(&project)?.write_to(&out_dir)?;
    let count = project.adrs.len();
    let plural = if count == 1 { "" } else { "s" };
    println!("Rendered {count} ADR{plural} to {}", out_dir.display());
    println!("Open {}", out_dir.join("index.html").display());
    Ok(())
}
