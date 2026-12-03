//! `adrmap supersede <old> <new>`: records that `new` supersedes `old`: `old` goes into the
//! `supersedes` list of `new`, and the status of `old` becomes `superseded`.

use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};

use crate::adr::{Adr, Status};
use crate::frontmatter;
use crate::repo::{relative, Project};
use crate::validate::display_path;

pub fn run(root: &Path, old: &str, new: &str) -> Result<()> {
    let project = Project::load(root)?.project;
    let old = project.resolve(old)?;
    let new = project.resolve(new)?;
    if old.key() == new.key() {
        bail!("an ADR cannot supersede itself: {}", old.key());
    }
    let reference = old.key().reference_from(new.package.as_deref());
    // Both edits first, so a failure leaves both files unchanged.
    let edits = [
        edit_file(new, |src| frontmatter::add_supersedes(src, &reference))?,
        edit_file(old, |src| frontmatter::set_status(src, Status::Superseded))?,
    ];
    for (path, content) in edits {
        std::fs::write(&path, content)
            .with_context(|| format!("cannot write {}", path.display()))?;
    }
    println!("{} supersedes {}", new.key(), old.key());
    Ok(())
}

/// Sets the status of `adr` to `superseded`.
pub fn mark_superseded(adr: &Adr) -> Result<()> {
    let (path, content) = edit_file(adr, |src| frontmatter::set_status(src, Status::Superseded))?;
    std::fs::write(&path, content).with_context(|| format!("cannot write {}", path.display()))
}

/// Reads the file of `adr` and applies `edit` to it, in memory.
pub fn edit_file(
    adr: &Adr,
    edit: impl FnOnce(&str) -> Result<String>,
) -> Result<(PathBuf, String)> {
    let path = adr.path.clone();
    let src = std::fs::read_to_string(&path)
        .with_context(|| format!("cannot read {}", path.display()))?;
    let content = edit(&src).with_context(|| format!("cannot update {}", path.display()))?;
    Ok((path, content))
}

/// A path for messages: relative to the project root, with `/` separators.
pub fn shown(root: &Path, path: &Path) -> String {
    display_path(relative(root, path))
}
