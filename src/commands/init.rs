//! `adrmap init`: creates `adrmap.toml`, the ADR directory and a first ADR.

use std::path::Path;

use anyhow::{bail, Context, Result};
use chrono::Local;

use crate::adr::{Adr, Status};
use crate::config::{Config, CONFIG_FILE};
use crate::repo::{dir_name, discover_adr_dirs};
use crate::templates::{self, TemplateSource};
use crate::validate::display_path;

const FIRST_ADR: &str = include_str!("../../templates/first-adr.md");
const FIRST_ADR_NYGARD: &str = include_str!("../../templates/first-adr-nygard.md");
const FIRST_ADR_TITLE: &str = "Use Architecture Decision Records";
const FIRST_ADR_SLUG: &str = "use-architecture-decision-records";

/// `template`: the `--template` flag; it is saved as `adr.template` and the
/// first ADR is written with it.
pub fn run(root: &Path, template: Option<String>) -> Result<()> {
    let config_path = root.join(CONFIG_FILE);
    if config_path.exists() {
        bail!(
            "{} already exists, nothing was changed",
            config_path.display()
        );
    }

    let mut config = Config::new(&dir_name(root));
    let source = templates::resolve(root, templates::chosen(template.as_deref(), &config))?;
    config.adr.template = template.map(|t| t.trim().to_string());

    // A monorepo that has ADRs already: only the config, without `adr.dirs`, so every build
    // discovers the ADR directories.
    let found = discover_adr_dirs(root);
    if found.len() > 1 || found.iter().any(|d| d.package.is_some()) {
        config.adr.dirs = None;
        std::fs::write(&config_path, config.to_toml()?)
            .with_context(|| format!("cannot write {}", config_path.display()))?;
        println!("Created {CONFIG_FILE}");
        println!();
        println!(
            "Found {} ADR directories (discovered on every build):",
            found.len()
        );
        for dir in &found {
            match &dir.package {
                Some(package) => println!("  {} (package {package})", display_path(&dir.path)),
                None => println!("  {}", display_path(&dir.path)),
            }
        }
        println!();
        println!("Next: run `adrmap build` to generate the website.");
        return Ok(());
    }

    let adr_dir_rel = "docs/adr";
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
    let date = today.format("%Y-%m-%d").to_string();
    let adr = match &source {
        TemplateSource::Builtin("nygard") => FIRST_ADR_NYGARD.replace("{date}", &date),
        TemplateSource::Builtin(_) => FIRST_ADR.replace("{date}", &date),
        TemplateSource::File(_) => {
            let mut adr = Adr {
                id: format!("{}-{FIRST_ADR_SLUG}", today.format("%Y%m%d")),
                package: None,
                path: adr_path.clone(),
                title: FIRST_ADR_TITLE.to_string(),
                status: Status::Accepted,
                date: today,
                tags: Vec::new(),
                deciders: Vec::new(),
                supersedes: Vec::new(),
                body: String::new(),
            };
            adr.body = templates::render_body(root, &source, &adr)?;
            adr.to_markdown()
        }
    };
    std::fs::write(&adr_path, adr)
        .with_context(|| format!("cannot write {}", adr_path.display()))?;

    println!("Created {CONFIG_FILE}");
    println!("Created {adr_dir_rel}/{adr_file}");
    println!();
    println!("Next: run `adrmap build` to generate the website.");
    Ok(())
}
