//! Validation of ADRs: the [`Diagnostic`] type and the rules that need every
//! ADR at once. Per-file rules (frontmatter, required fields, status, date)
//! run while parsing, in [`crate::adr::Adr::parse`].

use std::collections::HashSet;
use std::fmt;
use std::path::{Path, PathBuf};

use crate::adr::{Adr, AdrKey};
use crate::{frontmatter, markdown};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    Error,
    Warning,
}

/// A problem with one ADR file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    pub path: PathBuf,
    /// 1-based line in the file, when known.
    pub line: Option<usize>,
    pub severity: Severity,
    pub message: String,
}

impl Diagnostic {
    pub fn error(path: &Path, line: Option<usize>, message: impl Into<String>) -> Diagnostic {
        Diagnostic {
            path: path.to_path_buf(),
            line,
            severity: Severity::Error,
            message: message.into(),
        }
    }

    pub fn warning(path: &Path, message: impl Into<String>) -> Diagnostic {
        Diagnostic {
            path: path.to_path_buf(),
            line: None,
            severity: Severity::Warning,
            message: message.into(),
        }
    }

    pub fn is_error(&self) -> bool {
        self.severity == Severity::Error
    }

    /// An error that leaves an ADR out of the preview (not one of `adrmap.toml`).
    pub fn is_adr_error(&self) -> bool {
        self.is_error() && self.path != Path::new(crate::config::CONFIG_FILE)
    }
}

/// `path:line: message` for errors, `path: warning: message` for warnings.
impl fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", display_path(&self.path))?;
        if let Some(line) = self.line {
            write!(f, ":{line}")?;
        }
        if self.severity == Severity::Warning {
            f.write_str(": warning")?;
        }
        write!(f, ": {}", self.message)
    }
}

/// A path with `/` separators on every platform, so messages read the same
/// everywhere: `docs/adr/x.md`, not `docs\adr\x.md` on Windows.
pub fn display_path(path: &Path) -> String {
    let shown = path.display().to_string();
    if cfg!(windows) {
        shown.replace('\\', "/")
    } else {
        shown
    }
}

/// The rules that look across ADRs, plus the file name convention and missing attachments.
pub fn validate(adrs: &[Adr]) -> Vec<Diagnostic> {
    let keys: HashSet<AdrKey> = adrs.iter().map(Adr::key).collect();
    let packages: HashSet<&str> = adrs.iter().filter_map(|a| a.package.as_deref()).collect();
    let mut out = Vec::new();
    for adr in adrs {
        if !is_conventional_id(&adr.id) {
            out.push(Diagnostic::warning(
                &adr.path,
                format!(
                    "file name `{}.md` does not follow the YYYYMMDD-slug.md pattern",
                    adr.id
                ),
            ));
        }
        let targets = adr.supersedes_keys(|k| keys.contains(k));
        // The line of each `supersedes` item, read from the file only when one is wrong.
        let mut item_lines: Option<Option<Vec<usize>>> = None;
        for (i, (target, written)) in targets.iter().zip(&adr.supersedes).enumerate() {
            if keys.contains(target) {
                continue;
            }
            let lines = item_lines.get_or_insert_with(|| {
                let src = std::fs::read_to_string(&adr.path).ok()?;
                frontmatter::list_item_lines(&src, "supersedes", adr.supersedes.len())
            });
            let line = lines.as_ref().map(|lines| lines[i]);
            let message = match target.package.as_deref() {
                Some(package) if !packages.contains(package) => {
                    format!("supersedes unknown ADR {written} (there is no package `{package}`)")
                }
                _ => format!("supersedes unknown ADR {written}"),
            };
            out.push(Diagnostic::error(&adr.path, line, message));
        }
        out.extend(missing_links(adr));
    }
    out
}

/// A warning for every relative link or image whose file does not exist, e.g. `./img/nincs.png`.
fn missing_links(adr: &Adr) -> Vec<Diagnostic> {
    let dir = adr.path.parent().unwrap_or(Path::new(""));
    let missing: Vec<_> = markdown::local_links(&adr.body)
        .into_iter()
        .filter(|link| !dir.join(&link.path).exists())
        .collect();
    if missing.is_empty() {
        return Vec::new();
    }
    // The body is the end of the file: count the lines above it for the line numbers.
    let lines_above = std::fs::read_to_string(&adr.path).ok().and_then(|src| {
        let start = src.len().checked_sub(adr.body.len())?;
        (src.get(start..)? == adr.body).then(|| src[..start].matches('\n').count())
    });
    missing
        .into_iter()
        .map(|link| {
            let kind = if link.image { "image" } else { "link target" };
            Diagnostic {
                path: adr.path.clone(),
                line: lines_above.map(|n| n + adr.body[..link.offset].matches('\n').count() + 1),
                severity: Severity::Warning,
                message: format!("{kind} not found: {}", link.url),
            }
        })
        .collect()
}

/// `YYYYMMDD-slug`: eight digits, a dash, then a non-empty slug.
fn is_conventional_id(id: &str) -> bool {
    let Some((date, slug)) = id.split_once('-') else {
        return false;
    };
    date.len() == 8
        && date.bytes().all(|b| b.is_ascii_digit())
        && chrono::NaiveDate::parse_from_str(date, "%Y%m%d").is_ok()
        && !slug.is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn adr(id: &str, supersedes: &[&str]) -> Adr {
        let src = format!(
            "---\ntitle: T\nstatus: accepted\ndate: 2026-01-01\nsupersedes: [{}]\n---\n",
            supersedes.join(", ")
        );
        Adr::parse(Path::new(&format!("docs/adr/{id}.md")), &src).unwrap()
    }

    #[test]
    fn valid_adrs_have_no_diagnostics() {
        let adrs = [
            adr("20260101-old", &[]),
            adr("20260201-new", &["20260101-old"]),
        ];
        assert_eq!(validate(&adrs), []);
    }

    #[test]
    fn unknown_supersedes_target_is_an_error() {
        let diags = validate(&[adr("20260101-a", &["20990101-nincs"])]);
        assert_eq!(diags.len(), 1);
        assert!(diags[0].is_error());
        assert_eq!(
            diags[0].to_string(),
            "docs/adr/20260101-a.md: supersedes unknown ADR 20990101-nincs"
        );
    }

    fn in_package(package: &str, id: &str, supersedes: &[&str]) -> Adr {
        Adr {
            package: Some(package.to_string()),
            ..adr(id, supersedes)
        }
    }

    #[test]
    fn supersedes_across_packages() {
        let adrs = [
            in_package("backend", "20261101-use-mysql", &[]),
            in_package("backend", "20261102-b", &["20261101-use-mysql"]),
            in_package(
                "frontend",
                "20261201-c",
                &["backend/20261101-use-mysql", "20260101-g"],
            ),
            adr("20260101-g", &[]),
        ];
        assert_eq!(validate(&adrs), []);

        let diags = validate(&[
            in_package("frontend", "20261201-a", &["20261101-use-mysql"]),
            in_package("frontend", "20261201-b", &["backend/20261101-x"]),
            in_package("frontend", "20261201-c", &["nincs/20261101-x"]),
            in_package("backend", "20261101-y", &[]),
        ]);
        let shown: Vec<String> = diags.iter().map(|d| d.message.clone()).collect();
        assert_eq!(
            shown,
            [
                "supersedes unknown ADR 20261101-use-mysql",
                "supersedes unknown ADR backend/20261101-x",
                "supersedes unknown ADR nincs/20261101-x (there is no package `nincs`)",
            ]
        );
    }

    #[test]
    fn unconventional_file_name_is_a_warning() {
        let diags = validate(&[adr("use-postgres", &[])]);
        assert_eq!(diags.len(), 1);
        assert_eq!(diags[0].severity, Severity::Warning);
        assert_eq!(
            diags[0].to_string(),
            "docs/adr/use-postgres.md: warning: file name `use-postgres.md` does not follow the YYYYMMDD-slug.md pattern"
        );
    }

    #[test]
    fn conventional_ids() {
        assert!(is_conventional_id("20261201-use-postgres"));
        assert!(!is_conventional_id("2026-12-01-use-postgres"));
        assert!(!is_conventional_id("20261301-bad-month"));
        assert!(!is_conventional_id("20261201-"));
        assert!(!is_conventional_id("0001-use-postgres"));
    }

    #[test]
    fn missing_relative_link_targets_are_warnings() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("docs/adr");
        std::fs::create_dir_all(dir.join("img")).unwrap();
        std::fs::write(dir.join("img/arch.png"), "png").unwrap();
        let path = dir.join("20260101-a.md");
        let src = "---\ntitle: T\nstatus: accepted\ndate: 2026-01-01\n---\n\n# A\n\n\
                   ![ok](./img/arch.png) [web](https://x.org)\n\n\
                   ![gone](./img/nincs.png)\n[pdf](files/x.pdf#page=2)\n";
        std::fs::write(&path, src).unwrap();
        let adr = Adr::parse(&path, src).unwrap();

        let diags = validate(&[adr]);
        let shown: Vec<String> = diags
            .iter()
            .map(|d| {
                let rel = d.path.strip_prefix(tmp.path()).unwrap().to_path_buf();
                Diagnostic {
                    path: rel,
                    ..d.clone()
                }
                .to_string()
            })
            .collect();
        assert_eq!(
            shown,
            [
                "docs/adr/20260101-a.md:11: warning: image not found: ./img/nincs.png",
                "docs/adr/20260101-a.md:12: warning: link target not found: files/x.pdf#page=2",
            ]
        );
    }

    #[test]
    fn unknown_supersedes_target_has_the_line_of_its_item() {
        let tmp = tempfile::tempdir().unwrap();
        let old = "---\ntitle: T\nstatus: accepted\ndate: 2026-01-01\n---\n";
        let block = "---\r\ntitle: T\r\nstatus: accepted\r\ndate: 2026-02-01\r\n\
                     supersedes:\r\n  - a\r\n  # removed\r\n  - nincs\r\n---\r\n";
        let flow =
            "---\ntitle: T\nstatus: accepted\n\ndate: 2026-03-01\nsupersedes: [a, nincs]\n---\n";
        let multiline =
            "---\ntitle: T\nstatus: accepted\ndate: 2026-03-01\nsupersedes: [a,\n  nincs]\n---\n";
        let adrs: Vec<Adr> = [("a", old), ("b", block), ("c", flow), ("d", multiline)]
            .iter()
            .map(|(id, src)| {
                let path = tmp.path().join(format!("{id}.md"));
                std::fs::write(&path, src).unwrap();
                Adr::parse(&path, src).unwrap()
            })
            .collect();
        let lines: Vec<_> = validate(&adrs)
            .into_iter()
            .filter(|d| d.is_error())
            .map(|d| (d.path.file_name().unwrap().to_owned(), d.line))
            .collect();
        assert_eq!(
            lines,
            [
                ("b.md".into(), Some(8)),
                ("c.md".into(), Some(6)),
                ("d.md".into(), None),
            ]
        );
    }

    #[test]
    fn display_includes_line_when_known() {
        let d = Diagnostic::error(Path::new("a.md"), Some(3), "bad");
        assert_eq!(d.to_string(), "a.md:3: bad");
    }
}
