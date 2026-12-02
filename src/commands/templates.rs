//! `adrmap templates`: lists the ADR templates `new --template` accepts.

use std::path::Path;

use anyhow::Result;

use crate::config::{Config, CONFIG_FILE};
use crate::templates;

/// One template per line; the project default is marked with `(default)`.
pub fn run(root: &Path) -> Result<()> {
    let config = if root.join(CONFIG_FILE).exists() {
        Config::load(root)?
    } else {
        Config::default()
    };
    let default = templates::chosen(None, &config).trim().replace('\\', "/");
    let names = templates::BUILTIN
        .iter()
        .map(|(name, _)| name.to_string())
        .chain(templates::project_templates(root, &config));
    for name in names {
        if name == default {
            println!("{name} (default)");
        } else {
            println!("{name}");
        }
    }
    Ok(())
}
