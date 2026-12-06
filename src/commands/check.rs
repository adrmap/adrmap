//! `adrmap check`: the validation of `build`, without rendering or writing anything.

use std::path::Path;

use anyhow::{bail, Result};

use super::{adr_count, plural, report};
use crate::repo::Project;

pub fn run(root: &Path) -> Result<()> {
    let loaded = Project::load(root)?;
    let (errors, warnings) = report(&loaded.diagnostics);
    if errors > 0 {
        bail!("{} in the ADRs", plural(errors, "error"));
    }
    let checked = adr_count(&loaded.project);
    if warnings == 0 {
        println!("Checked {checked}: no problems");
    } else {
        println!(
            "Checked {checked}: 0 errors, {}",
            plural(warnings, "warning")
        );
    }
    Ok(())
}
