//! `adrmap.toml`, the project configuration in the repository root.

use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};

use crate::validate::{display_path, Diagnostic};

pub const CONFIG_FILE: &str = "adrmap.toml";

/// The values of `[theme] style`: the built-in looks of the site (see docs/themes).
pub const THEME_STYLES: [&str; 5] = ["default", "docs", "timeline", "dashboard", "editorial"];

#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct Config {
    pub project: ProjectConfig,
    pub adr: AdrConfig,
    pub build: BuildConfig,
    #[serde(skip_serializing_if = "ThemeConfig::is_unset")]
    pub theme: ThemeConfig,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct ProjectConfig {
    /// Shown as the site title. Empty means the name of the project directory.
    pub name: String,
    /// An image shown in the header, relative to the project root; copied into the site.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub logo: Option<PathBuf>,
    /// The browser tab icon, relative to the project root. Unset means the logo, or the built-in
    /// adrmap icon without a logo.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub favicon: Option<PathBuf>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct ThemeConfig {
    /// The accent colour of links and highlights, `#rgb` or `#rrggbb`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub primary_color: Option<String>,
    /// The look of the site, one of [`THEME_STYLES`]. Unset means `default`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub style: Option<String>,
}

impl ThemeConfig {
    fn is_unset(&self) -> bool {
        *self == ThemeConfig::default()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct AdrConfig {
    /// ADR directories of global ADRs (no package), relative to the project root. With neither
    /// `dirs` nor `packages` set, the ADR directories are discovered: every `docs/adr` of the
    /// repository (see [`crate::repo::discover_adr_dirs`]).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dirs: Option<Vec<String>>,
    /// The template of new ADRs: `madr`, `nygard` or a file path relative to the
    /// project root. Unset means `madr`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub template: Option<String>,
    /// The packages of a monorepo, each with its own ADR directory: `[[adr.packages]]`.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub packages: Vec<PackageConfig>,
}

/// `[[adr.packages]] name = "backend", dir = "packages/backend/docs/adr"`.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct PackageConfig {
    pub name: String,
    /// The ADR directory of the package, relative to the project root.
    pub dir: String,
}

impl AdrConfig {
    /// Whether the ADR directories are discovered instead of configured.
    pub fn discovers(&self) -> bool {
        self.dirs.is_none() && self.packages.is_empty()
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
    /// A default config for a new project: its ADRs in `docs/adr`.
    pub fn new(name: &str) -> Config {
        Config {
            project: ProjectConfig {
                name: name.to_string(),
                ..ProjectConfig::default()
            },
            adr: AdrConfig {
                dirs: Some(vec!["docs/adr".to_string()]),
                ..AdrConfig::default()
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

    /// The problems of the theming keys: a logo or favicon that does not exist, an invalid
    /// colour. Errors of `adrmap.toml` (in `root`), like the ADR errors: `build` fails on them,
    /// `preview` shows them and leaves the broken setting out.
    pub fn diagnostics(&self, root: &Path) -> Vec<Diagnostic> {
        let file = root.join(CONFIG_FILE);
        let mut out = Vec::new();
        let images = [
            ("project.logo", &self.project.logo),
            ("project.favicon", &self.project.favicon),
        ];
        for (key, path) in images {
            if let Some(path) = path {
                if !root.join(path).is_file() {
                    out.push(Diagnostic::error(
                        &file,
                        None,
                        format!("{key}: file not found: {}", display_path(path)),
                    ));
                }
            }
        }
        if let Some(color) = &self.theme.primary_color {
            if !is_hex_color(color) {
                out.push(Diagnostic::error(
                    &file,
                    None,
                    format!(
                        "theme.primary_color: invalid colour {color:?} (expected #rgb or #rrggbb)"
                    ),
                ));
            }
        }
        if let Some(style) = &self.theme.style {
            if !THEME_STYLES.contains(&style.as_str()) {
                out.push(Diagnostic::error(
                    &file,
                    None,
                    format!(
                        "theme.style: unknown style {style:?} (expected one of: {})",
                        THEME_STYLES.join(", ")
                    ),
                ));
            }
        }
        out
    }
}

/// The project root of `start`: the nearest directory, `start` itself or one of its parents, that
/// holds an `adrmap.toml`.
pub fn find_root(start: &Path) -> Option<PathBuf> {
    start
        .ancestors()
        .find(|dir| dir.join(CONFIG_FILE).is_file())
        .map(Path::to_path_buf)
}

/// `#rgb` or `#rrggbb`.
pub fn is_hex_color(color: &str) -> bool {
    color
        .strip_prefix('#')
        .is_some_and(|hex| matches!(hex.len(), 3 | 6) && hex.bytes().all(|b| b.is_ascii_hexdigit()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_config_uses_defaults() {
        let config = Config::parse("").unwrap();
        assert_eq!(config, Config::default());
        // No dirs: discovered.
        assert_eq!(config.adr.dirs, None);
        assert!(config.adr.discovers());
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
        assert_eq!(config.adr.dirs, None);
        assert!(!Config::new("x").to_toml().unwrap().contains("template"));
    }

    #[test]
    fn theming_keys() {
        let config = Config::parse(
            "[project]\nname = \"Acme Platform\"\nlogo = \"docs/logo.svg\"\nfavicon = \"docs/icon.png\"\n\
             [theme]\nprimary_color = \"#e4572e\"\nstyle = \"timeline\"\n",
        )
        .unwrap();
        assert_eq!(config.project.name, "Acme Platform");
        assert_eq!(config.project.logo, Some(PathBuf::from("docs/logo.svg")));
        assert_eq!(config.project.favicon, Some(PathBuf::from("docs/icon.png")));
        assert_eq!(config.theme.primary_color.as_deref(), Some("#e4572e"));
        assert_eq!(config.theme.style.as_deref(), Some("timeline"));
        assert_eq!(Config::parse(&config.to_toml().unwrap()).unwrap(), config);
        // Unset keys stay out of a new adrmap.toml.
        let fresh = Config::new("x").to_toml().unwrap();
        assert!(
            !fresh.contains("logo") && !fresh.contains("[theme]"),
            "{fresh}"
        );
    }

    #[test]
    fn packages() {
        let config = Config::parse(
            "[adr]\n[[adr.packages]]\nname = \"backend\"\ndir = \"services/api/adr\"\n",
        )
        .unwrap();
        assert_eq!(
            config.adr.packages,
            [PackageConfig {
                name: "backend".into(),
                dir: "services/api/adr".into()
            }]
        );
        assert_eq!(config.adr.dirs, None);
        assert!(!config.adr.discovers());
        assert!(!Config::parse("[adr]\ndirs = []\n").unwrap().adr.discovers());
        let src = config.to_toml().unwrap();
        assert!(src.contains("[[adr.packages]]"), "{src}");
        assert_eq!(Config::parse(&src).unwrap(), config);
        assert!(!Config::new("x").to_toml().unwrap().contains("packages"));
    }

    #[test]
    fn find_root_walks_upwards() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("repo");
        let deep = root.join("docs/adr/img");
        std::fs::create_dir_all(&deep).unwrap();
        assert_eq!(find_root(&deep), None);

        std::fs::write(root.join(CONFIG_FILE), "").unwrap();
        assert_eq!(find_root(&deep), Some(root.clone()));
        assert_eq!(find_root(&root), Some(root.clone()));
        // The nearest one wins: a package with its own adrmap.toml.
        std::fs::write(deep.join(CONFIG_FILE), "").unwrap();
        assert_eq!(find_root(&deep), Some(deep.clone()));
        // A directory named adrmap.toml is not a config.
        let odd = root.join("x");
        std::fs::create_dir_all(odd.join(CONFIG_FILE)).unwrap();
        assert_eq!(find_root(&odd), Some(root));
    }

    #[test]
    fn hex_colors() {
        for ok in ["#e4572e", "#E4572E", "#fff"] {
            assert!(is_hex_color(ok), "{ok}");
        }
        for bad in ["e4572e", "#e4572", "#ggg", "orange", "#fff;}", ""] {
            assert!(!is_hex_color(bad), "{bad}");
        }
    }

    #[test]
    fn theming_diagnostics() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::create_dir(tmp.path().join("docs")).unwrap();
        std::fs::write(tmp.path().join("docs/logo.svg"), "<svg/>").unwrap();
        let ok = Config::parse(
            "[project]\nlogo = \"docs/logo.svg\"\n[theme]\nprimary_color = \"#abc\"\n",
        );
        assert_eq!(ok.unwrap().diagnostics(tmp.path()), []);
        for style in THEME_STYLES {
            let ok = Config::parse(&format!("[theme]\nstyle = \"{style}\"\n")).unwrap();
            assert_eq!(ok.diagnostics(tmp.path()), [], "{style}");
        }

        let bad = Config::parse(
            "[project]\nlogo = \"docs/nincs.svg\"\nfavicon = \"x.ico\"\n[theme]\nprimary_color = \"orange\"\nstyle = \"fancy\"\n",
        )
        .unwrap();
        let shown: Vec<String> = bad
            .diagnostics(tmp.path())
            .into_iter()
            .map(|d| {
                assert!(d.is_error());
                assert_eq!(d.path, tmp.path().join(CONFIG_FILE));
                d.message
            })
            .collect();
        assert_eq!(
            shown,
            [
                "project.logo: file not found: docs/nincs.svg",
                "project.favicon: file not found: x.ico",
                "theme.primary_color: invalid colour \"orange\" (expected #rgb or #rrggbb)",
                "theme.style: unknown style \"fancy\" (expected one of: default, docs, timeline, dashboard, editorial)",
            ]
        );
    }
}
