//! `adrmap status <adr> <status>`: sets the `status` of an ADR, leaving the rest of the file alone.

use std::path::Path;

use anyhow::Result;

use crate::adr::Status;
use crate::commands::supersede::{edit_file, shown};
use crate::frontmatter;
use crate::repo::Project;

pub fn run(root: &Path, reference: &str, status: Status) -> Result<()> {
    let project = Project::load(root)?.project;
    let adr = project.resolve(reference)?;
    let (path, new) = edit_file(adr, |src| frontmatter::set_status(src, status))?;
    std::fs::write(&path, new)?;
    println!("{}: status {status}", shown(root, &path));
    Ok(())
}
