//! Parsers for a log4brains project: its `.log4brains.yml` and its ADRs, which keep their
//! metadata in the Markdown body (MADR style) instead of a frontmatter:
//!
//! ```markdown
//! # Use Postgres
//!
//! - Status: accepted
//! - Deciders: Alice, [Bob](https://github.com/bob)
//! - Date: 2020-01-01
//! - Tags: db, storage
//!
//! ## Context and Problem Statement
//! ```

use anyhow::{bail, Context, Result};
use serde::Deserialize;

pub const CONFIG_FILE: &str = ".log4brains.yml";

/// The metadata keys of a log4brains ADR, lowercase.
pub const META_KEYS: [&str; 4] = ["status", "date", "deciders", "tags"];

/// What adrmap needs from `.log4brains.yml`.
#[derive(Debug, Clone, PartialEq)]
pub struct L4bConfig {
    pub name: String,
    /// The ADR folders, relative to the project root, without `./` or a trailing `/`:
    /// `project.adrFolder` first, then the `adrFolder` of each package.
    pub adr_dirs: Vec<String>,
    /// The packages with a name and an ADR folder, as (name, folder): their ADRs become the
    /// ADRs of that package (`[[adr.packages]]`).
    pub packages: Vec<(String, String)>,
}

impl L4bConfig {
    /// The package of the ADR folder `dir` (one of `adr_dirs`), `None` for a global one.
    pub fn package_of(&self, dir: &str) -> Option<String> {
        self.packages
            .iter()
            .find(|(_, d)| d == dir)
            .map(|(name, _)| name.clone())
    }
}

#[derive(Deserialize)]
struct RawConfig {
    project: RawProject,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawProject {
    #[serde(default)]
    name: String,
    adr_folder: Option<String>,
    #[serde(default)]
    packages: Vec<RawPackage>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawPackage {
    #[serde(default)]
    name: String,
    adr_folder: Option<String>,
}

pub fn parse_l4b_config(src: &str) -> Result<L4bConfig> {
    let raw: RawConfig = serde_yaml_ng::from_str(src).context("invalid YAML")?;
    let project_folder = raw.project.adr_folder.map(|f| (String::new(), f));
    let package_folders = raw
        .project
        .packages
        .into_iter()
        .filter_map(|p| Some((p.name.trim().to_string(), p.adr_folder?)));
    let mut adr_dirs: Vec<String> = Vec::new();
    let mut packages: Vec<(String, String)> = Vec::new();
    for (name, folder) in project_folder.into_iter().chain(package_folders) {
        let dir = normalize_dir(&folder);
        if dir.is_empty() || adr_dirs.contains(&dir) {
            continue;
        }
        if !name.is_empty() && !packages.iter().any(|(n, _)| *n == name) {
            packages.push((name, dir.clone()));
        }
        adr_dirs.push(dir);
    }
    if adr_dirs.is_empty() {
        bail!("no `project.adrFolder` (or package `adrFolder`) found");
    }
    Ok(L4bConfig {
        name: raw.project.name.trim().to_string(),
        adr_dirs,
        packages,
    })
}

/// `./docs/adr/` → `docs/adr`.
fn normalize_dir(dir: &str) -> String {
    let mut dir = dir.trim().replace('\\', "/");
    while let Some(rest) = dir.strip_prefix("./") {
        dir = rest.to_string();
    }
    dir.trim_end_matches('/').to_string()
}

/// A log4brains ADR split into its parts.
#[derive(Debug, Clone, PartialEq)]
pub struct L4bAdr {
    /// The text of the first `# Title` heading, if the file starts with one.
    pub title: Option<String>,
    /// The metadata list below the title, as (lowercase key, value) pairs, in file order.
    /// HTML comments (`<!-- optional -->`) are removed from the values.
    pub meta: Vec<(String, String)>,
    /// Everything after the title and the metadata list, byte for byte, without the blank
    /// lines in front of it.
    pub body_rest: String,
}

impl L4bAdr {
    /// The value of a metadata key (lowercase); the first one when it is repeated.
    pub fn get(&self, key: &str) -> Option<&str> {
        self.meta
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }
}

/// Splits an ADR into title, metadata and the rest. Tolerant: keys in any case,
/// `-` or `*` bullets; the list ends at the first line that is not a known `- Key: value`
/// item, so nothing unknown is ever removed from the body.
pub fn parse_l4b_adr(src: &str) -> L4bAdr {
    let src = src.strip_prefix('\u{feff}').unwrap_or(src);
    let mut pos = skip_blank_lines(src, 0);

    let mut title = None;
    if let Some(line) = src[pos..].split_inclusive('\n').next() {
        let text = line.trim_end();
        if let Some(heading) = text.strip_prefix("# ").or((text == "#").then_some("")) {
            let heading = heading.trim().trim_end_matches('#').trim();
            title = Some(heading.to_string());
            pos += line.len();
        }
    }

    let after_title = pos;
    pos = skip_blank_lines(src, pos);
    let mut meta = Vec::new();
    for line in src[pos..].split_inclusive('\n') {
        let Some(item) = meta_item(line) else { break };
        meta.push(item);
        pos += line.len();
    }
    if meta.is_empty() {
        pos = after_title;
    }

    let rest = &src[skip_blank_lines(src, pos)..];
    L4bAdr {
        title,
        meta,
        body_rest: rest.to_string(),
    }
}

/// The byte offset of the first non-blank line at or after `pos`.
fn skip_blank_lines(src: &str, mut pos: usize) -> usize {
    for line in src[pos..].split_inclusive('\n') {
        if !line.trim().is_empty() {
            break;
        }
        pos += line.len();
    }
    pos
}

/// `- Status: accepted` → `("status", "accepted")`, for the keys in [`META_KEYS`].
fn meta_item(line: &str) -> Option<(String, String)> {
    let item = line.trim_start();
    let item = item
        .strip_prefix("- ")
        .or_else(|| item.strip_prefix("* "))?;
    let (key, value) = item.split_once(':')?;
    let key = key.trim().to_ascii_lowercase();
    if !META_KEYS.contains(&key.as_str()) {
        return None;
    }
    Some((key, strip_html_comments(value).trim().to_string()))
}

fn strip_html_comments(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(start) = rest.find("<!--") {
        out.push_str(&rest[..start]);
        match rest[start..].find("-->") {
            Some(end) => rest = &rest[start + end + 3..],
            None => {
                rest = "";
            }
        }
    }
    out.push_str(rest);
    out
}

/// `Alice, [Bob](https://github.com/bob)` → `["Alice", "Bob"]`.
pub fn parse_deciders(value: &str) -> Vec<String> {
    link_text(value)
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect()
}

/// log4brains tags are space and/or comma separated: `db, storage cloud` → 3 tags.
pub fn parse_tags(value: &str) -> Vec<String> {
    let mut tags: Vec<String> = Vec::new();
    for tag in link_text(value).split([',', ' ', '\t']) {
        let tag = tag.trim().trim_start_matches('#');
        if !tag.is_empty() && !tags.iter().any(|t| t == tag) {
            tags.push(tag.to_string());
        }
    }
    tags
}

/// Markdown links replaced by their text: `[Bob](https://x)` → `Bob`.
pub fn link_text(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(open) = rest.find('[') {
        let Some((text, _url, len)) = link_at(&rest[open..]) else {
            out.push_str(&rest[..=open]);
            rest = &rest[open + 1..];
            continue;
        };
        out.push_str(&rest[..open]);
        out.push_str(text);
        rest = &rest[open + len..];
    }
    out.push_str(rest);
    out
}

/// A `[text](url)` link at the start of `s`: (text, url, length in bytes).
fn link_at(s: &str) -> Option<(&str, &str, usize)> {
    let close = s.find("](")?;
    let text = &s[1..close];
    if text.contains('[') {
        return None;
    }
    let url_start = close + 2;
    let url_len = s[url_start..].find(')')?;
    Some((
        text,
        s[url_start..url_start + url_len].trim(),
        url_start + url_len + 1,
    ))
}

/// The status of a log4brains ADR. `superseded by [X](X.md)` carries the id of the
/// superseding ADR: the file stem of the link target, else the link text.
#[derive(Debug, Clone, PartialEq)]
pub enum L4bStatus {
    Plain(String),
    SupersededBy(Option<String>),
}

pub fn parse_status(value: &str) -> L4bStatus {
    let value = value.trim();
    let lower = value.to_ascii_lowercase();
    let Some(rest) = lower.strip_prefix("superseded by") else {
        return L4bStatus::Plain(lower);
    };
    // Same length in ASCII lowercase, so the offset is valid in `value` too.
    let rest = value[value.len() - rest.len()..].trim();
    let target = match rest.find('[').and_then(|i| link_at(&rest[i..])) {
        Some((text, url, _)) => {
            let url = url.split(['#', '?']).next().unwrap_or(url);
            let file = url.rsplit('/').next().unwrap_or(url);
            match file.strip_suffix(".md") {
                Some(stem) if !stem.is_empty() => stem.to_string(),
                _ => text.trim().to_string(),
            }
        }
        None => rest.trim_end_matches('.').trim().to_string(),
    };
    L4bStatus::SupersededBy((!target.is_empty()).then_some(target))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_with_packages() {
        let config = parse_l4b_config(
            "---\nproject:\n  name: Demo\n  tz: Europe/Paris\n  adrFolder: ./docs/adr\n  packages:\n    - name: backend\n      path: ./packages/backend\n      adrFolder: ./packages/backend/adr/\n    - name: web\n      path: ./web\n",
        )
        .unwrap();
        assert_eq!(config.name, "Demo");
        assert_eq!(config.adr_dirs, ["docs/adr", "packages/backend/adr"]);
        assert_eq!(
            config.packages,
            [("backend".to_string(), "packages/backend/adr".to_string())]
        );
        assert_eq!(
            config.package_of("packages/backend/adr").as_deref(),
            Some("backend")
        );
        assert_eq!(config.package_of("docs/adr"), None);
    }

    #[test]
    fn config_needs_an_adr_folder() {
        let err = parse_l4b_config("project:\n  name: X\n").unwrap_err();
        assert!(err.to_string().contains("adrFolder"), "{err}");
        assert!(parse_l4b_config("nope: [").is_err());
    }

    #[test]
    fn madr_adr_is_split() {
        let src = "# Use Postgres\n\n- Status: accepted\n- Deciders: Alice, [Bob](https://github.com/bob)\n- Date: 2020-01-01 <!-- optional -->\n- Tags: db storage, sql\n\nTechnical Story: #42\n\n## Context\n\nText.\n";
        let adr = parse_l4b_adr(src);
        assert_eq!(adr.title.as_deref(), Some("Use Postgres"));
        assert_eq!(adr.get("status"), Some("accepted"));
        assert_eq!(adr.get("date"), Some("2020-01-01"));
        assert_eq!(
            adr.get("deciders"),
            Some("Alice, [Bob](https://github.com/bob)")
        );
        assert_eq!(
            adr.body_rest,
            "Technical Story: #42\n\n## Context\n\nText.\n"
        );
        assert_eq!(
            parse_deciders(adr.get("deciders").unwrap()),
            ["Alice", "Bob"]
        );
        assert_eq!(
            parse_tags(adr.get("tags").unwrap()),
            ["db", "storage", "sql"]
        );
    }

    #[test]
    fn keys_are_case_insensitive_and_bullets_vary() {
        let adr = parse_l4b_adr("# T\n* status: Draft\n* TAGS: x\n\nBody\n");
        assert_eq!(
            adr.meta,
            [
                ("status".into(), "Draft".into()),
                ("tags".into(), "x".into())
            ]
        );
        assert_eq!(adr.body_rest, "Body\n");
    }

    #[test]
    fn unknown_list_items_stay_in_the_body() {
        let adr = parse_l4b_adr("# T\n\n- Status: accepted\n- Owner: Carol\n- Date: 2020-01-01\n");
        assert_eq!(adr.meta.len(), 1);
        assert_eq!(adr.body_rest, "- Owner: Carol\n- Date: 2020-01-01\n");
    }

    #[test]
    fn no_metadata_keeps_the_body_after_the_title() {
        let adr = parse_l4b_adr("\n# Title #\n\n## Context\n- a: b\n");
        assert_eq!(adr.title.as_deref(), Some("Title"));
        assert!(adr.meta.is_empty());
        assert_eq!(adr.body_rest, "## Context\n- a: b\n");
    }

    #[test]
    fn no_title() {
        let adr = parse_l4b_adr("## Context\n\nText\n");
        assert_eq!(adr.title, None);
        assert_eq!(adr.body_rest, "## Context\n\nText\n");
    }

    #[test]
    fn crlf_is_kept_in_the_body() {
        let adr = parse_l4b_adr("# T\r\n\r\n- Status: accepted\r\n\r\n## C\r\nx\r\n");
        assert_eq!(adr.get("status"), Some("accepted"));
        assert_eq!(adr.body_rest, "## C\r\nx\r\n");
    }

    #[test]
    fn statuses() {
        assert_eq!(
            parse_status(" Accepted "),
            L4bStatus::Plain("accepted".into())
        );
        assert_eq!(
            parse_status("in progress"),
            L4bStatus::Plain("in progress".into())
        );
        assert_eq!(
            parse_status("superseded by [20200105-b](20200105-b.md)"),
            L4bStatus::SupersededBy(Some("20200105-b".into()))
        );
        assert_eq!(
            parse_status("Superseded by [Use B](./20200105-use-b.md#top)"),
            L4bStatus::SupersededBy(Some("20200105-use-b".into()))
        );
        assert_eq!(
            parse_status("superseded by 20200105-b"),
            L4bStatus::SupersededBy(Some("20200105-b".into()))
        );
        assert_eq!(parse_status("superseded by"), L4bStatus::SupersededBy(None));
    }

    #[test]
    fn link_text_keeps_other_brackets() {
        assert_eq!(link_text("[a](x) and [b] [c](y)"), "a and [b] c");
    }
}
