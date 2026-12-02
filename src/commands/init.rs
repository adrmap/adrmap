//! `adrmap init`: creates `adrmap.toml`, the ADR directory and a first ADR.

use std::path::Path;

use anyhow::{bail, Context, Result};
use chrono::Local;

use crate::config::{Config, CONFIG_FILE};
use crate::repo::dir_name;

const FIRST_ADR: &str = include_str!("../../templates/first-adr.md");
const FIRST_ADR_SLUG: &str = "use-architecture-decision-records";

pub fn run(root: &Path) -> Result<()> {
    let config_path = root.join(CONFIG_FILE);
    if config_path.exists() {
        bail!(
            "{} already exists, nothing was changed",
            config_path.display()
        );
    }

    let config = Config::new(&dir_name(root));
    let adr_dir_rel = &config.adr.dirs[0];
    let adr_dir = root.join(adr_dir_rel);
    let today = Local::now().date_naive();
    let adr_file = format!("{}-{FIRST_ADR_SLUG}.md", today.format("%Y%m%d"));
    let adr_path = adr_dir.join(&adr_file);
    if adr_path.exists() {
        bail!("{} already exists, nothing was changed", adr_path.display());
    }

    std::fs::write(&config_path, config.to_toml()?)
        .with_context(|| format!("cannot write {}", config_path.display()))?;
    std::fs::create_dir_all(&adr_dir)
        .with_context(|| format!("cannot create {}", adr_dir.display()))?;
    let adr = FIRST_ADR.replace("{date}", &today.format("%Y-%m-%d").to_string());
    std::fs::write(&adr_path, adr)
        .with_context(|| format!("cannot write {}", adr_path.display()))?;

    println!("Created {CONFIG_FILE}");
    println!("Created {adr_dir_rel}/{adr_file}");
    println!();
    println!("Next: run `adrmap build` to generate the website.");
    Ok(())
}
