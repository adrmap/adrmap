//! `adrmap build`: renders the static website.

use std::path::{Path, PathBuf};

use anyhow::{bail, Result};

use super::{adr_count, plural, report};
use crate::repo::Project;
use crate::site;

pub fn run(root: &Path, out: Option<PathBuf>) -> Result<()> {
    let loaded = Project::load(root)?;
    let (errors, _) = report(&loaded.diagnostics);
    if errors > 0 {
        bail!(
            "{} in the ADRs, the site was not built",
            plural(errors, "error")
        );
    }

    let project = loaded.project;
    let out_dir = out.unwrap_or_else(|| root.join(&project.config.build.out_dir));
    site::render(&project, &[])?.write_to(&out_dir)?;
    println!("Rendered {} to {}", adr_count(&project), out_dir.display());
    println!("Open {}", out_dir.join("index.html").display());
    Ok(())
}
