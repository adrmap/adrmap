//! `adrmap build`: renders the static website.

use std::path::{Path, PathBuf};

use anyhow::{bail, Result};

use crate::repo::Project;
use crate::site;

pub fn run(root: &Path, out: Option<PathBuf>) -> Result<()> {
    let loaded = Project::load(root)?;
    for diagnostic in &loaded.diagnostics {
        eprintln!("{diagnostic}");
    }
    let errors = loaded.diagnostics.iter().filter(|d| d.is_error()).count();
    if errors > 0 {
        let plural = if errors == 1 { "" } else { "s" };
        bail!("{errors} error{plural} in the ADRs, the site was not built");
    }

    let project = loaded.project;
    let out_dir = out.unwrap_or_else(|| root.join(&project.config.build.out_dir));
    site::render(&project, &[])?.write_to(&out_dir)?;
    let count = project.adrs.len();
    let plural = if count == 1 { "" } else { "s" };
    // With several ADR directories (a monorepo), how many: "4 ADRs from 3 locations".
    let locations = match project.dirs.len() {
        0 | 1 => String::new(),
        n => format!(" from {n} locations"),
    };
    println!(
        "Rendered {count} ADR{plural}{locations} to {}",
        out_dir.display()
    );
    println!("Open {}", out_dir.join("index.html").display());
    Ok(())
}
