//! Parsers for an adr-tools project: its `.adr-dir` file and its ADRs, which keep their
//! metadata in the Markdown body:
//!
//! ```markdown
//! # 2. Use Postgres
//!
//! Date: 2020-01-01
//!
//! ## Status
//!
//! Accepted
//!
//! Supersedes [1. Use MySQL](0001-use-mysql.md)
//!
//! ## Context
//! ```

use std::collections::BTreeMap;
use std::path::Path;
use std::process::Command;

use chrono::NaiveDate;

use crate::adr::Status;
use crate::markdown::{is_relative, link_destinations};

/// The file in the project root that names the ADR folder.
pub const ADR_DIR_FILE: &str = ".adr-dir";
/// The ADR folder when there is no `.adr-dir`.
pub const DEFAULT_DIR: &str = "doc/adr";

/// The ADR folder named by the first line of `.adr-dir`: `./doc/arch/` → `doc/arch`.
pub fn parse_adr_dir(src: &str) -> Option<String> {
    let line = src.lines().next()?.trim().replace('\\', "/");
    let mut dir = line.as_str();
    while let Some(rest) = dir.strip_prefix("./") {
        dir = rest;
    }
    let dir = dir.trim_end_matches('/');
    (!dir.is_empty()).then(|| dir.to_string())
}

/// `0001-use-postgres` → `(1, "use-postgres")`: the stem of an adr-tools ADR file. The number
/// may have any length.
pub fn split_number(stem: &str) -> Option<(u32, &str)> {
    let (number, slug) = stem.split_once('-')?;
    if number.is_empty() || !number.bytes().all(|b| b.is_ascii_digit()) || slug.is_empty() {
        return None;
    }
    Some((number.parse().ok()?, slug))
}

/// How a line of the `## Status` section links to another ADR.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Relation {
    Supersedes,
    SupersededBy,
}

/// An adr-tools ADR split into its parts.
#[derive(Debug, Clone, PartialEq)]
pub struct AdrToolsAdr {
    /// The text of the first `# N. Title` heading without the number, if the file starts with one.
    pub title: Option<String>,
    /// The value of the `Date:` line above the first `##` heading, if there is one.
    pub date: Option<String>,
    /// The non-blank lines of the `## Status` section that are not `Supersedes` /
    /// `Superseded by` links, trimmed: the status, and links adrmap has no field for.
    pub status_lines: Vec<String>,
    /// The `Supersedes` / `Superseded by` links of the `## Status` section, as (relation, stem
    /// of the target file), in file order.
    pub links: Vec<(Relation, String)>,
    /// Everything but the title, the `Date:` line and the `## Status` section, byte for byte,
    /// without the blank lines in front of it. Status lines that are neither the status nor a
    /// `Supersedes` / `Superseded by` link (`Amends [..](..)`) stay where the section was.
    pub body_rest: String,
}

impl AdrToolsAdr {
    pub fn date(&self) -> Option<NaiveDate> {
        NaiveDate::parse_from_str(self.date.as_deref()?, "%Y-%m-%d").ok()
    }

    /// The status line: the first line of the `## Status` section that is not a link.
    pub fn status_text(&self) -> Option<&str> {
        self.status_lines
            .iter()
            .find(|l| !is_link_line(l))
            .map(String::as_str)
    }
}

/// Splits an adr-tools ADR. Tolerant: headings and `Date:` in any case, extra blank lines.
pub fn parse_adr_tools_adr(src: &str) -> AdrToolsAdr {
    let src = src.strip_prefix('\u{feff}').unwrap_or(src);
    let lines: Vec<&str> = src.split_inclusive('\n').collect();
    let mut i = 0;
    while i < lines.len() && lines[i].trim().is_empty() {
        i += 1;
    }

    let mut title = None;
    let mut removed = vec![false; lines.len()];
    if let Some(heading) = lines.get(i).and_then(|l| h1(l)) {
        title = Some(strip_number(heading).to_string());
        removed[i] = true;
        i += 1;
    }

    // `Date:` in the header, above the first `##` heading.
    let mut date = None;
    let mut j = i;
    while j < lines.len() && !lines[j].starts_with("##") {
        let line = lines[j].trim();
        if let Some(value) = strip_key(line, "date:") {
            date = Some(value.trim().to_string());
            removed[j] = true;
            break;
        }
        j += 1;
    }

    // The `## Status` section: its heading up to the next `#`/`##` heading.
    let mut status_lines = Vec::new();
    let mut links = Vec::new();
    let mut section = None;
    if let Some(start) = (i..lines.len()).find(|&k| is_status_heading(lines[k])) {
        let end = (start + 1..lines.len())
            .find(|&k| is_section_heading(lines[k]))
            .unwrap_or(lines.len());
        for line in &lines[start + 1..end] {
            let text = line.trim();
            if text.is_empty() {
                continue;
            }
            match relation(text) {
                Some(relation) => {
                    links.extend(link_targets(text).into_iter().map(|t| (relation, t)));
                }
                None => {
                    status_lines.push(text.to_string());
                }
            }
        }
        section = Some((start, end));
    }
    // The status lines that are links of another kind stay in the body.
    let kept: Vec<&String> = status_lines.iter().filter(|l| is_link_line(l)).collect();

    let mut body = String::new();
    let mut k = 0;
    while k < lines.len() {
        if let Some((_, end)) = section.filter(|(start, _)| *start == k) {
            for line in &kept {
                body.push_str(line);
                body.push_str("\n\n");
            }
            k = end;
            continue;
        }
        if !removed[k] {
            body.push_str(lines[k]);
        }
        k += 1;
    }
    let start = body.len() - body.trim_start_matches(['\n', '\r', ' ', '\t']).len();
    // Keep the indentation of the first non-blank line: only whole blank lines are dropped.
    let start = body[..start].rfind('\n').map_or(0, |n| n + 1);
    AdrToolsAdr {
        title,
        date,
        status_lines,
        links,
        body_rest: body[start..].to_string(),
    }
}

/// The status of a `## Status` line: its first word, case-insensitive (`Accepted on 2020-01-01`
/// → accepted). `Status: Accepted` is understood too. `None` for anything else.
pub fn parse_status(line: &str) -> Option<Status> {
    let line = strip_key(line.trim(), "status:").unwrap_or(line);
    let word = line
        .split_whitespace()
        .next()?
        .trim_matches(|c: char| !c.is_alphanumeric());
    match word.to_ascii_lowercase().as_str() {
        "superceded" => Some(Status::Superseded),
        word => word.parse().ok(),
    }
}

/// Rewrites the links of `body` to renamed ADRs (`renames`: old file stem → new file stem):
/// `[x](0002-b.md)`, `[x](./0002-b.md#context)`, images, and reference definitions
/// (`[1]: 0002-b.md`). Only the destination changes, the rest of `body` stays byte for byte. Links
/// with a directory (`../adr/0002-b.md`), external and absolute links are left alone. Returns the
/// new body and the number of rewritten links.
pub fn rewrite_links(body: &str, renames: &BTreeMap<String, String>) -> (String, usize) {
    let mut out = String::with_capacity(body.len());
    let mut done = 0;
    let mut count = 0;
    for range in link_destinations(body) {
        let Some(new) = renamed_url(&body[range.clone()], renames) else {
            continue;
        };
        out.push_str(&body[done..range.start]);
        out.push_str(&new);
        done = range.end;
        count += 1;
    }
    out.push_str(&body[done..]);
    (out, count)
}

/// `./0002-b.md#x` → `./20160213-b.md#x` when `0002-b` is renamed.
fn renamed_url(url: &str, renames: &BTreeMap<String, String>) -> Option<String> {
    if !is_relative(url) {
        return None;
    }
    let (path, suffix) = url.split_at(url.find(['#', '?']).unwrap_or(url.len()));
    let (dot, name) = match path.strip_prefix("./") {
        Some(name) => ("./", name),
        None => ("", path),
    };
    let new = renames.get(name.strip_suffix(".md")?)?;
    Some(format!("{dot}{new}.md{suffix}"))
}

/// The date `path` was first committed (`git log --diff-filter=A --follow`), run in `root`.
/// `None` when git is not installed, `root` is not a repository or the file is not committed.
pub fn first_commit_date(root: &Path, path: &Path) -> Option<NaiveDate> {
    let output = Command::new("git")
        .current_dir(root)
        .args(["log", "--diff-filter=A", "--follow", "--format=%as", "--"])
        .arg(path)
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    // Newest first: with `--follow` a renamed file was added more than once.
    let stdout = String::from_utf8_lossy(&output.stdout);
    let last = stdout.lines().rfind(|l| !l.trim().is_empty())?;
    NaiveDate::parse_from_str(last.trim(), "%Y-%m-%d").ok()
}

/// `# 1. Record decisions` → `Some("1. Record decisions")`.
fn h1(line: &str) -> Option<&str> {
    let text = line.trim_end();
    let heading = text.strip_prefix("# ").or((text == "#").then_some(""))?;
    Some(heading.trim().trim_end_matches('#').trim())
}

/// `1. Record decisions` → `Record decisions`; a title without a number is unchanged.
fn strip_number(title: &str) -> &str {
    let digits = title.len() - title.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    if digits == 0 {
        return title;
    }
    match title[digits..].strip_prefix('.') {
        Some(rest) if rest.is_empty() || rest.starts_with(char::is_whitespace) => rest.trim(),
        _ => title,
    }
}

/// The value after `key` (lowercase, with its `:`), matched case-insensitively.
fn strip_key<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    let head = line.get(..key.len())?;
    head.eq_ignore_ascii_case(key).then(|| &line[key.len()..])
}

fn is_status_heading(line: &str) -> bool {
    line.trim_end().strip_prefix("## ").is_some_and(|h| {
        h.trim()
            .trim_end_matches('#')
            .trim()
            .eq_ignore_ascii_case("status")
    })
}

/// A `#` or `##` heading: it ends the `## Status` section (a `###` inside it does not).
fn is_section_heading(line: &str) -> bool {
    let hashes = line.len() - line.trim_start_matches('#').len();
    (hashes == 1 || hashes == 2) && line[hashes..].starts_with([' ', '\n', '\r'])
}

/// `Supersedes [..](..)` / `Superseded by [..](..)`, case-insensitive. `adr new -s` of adr-tools
/// writes them as `Supercedes` / `Superceded by`: both spellings are understood.
fn relation(line: &str) -> Option<Relation> {
    if !line.contains("](") {
        return None;
    }
    let lower = line.to_ascii_lowercase().replace("supercede", "supersede");
    if lower.starts_with("superseded by ") {
        Some(Relation::SupersededBy)
    } else if lower.starts_with("supersedes ") {
        Some(Relation::Supersedes)
    } else {
        None
    }
}

/// `Amends [1. A](0001-a.md)`: a line of the `## Status` section made by `adr link`.
fn is_link_line(line: &str) -> bool {
    let Some(open) = line.find('[') else {
        return false;
    };
    open > 0 && line.contains("](") && line[..open].chars().all(|c| c.is_alphabetic() || c == ' ')
}

/// The file stems of the Markdown links of a line: `[2. B](0002-b.md#x)` → `0002-b`.
fn link_targets(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = line;
    while let Some(start) = rest.find("](") {
        rest = &rest[start + 2..];
        let Some(end) = rest.find(')') else { break };
        let target = rest[..end].trim();
        let target = target.split('#').next().unwrap_or_default();
        let name = target.rsplit('/').next().unwrap_or_default();
        let stem = name
            .strip_suffix(".md")
            .or_else(|| name.strip_suffix(".MD"))
            .unwrap_or(name);
        if !stem.is_empty() && !out.iter().any(|s| s == stem) {
            out.push(stem.to_string());
        }
        rest = &rest[end + 1..];
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const ADR: &str = "# 2. Use Postgres\n\nDate: 2020-01-05\n\n## Status\n\nAccepted\n\nSupersedes [1. Use MySQL](0001-use-mysql.md)\n\n## Context\n\nText.\n\n## Decision\n\nPostgres.\n";

    #[test]
    fn splits_title_date_status_and_body() {
        let adr = parse_adr_tools_adr(ADR);
        assert_eq!(adr.title.as_deref(), Some("Use Postgres"));
        assert_eq!(adr.date(), NaiveDate::from_ymd_opt(2020, 1, 5));
        assert_eq!(adr.status_text(), Some("Accepted"));
        assert_eq!(
            adr.links,
            [(Relation::Supersedes, "0001-use-mysql".to_string())]
        );
        assert_eq!(
            adr.body_rest,
            "## Context\n\nText.\n\n## Decision\n\nPostgres.\n"
        );
    }

    #[test]
    fn title_without_number_and_odd_numbers() {
        let title = |src: &str| parse_adr_tools_adr(src).title;
        assert_eq!(title("# 12. Use X\n").as_deref(), Some("Use X"));
        assert_eq!(title("# 0007. Use X\n").as_deref(), Some("Use X"));
        assert_eq!(title("# Use X\n").as_deref(), Some("Use X"));
        assert_eq!(
            title("# 2.5 billion rows\n").as_deref(),
            Some("2.5 billion rows")
        );
        assert_eq!(title("Text\n"), None);
    }

    #[test]
    fn status_variants() {
        assert_eq!(parse_status("Accepted"), Some(Status::Accepted));
        assert_eq!(parse_status("PROPOSED"), Some(Status::Proposed));
        assert_eq!(parse_status("Status: Accepted"), Some(Status::Accepted));
        assert_eq!(parse_status("Rejected."), Some(Status::Rejected));
        assert_eq!(
            parse_status("Deprecated on 2021-01-01"),
            Some(Status::Deprecated)
        );
        assert_eq!(parse_status("draft"), Some(Status::Draft));
        assert_eq!(parse_status("Superceded"), Some(Status::Superseded));
        assert_eq!(parse_status("In discussion"), None);
        assert_eq!(parse_status(""), None);
    }

    #[test]
    fn several_superseded_by_links() {
        let adr = parse_adr_tools_adr(
            "# 1. A\n\nDate: 2020-01-01\n\n## Status\n\nSuperseded by [2. B](0002-b.md)\n\nSuperseded by [3. C](./0003-c.md), [4. D](0004-d.md#context)\n\n## Context\n\nX\n",
        );
        let targets: Vec<_> = adr.links.iter().map(|(_, t)| t.as_str()).collect();
        assert!(adr.links.iter().all(|(r, _)| *r == Relation::SupersededBy));
        assert_eq!(targets, ["0002-b", "0003-c", "0004-d"]);
        assert_eq!(adr.status_text(), None);
        assert_eq!(adr.body_rest, "## Context\n\nX\n");
    }

    #[test]
    fn supercede_spelling_of_adr_tools() {
        let old = parse_adr_tools_adr(
            "# 8. A\n\nDate: 2017-02-21\n\n## Status\n\nSuperceded by [10. B](0010-b.md)\n\n## Context\n\nX\n",
        );
        assert_eq!(old.links, [(Relation::SupersededBy, "0010-b".to_string())]);
        assert_eq!(old.body_rest, "## Context\n\nX\n");
        let new = parse_adr_tools_adr(
            "# 10. B\n\nDate: 2026-12-06\n\n## Status\n\nAccepted\n\nSupercedes [8. A](0008-a.md)\n\n## Context\n\nX\n",
        );
        assert_eq!(new.links, [(Relation::Supersedes, "0008-a".to_string())]);
        assert_eq!(new.status_text(), Some("Accepted"));
    }

    #[test]
    fn other_links_stay_in_the_body() {
        let adr = parse_adr_tools_adr(
            "# 3. C\n\nDate: 2020-01-03\n\n## Status\n\nAccepted\n\nAmends [1. A](0001-a.md)\n\n## Context\n\nX\n",
        );
        assert_eq!(adr.status_text(), Some("Accepted"));
        assert!(adr.links.is_empty());
        assert_eq!(
            adr.body_rest,
            "Amends [1. A](0001-a.md)\n\n## Context\n\nX\n"
        );
    }

    #[test]
    fn missing_date_and_status() {
        let adr = parse_adr_tools_adr("# 1. A\n\n## Context\n\nDate: not this one\n");
        assert_eq!(adr.date, None);
        assert_eq!(adr.status_text(), None);
        assert_eq!(adr.body_rest, "## Context\n\nDate: not this one\n");

        let bad = parse_adr_tools_adr("# 1. A\n\ndate: 12/02/2016\n");
        assert_eq!(bad.date.as_deref(), Some("12/02/2016"));
        assert_eq!(bad.date(), None);
    }

    #[test]
    fn body_rest_is_byte_for_byte() {
        let rest = "## Context\r\n\r\n  indented *text*\r\n\r\n### Sub\r\n\r\nend";
        let src = format!("\u{feff}\n# 1. A\r\n\r\nDate: 2020-01-01\r\n\r\n## Status\r\n\r\nProposed\r\n\r\n{rest}");
        let adr = parse_adr_tools_adr(&src);
        assert_eq!(adr.status_text(), Some("Proposed"));
        assert_eq!(adr.body_rest, rest);
    }

    fn renames() -> BTreeMap<String, String> {
        [("0001-a", "20160212-a"), ("0002-b", "20160213-b")]
            .into_iter()
            .map(|(a, b)| (a.to_string(), b.to_string()))
            .collect()
    }

    #[test]
    fn rewrites_links_to_renamed_adrs() {
        let body = "Amends [2. B](0002-b.md)\n\n## Context\n\nsee [ADR 1](0001-a.md), [B](./0002-b.md#context),\n\
                    ![d](0001-a.md?x) and [the first][1].\n\n[1]: 0001-a.md \"A\"\n";
        let (new, count) = rewrite_links(body, &renames());
        assert_eq!(
            new,
            "Amends [2. B](20160213-b.md)\n\n## Context\n\nsee [ADR 1](20160212-a.md), [B](./20160213-b.md#context),\n\
             ![d](20160212-a.md?x) and [the first][1].\n\n[1]: 20160212-a.md \"A\"\n"
        );
        assert_eq!(count, 5);
    }

    #[test]
    fn other_links_are_left_alone() {
        let body = "[w](https://github.com/x/0001-a.md) [r](../README.md) [d](../adr/0001-a.md)\n\
                    [n](0003-c.md) [abs](/0001-a.md) [top](#context) `[code](0001-a.md)`\n\n\
                    ```\n[block](0001-a.md)\n```\n";
        assert_eq!(rewrite_links(body, &renames()), (body.to_string(), 0));
    }

    #[test]
    fn no_git_no_commit_date() {
        let tmp = tempfile::TempDir::new().unwrap();
        std::fs::write(tmp.path().join("0001-a.md"), "# 1. A\n").unwrap();
        assert_eq!(first_commit_date(tmp.path(), Path::new("0001-a.md")), None);
    }

    #[test]
    fn file_numbers_and_adr_dir() {
        assert_eq!(split_number("0001-use-x"), Some((1, "use-x")));
        assert_eq!(split_number("42-use-x"), Some((42, "use-x")));
        assert_eq!(split_number("use-x"), None);
        assert_eq!(split_number("0001-"), None);
        assert_eq!(
            parse_adr_dir("./architecture/decisions/\n"),
            Some("architecture/decisions".into())
        );
        assert_eq!(parse_adr_dir("\n"), None);
    }
}
