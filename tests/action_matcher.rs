//! The problem matcher of the GitHub Action (`.github/adrmap-matcher.json`) turns every problem
//! line of `adrmap check` into an annotation, and nothing else.

use regex::Regex;
use serde_json::Value;

struct Matched {
    file: String,
    line: Option<String>,
    severity: Option<String>,
    message: String,
}

fn matcher() -> (Regex, Value) {
    let json: Value = serde_json::from_str(
        &std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/.github/adrmap-matcher.json"
        ))
        .unwrap(),
    )
    .unwrap();
    let matcher = json["problemMatcher"][0].clone();
    assert_eq!(matcher["owner"], "adrmap");
    assert_eq!(matcher["severity"], "error", "default severity");
    let pattern = matcher["pattern"][0].clone();
    (
        Regex::new(pattern["regexp"].as_str().unwrap()).unwrap(),
        pattern,
    )
}

fn parse(line: &str) -> Option<Matched> {
    let (regex, pattern) = matcher();
    let caps = regex.captures(line)?;
    let group = |name: &str| {
        let index = pattern[name].as_u64().unwrap() as usize;
        caps.get(index).map(|m| m.as_str().to_string())
    };
    Some(Matched {
        file: group("file").unwrap(),
        line: group("line"),
        severity: group("severity"),
        message: group("message").unwrap(),
    })
}

#[test]
fn error_with_a_line() {
    let m =
        parse("docs/adr/20261201-x.md:4: unknown status \"foo\" (expected one of: draft)").unwrap();
    assert_eq!(m.file, "docs/adr/20261201-x.md");
    assert_eq!(m.line.as_deref(), Some("4"));
    assert_eq!(m.severity, None);
    assert_eq!(m.message, "unknown status \"foo\" (expected one of: draft)");
}

#[test]
fn error_without_a_line_is_a_file_annotation() {
    let m = parse("sub/docs/adr/20261201-x.md: supersedes unknown ADR 20990101-nincs").unwrap();
    assert_eq!(m.file, "sub/docs/adr/20261201-x.md");
    assert_eq!(m.line, None);
    assert_eq!(m.severity, None);
    assert_eq!(m.message, "supersedes unknown ADR 20990101-nincs");
}

#[test]
fn warnings_with_and_without_a_line() {
    let m = parse("docs/adr/20261201-x.md:24: warning: image not found: ./img/nincs.png").unwrap();
    assert_eq!(m.line.as_deref(), Some("24"));
    assert_eq!(m.severity.as_deref(), Some("warning"));
    assert_eq!(m.message, "image not found: ./img/nincs.png");

    let m = parse("docs/adr/use-redis.md: warning: file name `use-redis.md` does not follow the YYYYMMDD-slug.md pattern").unwrap();
    assert_eq!(m.file, "docs/adr/use-redis.md");
    assert_eq!(m.line, None);
    assert_eq!(m.severity.as_deref(), Some("warning"));
}

#[test]
fn config_errors() {
    let m = parse("adrmap.toml: project.logo: file not found: docs/nincs.svg").unwrap();
    assert_eq!(m.file, "adrmap.toml");
    assert_eq!(m.message, "project.logo: file not found: docs/nincs.svg");
    let m = parse("packages/api/adrmap.toml:3: invalid TOML").unwrap();
    assert_eq!(m.file, "packages/api/adrmap.toml");
    assert_eq!(m.line.as_deref(), Some("3"));
}

#[test]
fn summary_lines_are_not_annotations() {
    for line in [
        "error: 2 errors in the ADRs",
        "error: no adrmap.toml found in ., run: adrmap init",
        "Checked 3 ADRs: 0 errors, 1 warning",
        "Checked 1 ADR: no problems",
        "adrmap-install: installed adrmap 0.4.0 (1a2b3c4) to /tmp/adrmap-bin/adrmap",
    ] {
        assert!(parse(line).is_none(), "{line}");
    }
}

/// The real output of `adrmap check`, one match per problem line.
#[test]
fn matches_the_output_of_check() {
    let output = assert_cmd::Command::cargo_bin("adrmap")
        .unwrap()
        .arg("check")
        .current_dir(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/action/invalid"
        ))
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8(output.stderr).unwrap();
    let matched: Vec<(String, Option<String>, Option<String>)> = stderr
        .lines()
        .filter_map(parse)
        .map(|m| (m.file, m.line, m.severity))
        .collect();
    let s = |v: &str| Some(v.to_string());
    assert_eq!(
        matched,
        [
            ("docs/adr/20260101-use-postgres.md".into(), s("4"), None),
            ("docs/adr/20260201-use-redis.md".into(), None, None),
            (
                "docs/adr/20260201-use-redis.md".into(),
                s("11"),
                s("warning")
            ),
        ],
        "{stderr}"
    );
}
