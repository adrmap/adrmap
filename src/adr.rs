//! The ADR model: a Markdown file with a YAML frontmatter.

use std::fmt;
use std::path::{Path, PathBuf};
use std::str::FromStr;

use anyhow::{anyhow, bail, Context, Result};
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

/// The fixed lifecycle of an ADR.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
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
    /// The file name without extension, e.g. `20261201-use-postgres`.
    pub id: String,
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

#[derive(Debug, Deserialize)]
struct Frontmatter {
    title: String,
    status: Status,
    date: NaiveDate,
    #[serde(default)]
    tags: Vec<String>,
    #[serde(default)]
    deciders: Vec<String>,
    #[serde(default)]
    supersedes: Vec<String>,
}

impl Adr {
    /// Parses the content of an ADR file. `path` gives the ADR its id (the file stem).
    pub fn parse(path: &Path, src: &str) -> Result<Adr> {
        let id = path
            .file_stem()
            .and_then(|s| s.to_str())
            .ok_or_else(|| anyhow!("{}: invalid file name", path.display()))?
            .to_string();
        let (yaml, body) = split_frontmatter(src).ok_or_else(|| {
            anyhow!(
                "{}: missing YAML frontmatter (the file must start with a `---` line and the frontmatter must end with another `---` line)",
                path.display()
            )
        })?;
        let fm: Frontmatter = serde_yaml_ng::from_str(yaml)
            .with_context(|| format!("{}: invalid frontmatter", path.display()))?;
        if fm.title.trim().is_empty() {
            bail!("{}: `title` must not be empty", path.display());
        }
        Ok(Adr {
            id,
            path: path.to_path_buf(),
            title: fm.title,
            status: fm.status,
            date: fm.date,
            tags: fm.tags,
            deciders: fm.deciders,
            supersedes: fm.supersedes,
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

/// Splits `---\n<yaml>---\n<body>` into the YAML and the body. Handles CRLF and a BOM.
fn split_frontmatter(src: &str) -> Option<(&str, &str)> {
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

    fn parse(src: &str) -> Result<Adr> {
        Adr::parse(Path::new("docs/adr/20261201-use-postgres.md"), src)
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
    fn unknown_status_is_an_error() {
        let err = parse("---\ntitle: X\nstatus: maybe\ndate: 2026-12-01\n---\n").unwrap_err();
        let msg = format!("{err:#}");
        assert!(msg.contains("invalid frontmatter"), "{msg}");
        assert!(msg.contains("maybe"), "{msg}");
    }

    #[test]
    fn missing_frontmatter_is_an_error() {
        let err = parse("# Use Postgres\n").unwrap_err();
        assert!(err.to_string().contains("missing YAML frontmatter"));
    }

    #[test]
    fn unterminated_frontmatter_is_an_error() {
        assert!(parse("---\ntitle: X\nstatus: draft\ndate: 2026-12-01\n").is_err());
    }

    #[test]
    fn missing_required_field_is_an_error() {
        assert!(parse("---\ntitle: X\nstatus: draft\n---\n").is_err());
    }

    #[test]
    fn invalid_date_is_an_error() {
        assert!(parse("---\ntitle: X\nstatus: draft\ndate: 2026-13-01\n---\n").is_err());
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
        let back = parse(&md).unwrap_or_else(|e| panic!("{e:#}\n{md}"));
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
