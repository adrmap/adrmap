//! Targeted edits of one frontmatter field that leave every other byte of the file alone.
//!
//! Re-serializing the whole frontmatter would lose comments, key order and formatting, so
//! `status` and `supersedes` are changed by rewriting their own line(s) only. Each edit is
//! checked by parsing the YAML again; a layout we cannot edit safely is an error, never a
//! silent reformat.

use anyhow::{bail, Result};
use serde_yaml_ng::{Mapping, Value};

use crate::adr::Status;

/// Sets `status:`; a trailing comment on that line is kept.
pub fn set_status(src: &str, status: Status) -> Result<String> {
    let fm = Frontmatter::parse(src)?;
    let out = match fm.find("status") {
        Some(i) => {
            let (_, comment) = split_comment(fm.value_of(i, "status"));
            fm.replace(i, &format!("status: {status}{comment}"))
        }
        None => fm.insert(&format!("status: {status}")),
    };
    let check = yaml(&out)?;
    if check.get("status").and_then(Value::as_str) != Some(status.as_str()) {
        bail!("could not update `status` without breaking the frontmatter, edit it by hand");
    }
    Ok(out)
}

/// Appends `id` to `supersedes:`, keeping its style: a flow list (`[a, b]`) stays a flow list,
/// a block list (`- a`) gets a new `- id` line with the same indentation. No-op when `id`
/// is already listed.
pub fn add_supersedes(src: &str, id: &str) -> Result<String> {
    if supersedes(&yaml(src)?).iter().any(|s| s == id) {
        return Ok(src.to_string());
    }
    let fm = Frontmatter::parse(src)?;
    let out = match fm.find("supersedes") {
        None => fm.insert(&format!("supersedes: [{id}]")),
        Some(i) => {
            let (value, comment) = split_comment(fm.value_of(i, "supersedes"));
            if let Some(inner) = value.strip_prefix('[').and_then(|v| v.strip_suffix(']')) {
                let inner = inner.trim();
                let list = if inner.is_empty() {
                    id.to_string()
                } else {
                    format!("{inner}, {id}")
                };
                fm.replace(i, &format!("supersedes: [{list}]{comment}"))
            } else if value.is_empty() || value == "~" || value == "null" {
                let items = fm.lines[i + 1..fm.close]
                    .iter()
                    .take_while(|l| l.trim_start().starts_with('-'))
                    .count();
                if value.is_empty() && items > 0 {
                    let last = fm.lines[i + items];
                    let indent = &last[..last.len() - last.trim_start().len()];
                    fm.insert_at(i + items + 1, &format!("{indent}- {id}"))
                } else {
                    fm.replace(i, &format!("supersedes: [{id}]{comment}"))
                }
            } else {
                bail!("cannot add to `supersedes: {value}` automatically, edit it by hand");
            }
        }
    };
    if !supersedes(&yaml(&out)?).iter().any(|s| s == id) {
        bail!("could not update `supersedes` without breaking the frontmatter, edit it by hand");
    }
    Ok(out)
}

/// The lines of a file, with the index of the closing `---` of its frontmatter.
struct Frontmatter<'a> {
    /// With their line endings; the first one may start with a BOM.
    lines: Vec<&'a str>,
    close: usize,
}

impl<'a> Frontmatter<'a> {
    fn parse(src: &'a str) -> Result<Frontmatter<'a>> {
        let lines: Vec<&str> = src.split_inclusive('\n').collect();
        let opens = lines
            .first()
            .is_some_and(|l| l.trim_start_matches('\u{feff}').trim_end() == "---");
        let close = lines.iter().skip(1).position(|l| l.trim_end() == "---");
        match close {
            Some(close) if opens => Ok(Frontmatter {
                lines,
                close: close + 1,
            }),
            _ => bail!("missing frontmatter"),
        }
    }

    /// The line of a top-level `key:`.
    fn find(&self, key: &str) -> Option<usize> {
        (1..self.close).find(|&i| {
            self.lines[i]
                .strip_prefix(key)
                .is_some_and(|rest| rest.trim_start_matches([' ', '\t']).starts_with(':'))
        })
    }

    /// What follows `key:` on line `i`, without the line ending.
    fn value_of(&self, i: usize, key: &str) -> &'a str {
        let rest = &self.lines[i][key.len()..];
        let rest = rest.trim_start_matches([' ', '\t']);
        rest[1..].trim_end_matches(['\r', '\n'])
    }

    /// The line ending of the file: that of the opening `---`.
    fn eol(&self) -> &'static str {
        if self.lines[0].ends_with("\r\n") {
            "\r\n"
        } else {
            "\n"
        }
    }

    fn replace(&self, i: usize, line: &str) -> String {
        let mut lines: Vec<String> = self.lines.iter().map(|l| l.to_string()).collect();
        let eol = if self.lines[i].ends_with("\r\n") {
            "\r\n"
        } else {
            "\n"
        };
        lines[i] = format!("{line}{eol}");
        lines.concat()
    }

    fn insert_at(&self, i: usize, line: &str) -> String {
        let mut lines: Vec<String> = self.lines.iter().map(|l| l.to_string()).collect();
        lines.insert(i, format!("{line}{}", self.eol()));
        lines.concat()
    }

    /// Adds a line at the end of the frontmatter.
    fn insert(&self, line: &str) -> String {
        self.insert_at(self.close, line)
    }
}

/// Splits ` value   # comment` into `value` and `   # comment` (the gap is kept, so aligned
/// comments stay aligned). A `#` inside quotes is not a comment.
fn split_comment(rest: &str) -> (&str, &str) {
    let mut quote = None;
    let mut prev_blank = true;
    for (pos, c) in rest.char_indices() {
        match (quote, c) {
            (None, '"' | '\'') => quote = Some(c),
            (Some(q), c) if c == q => quote = None,
            (None, '#') if prev_blank => {
                let end = rest[..pos].trim_end().len();
                return (rest[..end].trim(), &rest[end..]);
            }
            _ => {}
        }
        prev_blank = c == ' ' || c == '\t';
    }
    (rest.trim(), "")
}

fn yaml(src: &str) -> Result<Mapping> {
    let fm = Frontmatter::parse(src)?;
    let text: String = fm.lines[1..fm.close].concat();
    match serde_yaml_ng::from_str::<Value>(&text)? {
        Value::Mapping(map) => Ok(map),
        Value::Null => Ok(Mapping::new()),
        _ => bail!("frontmatter must be a YAML mapping"),
    }
}

fn supersedes(map: &Mapping) -> Vec<String> {
    match map.get("supersedes") {
        Some(Value::Sequence(items)) => items
            .iter()
            .filter_map(|v| v.as_str().map(str::to_string))
            .collect(),
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ADR: &str = "---\n\
        title: Use Postgres   # the short name\n\
        status: proposed      # set by adrmap status\n\
        date: 2026-12-01\n\
        tags: [db]\n\
        supersedes: []\n\
        ---\n\
        \n\
        ## Context\n\
        \n\
        status: this line is in the body\n";

    #[test]
    fn set_status_changes_only_the_status_line() {
        let out = set_status(ADR, Status::Accepted).unwrap();
        assert_eq!(
            out,
            ADR.replace(
                "status: proposed      # set by adrmap status",
                "status: accepted      # set by adrmap status"
            )
        );
    }

    #[test]
    fn set_status_keeps_crlf_and_bom() {
        let src = "\u{feff}---\r\ntitle: X\r\nstatus: draft\r\ndate: 2026-12-01\r\n---\r\nBody\r\n";
        let out = set_status(src, Status::Rejected).unwrap();
        assert_eq!(out, src.replace("status: draft", "status: rejected"));
    }

    #[test]
    fn set_status_replaces_a_quoted_value() {
        let out = set_status("---\nstatus: \"draft\"\n---\n", Status::Accepted).unwrap();
        assert_eq!(out, "---\nstatus: accepted\n---\n");
    }

    #[test]
    fn set_status_adds_a_missing_line() {
        let out = set_status("---\ntitle: X\n---\nBody\n", Status::Draft).unwrap();
        assert_eq!(out, "---\ntitle: X\nstatus: draft\n---\nBody\n");
    }

    #[test]
    fn add_supersedes_to_an_empty_flow_list() {
        let out = add_supersedes(ADR, "20261101-use-mysql").unwrap();
        assert_eq!(
            out,
            ADR.replace("supersedes: []", "supersedes: [20261101-use-mysql]")
        );
    }

    #[test]
    fn add_supersedes_appends_to_a_flow_list_and_keeps_the_comment() {
        let src = "---\nsupersedes: [a, \"b\"]  # older ones\ntitle: X\n---\n";
        assert_eq!(
            add_supersedes(src, "c").unwrap(),
            "---\nsupersedes: [a, \"b\", c]  # older ones\ntitle: X\n---\n"
        );
    }

    #[test]
    fn add_supersedes_appends_to_a_block_list() {
        let src = "---\nsupersedes:\n  - a\n  - b\ntitle: X\n---\n";
        assert_eq!(
            add_supersedes(src, "c").unwrap(),
            "---\nsupersedes:\n  - a\n  - b\n  - c\ntitle: X\n---\n"
        );
        let src = "---\nsupersedes:\n- a\n---\n";
        assert_eq!(
            add_supersedes(src, "c").unwrap(),
            "---\nsupersedes:\n- a\n- c\n---\n"
        );
    }

    #[test]
    fn add_supersedes_to_a_null_or_missing_field() {
        assert_eq!(
            add_supersedes("---\nsupersedes:\ntitle: X\n---\n", "a").unwrap(),
            "---\nsupersedes: [a]\ntitle: X\n---\n"
        );
        assert_eq!(
            add_supersedes("---\nsupersedes: ~\n---\n", "a").unwrap(),
            "---\nsupersedes: [a]\n---\n"
        );
        assert_eq!(
            add_supersedes("---\ntitle: X\n---\nBody\n", "a").unwrap(),
            "---\ntitle: X\nsupersedes: [a]\n---\nBody\n"
        );
    }

    #[test]
    fn add_supersedes_twice_does_not_duplicate() {
        let once = add_supersedes(ADR, "a").unwrap();
        assert_eq!(add_supersedes(&once, "a").unwrap(), once);
    }

    #[test]
    fn add_supersedes_refuses_a_layout_it_cannot_edit() {
        let src = "---\nsupersedes: [a,\n  b]\n---\n";
        assert!(add_supersedes(src, "c").is_err());
    }

    #[test]
    fn split_comment_cases() {
        assert_eq!(split_comment(" accepted"), ("accepted", ""));
        assert_eq!(split_comment(" accepted   # x"), ("accepted", "   # x"));
        assert_eq!(split_comment(" [\"a#b\"] # x"), ("[\"a#b\"]", " # x"));
        assert_eq!(split_comment(" a#b"), ("a#b", ""));
        assert_eq!(split_comment(""), ("", ""));
    }
}
