//! The ADR model: a Markdown file with a YAML frontmatter.

use std::fmt;
use std::path::{Path, PathBuf};
use std::str::FromStr;

use anyhow::{anyhow, Result};
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use serde_yaml_ng::{Mapping, Value};

use crate::validate::Diagnostic;

/// The fixed lifecycle of an ADR.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Draft,
    Proposed,
    Accepted,
    Rejected,
    Deprecated,
    Superseded,
}

impl Status {
    pub const ALL: [Status; 6] = [
        Status::Draft,
        Status::Proposed,
        Status::Accepted,
        Status::Rejected,
        Status::Deprecated,
        Status::Superseded,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Status::Draft => "draft",
            Status::Proposed => "proposed",
            Status::Accepted => "accepted",
            Status::Rejected => "rejected",
            Status::Deprecated => "deprecated",
            Status::Superseded => "superseded",
        }
    }
}

impl fmt::Display for Status {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for Status {
    type Err = anyhow::Error;

    fn from_str(s: &str) -> Result<Status> {
        Status::ALL
            .into_iter()
            .find(|status| status.as_str() == s)
            .ok_or_else(|| {
                let allowed: Vec<&str> = Status::ALL.iter().map(|s| s.as_str()).collect();
                anyhow!("unknown status `{s}`, allowed: {}", allowed.join(", "))
            })
    }
}

/// One Architecture Decision Record.
#[derive(Debug, Clone, Serialize)]
pub struct Adr {
    /// The file name without extension, e.g. `20261201-use-postgres`. Unique within a package;
    /// [`Adr::key`] is unique in the project.
    pub id: String,
    /// The package of a monorepo the ADR belongs to (`packages/backend/docs/adr` → `backend`);
    /// `None` for a global ADR. Set when the project is loaded, not by [`Adr::parse`].
    pub package: Option<String>,
    #[serde(skip)]
    pub path: PathBuf,
    pub title: String,
    pub status: Status,
    pub date: NaiveDate,
    pub tags: Vec<String>,
    pub deciders: Vec<String>,
    pub supersedes: Vec<String>,
    /// The Markdown body below the frontmatter.
    pub body: String,
}

/// What identifies an ADR in a project: its package (`None`: global) and its file stem. Shown as
/// `package/stem`, or just `stem` for a global ADR, the form `supersedes` and the CLI accept.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct AdrKey {
    pub package: Option<String>,
    pub stem: String,
}

impl AdrKey {
    /// `backend/20261101-use-mysql` → package `backend`; `20261101-use-mysql` → no package.
    pub fn parse(reference: &str) -> AdrKey {
        match reference.split_once('/') {
            Some((package, stem)) => AdrKey {
                package: Some(package.to_string()),
                stem: stem.to_string(),
            },
            None => AdrKey {
                package: None,
                stem: reference.to_string(),
            },
        }
    }

    /// The ADR a `supersedes` entry of an ADR in package `from` means. `package/stem` is explicit;
    /// a plain `stem` is the ADR of the same package when there is one, otherwise the global one.
    pub fn resolve_from(
        from: Option<&str>,
        reference: &str,
        exists: impl Fn(&AdrKey) -> bool,
    ) -> AdrKey {
        let key = AdrKey::parse(reference.trim());
        if key.package.is_some() {
            return key;
        }
        let local = AdrKey {
            package: from.map(str::to_string),
            stem: key.stem.clone(),
        };
        if from.is_some() && exists(&local) {
            local
        } else {
            key
        }
    }

    /// How an ADR in package `from` refers to this one in `supersedes`: the plain stem within the
    /// same package and for a global ADR, `package/stem` across packages.
    pub fn reference_from(&self, from: Option<&str>) -> String {
        match &self.package {
            Some(package) if from != Some(package.as_str()) => self.to_string(),
            _ => self.stem.clone(),
        }
    }
}

impl fmt::Display for AdrKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.package {
            Some(package) => write!(f, "{package}/{}", self.stem),
            None => f.write_str(&self.stem),
        }
    }
}

/// The YAML keys whose value is a list of strings.
const LIST_FIELDS: [&str; 3] = ["tags", "deciders", "supersedes"];

impl Adr {
    /// The key of the ADR in the project: package and id.
    pub fn key(&self) -> AdrKey {
        AdrKey {
            package: self.package.clone(),
            stem: self.id.clone(),
        }
    }

    /// The ADRs of `supersedes`, resolved from this ADR's package (see [`AdrKey::resolve_from`]);
    /// `exists` tells which ADRs there are.
    pub fn supersedes_keys(&self, exists: impl Fn(&AdrKey) -> bool) -> Vec<AdrKey> {
        self.supersedes
            .iter()
            .map(|s| AdrKey::resolve_from(self.package.as_deref(), s, &exists))
            .collect()
    }

    /// Parses the content of an ADR file. `path` gives the ADR its id (the file
    /// stem). On failure returns every problem found in the file, not just the first.
    pub fn parse(path: &Path, src: &str) -> Result<Adr, Vec<Diagnostic>> {
        let error = |line, message: String| vec![Diagnostic::error(path, line, message)];
        let Some(id) = path.file_stem().and_then(|s| s.to_str()) else {
            return Err(error(None, "invalid file name".into()));
        };
        let Some((yaml, body)) = split_frontmatter(src) else {
            return Err(error(
                Some(1),
                "missing frontmatter (the file must start with a `---` line, and the frontmatter must end with another `---` line)".into(),
            ));
        };
        let fm = match serde_yaml_ng::from_str::<Value>(yaml) {
            Ok(Value::Mapping(map)) => map,
            Ok(Value::Null) => Mapping::new(),
            Ok(_) => return Err(error(Some(2), "frontmatter must be a YAML mapping".into())),
            Err(err) => {
                // The YAML starts on line 2, after the opening `---`.
                let line = err.location().map(|l| l.line() + 1);
                return Err(error(line, format!("invalid YAML: {}", yaml_message(&err))));
            }
        };

        let mut errors = Vec::new();
        // A field's error points at its `key:` line; a missing field at line 1 (the `---`).
        let mut fail = |key: &str, message: String| {
            let line = crate::frontmatter::key_line(src, key).unwrap_or(1);
            errors.push(Diagnostic::error(path, Some(line), message))
        };
        let field = |key: &str| fm.get(key).filter(|v| !v.is_null());

        let title = match field("title") {
            None => {
                fail("title", "missing required field `title`".into());
                None
            }
            Some(Value::String(s)) if !s.trim().is_empty() => Some(s.clone()),
            Some(_) => {
                fail("title", "`title` must be a non-empty string".into());
                None
            }
        };
        let status = match field("status") {
            None => {
                fail("status", "missing required field `status`".into());
                None
            }
            Some(value) => {
                let status = value.as_str().and_then(|s| s.parse::<Status>().ok());
                if status.is_none() {
                    fail(
                        "status",
                        format!(
                            "unknown status {} (expected one of: {})",
                            yaml_inline(value),
                            Status::ALL.map(Status::as_str).join(", ")
                        ),
                    );
                }
                status
            }
        };
        let date = match field("date") {
            None => {
                fail("date", "missing required field `date`".into());
                None
            }
            Some(value) => {
                let date = value
                    .as_str()
                    .and_then(|s| NaiveDate::parse_from_str(s, "%Y-%m-%d").ok());
                if date.is_none() {
                    fail(
                        "date",
                        format!("invalid date {} (expected YYYY-MM-DD)", yaml_inline(value)),
                    );
                }
                date
            }
        };
        let [tags, deciders, supersedes] = LIST_FIELDS.map(|key| match field(key) {
            None => Vec::new(),
            Some(Value::Sequence(items)) if items.iter().all(Value::is_string) => items
                .iter()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect(),
            Some(_) => {
                fail(key, format!("`{key}` must be a list of strings"));
                Vec::new()
            }
        });

        let (Some(title), Some(status), Some(date)) = (title, status, date) else {
            return Err(errors);
        };
        if !errors.is_empty() {
            return Err(errors);
        }
        Ok(Adr {
            id: id.to_string(),
            package: None,
            path: path.to_path_buf(),
            title,
            status,
            date,
            tags,
            deciders,
            supersedes,
            body: body.trim_start_matches(['\r', '\n']).to_string(),
        })
    }

    /// The file content: the YAML frontmatter, an empty line, then the body.
    /// [`Adr::parse`] reads it back to the same ADR.
    pub fn to_markdown(&self) -> String {
        let mut out = String::from("---\n");
        out.push_str(&format!("title: {}\n", yaml_scalar(&self.title)));
        out.push_str(&format!("status: {}\n", self.status));
        out.push_str(&format!("date: {}\n", self.date.format("%Y-%m-%d")));
        for (key, values) in [
            ("tags", &self.tags),
            ("deciders", &self.deciders),
            ("supersedes", &self.supersedes),
        ] {
            let items: Vec<String> = values.iter().map(|v| yaml_flow_scalar(v)).collect();
            out.push_str(&format!("{key}: [{}]\n", items.join(", ")));
        }
        out.push_str("---\n\n");
        out.push_str(&self.body);
        out
    }
}

/// A string as a YAML scalar on one line: plain when that is safe, otherwise double-quoted.
fn yaml_scalar(s: &str) -> String {
    let plain = serde_yaml_ng::to_string(s).unwrap_or_default();
    let plain = plain.strip_suffix('\n').unwrap_or(&plain);
    if plain.contains('\n') {
        double_quoted(s)
    } else {
        plain.to_string()
    }
}

/// Like [`yaml_scalar`], but also safe inside a flow sequence (`[a, b]`).
fn yaml_flow_scalar(s: &str) -> String {
    let scalar = yaml_scalar(s);
    if scalar.contains([',', '[', ']', '{', '}', '#']) && !scalar.starts_with(['"', '\'']) {
        double_quoted(s)
    } else {
        scalar
    }
}

fn double_quoted(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// The YAML error message without the trailing "at line X column Y".
fn yaml_message(err: &serde_yaml_ng::Error) -> String {
    let msg = err.to_string();
    match msg.find(" at line ") {
        Some(pos) => msg[..pos].to_string(),
        None => msg,
    }
}

/// A YAML value on one line, strings in double quotes: `"foo"`, `42`, `[a, b]`.
fn yaml_inline(value: &Value) -> String {
    match value {
        Value::String(s) => format!("{s:?}"),
        other => serde_yaml_ng::to_string(other)
            .unwrap_or_default()
            .trim()
            .replace('\n', " "),
    }
}

/// Splits `---\n<yaml>---\n<body>` into the YAML and the body. Handles CRLF and a BOM.
pub(crate) fn split_frontmatter(src: &str) -> Option<(&str, &str)> {
    let src = src.strip_prefix('\u{feff}').unwrap_or(src);
    let mut lines = src.split_inclusive('\n');
    let first = lines.next()?;
    if first.trim_end() != "---" {
        return None;
    }
    let start = first.len();
    let mut pos = start;
    for line in lines {
        if line.trim_end() == "---" {
            return Some((&src[start..pos], &src[pos + line.len()..]));
        }
        pos += line.len();
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(src: &str) -> Result<Adr, Vec<Diagnostic>> {
        Adr::parse(Path::new("docs/adr/20261201-use-postgres.md"), src)
    }

    /// The diagnostics of an invalid ADR, as `path[:line]: message` lines.
    fn errors(src: &str) -> Vec<String> {
        parse(src)
            .unwrap_err()
            .iter()
            .map(|d| {
                assert!(d.is_error());
                d.to_string()
            })
            .collect()
    }

    #[test]
    fn parses_valid_frontmatter() {
        let adr = parse(
            "---\n\
             title: Use Postgres\n\
             status: accepted\n\
             date: 2026-12-01\n\
             tags: [db, storage]\n\
             deciders: [Alice, Bob]\n\
             supersedes: [20261101-use-mysql]\n\
             ---\n\
             \n\
             ## Context\n\
             \n\
             We need a database.\n",
        )
        .unwrap();
        assert_eq!(adr.id, "20261201-use-postgres");
        assert_eq!(adr.title, "Use Postgres");
        assert_eq!(adr.status, Status::Accepted);
        assert_eq!(adr.date, NaiveDate::from_ymd_opt(2026, 12, 1).unwrap());
        assert_eq!(adr.tags, ["db", "storage"]);
        assert_eq!(adr.deciders, ["Alice", "Bob"]);
        assert_eq!(adr.supersedes, ["20261101-use-mysql"]);
        assert_eq!(adr.body, "## Context\n\nWe need a database.\n");
    }

    #[test]
    fn missing_optional_fields_default_to_empty() {
        let adr = parse("---\ntitle: Use Postgres\nstatus: draft\ndate: 2026-12-01\n---\nBody\n")
            .unwrap();
        assert_eq!(adr.status, Status::Draft);
        assert!(adr.tags.is_empty());
        assert!(adr.deciders.is_empty());
        assert!(adr.supersedes.is_empty());
        assert_eq!(adr.body, "Body\n");
    }

    #[test]
    fn handles_crlf_line_endings() {
        let adr = parse(
            "---\r\ntitle: Use Postgres\r\nstatus: proposed\r\ndate: 2026-12-01\r\n---\r\nBody\r\n",
        )
        .unwrap();
        assert_eq!(adr.title, "Use Postgres");
        assert_eq!(adr.body, "Body\r\n");
    }

    #[test]
    fn unknown_status_lists_the_allowed_ones() {
        assert_eq!(
            errors("---\ntitle: X\nstatus: foo\ndate: 2026-12-01\n---\n"),
            ["docs/adr/20261201-use-postgres.md:3: unknown status \"foo\" (expected one of: draft, proposed, accepted, rejected, deprecated, superseded)"]
        );
    }

    #[test]
    fn missing_frontmatter_is_an_error() {
        let errs = errors("# Use Postgres\n");
        assert_eq!(errs.len(), 1);
        assert!(
            errs[0].starts_with("docs/adr/20261201-use-postgres.md:1: missing frontmatter"),
            "{errs:?}"
        );
    }

    #[test]
    fn unterminated_frontmatter_is_an_error() {
        let errs = errors("---\ntitle: X\nstatus: draft\ndate: 2026-12-01\n");
        assert!(errs[0].contains("missing frontmatter"), "{errs:?}");
    }

    #[test]
    fn yaml_syntax_error_has_the_file_line() {
        // Line 3 of the file is the broken one (line 1 is `---`).
        let errs = errors("---\ntitle: X\nstatus: [draft\ndate: 2026-12-01\n---\n");
        assert_eq!(errs.len(), 1);
        assert!(
            errs[0].starts_with("docs/adr/20261201-use-postgres.md:"),
            "{errs:?}"
        );
        assert!(errs[0].contains("invalid YAML"), "{errs:?}");
        let line: usize = errs[0].split(':').nth(1).unwrap().parse().unwrap();
        assert!((3..=5).contains(&line), "{errs:?}");
    }

    #[test]
    fn yaml_syntax_error_line_is_offset_by_the_opening_fence() {
        let errs = errors("---\ntitle: X\nstatus: draft\n  date: x: y\n---\n");
        assert!(errs[0].contains(":4: invalid YAML"), "{errs:?}");
    }

    #[test]
    fn every_missing_required_field_is_reported() {
        assert_eq!(
            errors("---\nstatus: draft\n---\n"),
            [
                "docs/adr/20261201-use-postgres.md:1: missing required field `title`",
                "docs/adr/20261201-use-postgres.md:1: missing required field `date`",
            ]
        );
        assert_eq!(errors("---\n---\n").len(), 3);
    }

    #[test]
    fn empty_title_is_an_error() {
        let errs = errors("---\ntitle: \" \"\nstatus: draft\ndate: 2026-12-01\n---\n");
        assert!(
            errs[0].ends_with(":2: `title` must be a non-empty string"),
            "{errs:?}"
        );
    }

    #[test]
    fn invalid_date_is_an_error() {
        assert_eq!(
            errors("---\ntitle: X\nstatus: draft\ndate: 2026-13-01\n---\n"),
            ["docs/adr/20261201-use-postgres.md:4: invalid date \"2026-13-01\" (expected YYYY-MM-DD)"]
        );
    }

    #[test]
    fn lists_must_hold_strings() {
        let errs = errors("---\ntitle: X\nstatus: draft\ndate: 2026-12-01\ntags: db\n---\n");
        assert!(
            errs[0].ends_with(":5: `tags` must be a list of strings"),
            "{errs:?}"
        );
    }

    #[test]
    fn status_names_round_trip() {
        for status in Status::ALL {
            assert_eq!(status.as_str().parse::<Status>().unwrap(), status);
        }
        assert!("Accepted".parse::<Status>().is_err());
    }

    #[test]
    fn adr_key_parse_and_display() {
        let key = AdrKey::parse("backend/20261101-use-mysql");
        assert_eq!(key.package.as_deref(), Some("backend"));
        assert_eq!(key.stem, "20261101-use-mysql");
        assert_eq!(key.to_string(), "backend/20261101-use-mysql");
        let global = AdrKey::parse("20261101-use-mysql");
        assert_eq!(global.package, None);
        assert_eq!(global.to_string(), "20261101-use-mysql");
    }

    #[test]
    fn adr_key_resolve_from_and_reference_from() {
        let known = [
            AdrKey::parse("backend/a"),
            AdrKey::parse("a"),
            AdrKey::parse("b"),
        ];
        let exists = |k: &AdrKey| known.contains(k);
        // A plain stem means the same package first, then the global ADR.
        assert_eq!(
            AdrKey::resolve_from(Some("backend"), "a", exists).to_string(),
            "backend/a"
        );
        assert_eq!(
            AdrKey::resolve_from(Some("backend"), "b", exists).to_string(),
            "b"
        );
        assert_eq!(AdrKey::resolve_from(None, "a", exists).to_string(), "a");
        assert_eq!(
            AdrKey::resolve_from(Some("frontend"), "backend/a", exists).to_string(),
            "backend/a"
        );
        let backend_a = AdrKey::parse("backend/a");
        assert_eq!(backend_a.reference_from(Some("backend")), "a");
        assert_eq!(backend_a.reference_from(Some("frontend")), "backend/a");
        assert_eq!(backend_a.reference_from(None), "backend/a");
        assert_eq!(AdrKey::parse("b").reference_from(Some("frontend")), "b");
    }

    #[test]
    fn status_from_str() {
        for status in Status::ALL {
            assert_eq!(status.as_str().parse::<Status>().unwrap(), status);
        }
        let err = "foo".parse::<Status>().unwrap_err().to_string();
        assert_eq!(
            err,
            "unknown status `foo`, allowed: draft, proposed, accepted, rejected, deprecated, superseded"
        );
    }

    fn sample(title: &str, tags: &[&str]) -> Adr {
        Adr {
            id: "20261201-use-postgres".to_string(),
            package: None,
            path: PathBuf::from("docs/adr/20261201-use-postgres.md"),
            title: title.to_string(),
            status: Status::Proposed,
            date: NaiveDate::from_ymd_opt(2026, 12, 1).unwrap(),
            tags: tags.iter().map(|t| t.to_string()).collect(),
            deciders: vec!["Alice".to_string(), "Bob Smith".to_string()],
            supersedes: vec![],
            body: "## Context\n\nWe need a database.\n".to_string(),
        }
    }

    fn assert_round_trips(adr: &Adr) {
        let md = adr.to_markdown();
        let back = parse(&md).unwrap_or_else(|e| panic!("{e:?}\n{md}"));
        assert_eq!(back.title, adr.title, "{md}");
        assert_eq!(back.status, adr.status);
        assert_eq!(back.date, adr.date);
        assert_eq!(back.tags, adr.tags, "{md}");
        assert_eq!(back.deciders, adr.deciders, "{md}");
        assert_eq!(back.supersedes, adr.supersedes);
        assert_eq!(back.body, adr.body);
    }

    #[test]
    fn to_markdown_writes_readable_frontmatter() {
        let md = sample("Use Postgres", &["db"]).to_markdown();
        assert_eq!(
            md,
            "---\n\
             title: Use Postgres\n\
             status: proposed\n\
             date: 2026-12-01\n\
             tags: [db]\n\
             deciders: [Alice, Bob Smith]\n\
             supersedes: []\n\
             ---\n\
             \n\
             ## Context\n\
             \n\
             We need a database.\n"
        );
    }

    #[test]
    fn to_markdown_round_trips() {
        assert_round_trips(&sample("Use Postgres", &["db", "storage"]));
        assert_round_trips(&sample("Használjunk Postgrest", &["adatbázis"]));
        assert_round_trips(&sample(
            "Postgres: yes, or \"no\"? #maybe",
            &[
                "a, b", "[x]", "{y}", "#z", "true", "123", "null", "- dash", "it's",
            ],
        ));
        assert_round_trips(&sample(
            "2026-12-01",
            &["yes", "~", "'quoted'", "back\\slash"],
        ));
        assert_round_trips(&sample("Line\nbreak", &["tab\there"]));
    }
}
