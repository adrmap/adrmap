//! `adrmap.toml`, the project configuration in the repository root.

use std::path::Path;

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};

pub const CONFIG_FILE: &str = "adrmap.toml";

#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct Config {
    pub project: ProjectConfig,
    pub adr: AdrConfig,
    pub build: BuildConfig,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct ProjectConfig {
    /// Shown as the site title. Empty means the name of the project directory.
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct AdrConfig {
    /// ADR directories, relative to the project root.
    pub dirs: Vec<String>,
    /// The template of new ADRs: `madr`, `nygard` or a file path relative to the
    /// project root. Unset means `madr`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub template: Option<String>,
}

impl Default for AdrConfig {
    fn default() -> Self {
        AdrConfig {
            dirs: vec!["docs/adr".to_string()],
            template: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct BuildConfig {
    /// Where `adrmap build` writes the site, relative to the project root.
    pub out_dir: String,
}

impl Default for BuildConfig {
    fn default() -> Self {
        BuildConfig {
            out_dir: ".adrmap/out".to_string(),
        }
    }
}

impl Config {
    /// A default config for a new project.
    pub fn new(name: &str) -> Config {
        Config {
            project: ProjectConfig {
                name: name.to_string(),
            },
            ..Config::default()
        }
    }

    /// Loads `adrmap.toml` from `root`.
    pub fn load(root: &Path) -> Result<Config> {
        let path = root.join(CONFIG_FILE);
        if !path.is_file() {
            bail!(
                "no {CONFIG_FILE} found in {}, run: adrmap init",
                root.display()
            );
        }
        let src = std::fs::read_to_string(&path)
            .with_context(|| format!("cannot read {}", path.display()))?;
        Self::parse(&src).with_context(|| format!("{}: invalid config", path.display()))
    }

    pub fn parse(src: &str) -> Result<Config> {
        Ok(toml::from_str(src)?)
    }

    pub fn to_toml(&self) -> Result<String> {
        Ok(toml::to_string(self)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_config_uses_defaults() {
        let config = Config::parse("").unwrap();
        assert_eq!(config, Config::default());
        assert_eq!(config.adr.dirs, ["docs/adr"]);
        assert_eq!(config.build.out_dir, ".adrmap/out");
    }

    #[test]
    fn round_trips() {
        let config = Config::new("demo");
        let src = config.to_toml().unwrap();
        assert!(src.contains("[project]\nname = \"demo\""), "{src}");
        assert_eq!(Config::parse(&src).unwrap(), config);
    }

    #[test]
    fn partial_sections_keep_defaults() {
        let config = Config::parse("[project]\nname = \"x\"\n[build]\n").unwrap();
        assert_eq!(config.project.name, "x");
        assert_eq!(config.build.out_dir, ".adrmap/out");
    }

    #[test]
    fn template_is_optional() {
        let config = Config::parse("[adr]\ntemplate = \"nygard\"\n").unwrap();
        assert_eq!(config.adr.template.as_deref(), Some("nygard"));
        assert_eq!(config.adr.dirs, ["docs/adr"]);
        assert!(!Config::new("x").to_toml().unwrap().contains("template"));
    }
}
