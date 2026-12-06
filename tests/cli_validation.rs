//! `adrmap build` fails on invalid ADRs and lists every problem on stderr.

use std::fs;
use std::path::{Path, PathBuf};

use assert_cmd::Command;
use predicates::prelude::*;
use tempfile::TempDir;

fn adrmap(dir: &Path) -> Command {
    let mut cmd = Command::cargo_bin("adrmap").unwrap();
    cmd.current_dir(dir);
    cmd
}

/// A project made by `adrmap init`, with one valid ADR.
fn project() -> TempDir {
    let tmp = TempDir::new().unwrap();
    adrmap(tmp.path()).arg("init").assert().success();
    tmp
}

fn add(dir: &Path, file: &str, content: &str) -> PathBuf {
    let path = dir.join("docs/adr").join(file);
    fs::write(&path, content).unwrap();
    path
}

const VALID: &str = "---\ntitle: Use Postgres\nstatus: accepted\ndate: 2020-01-01\n---\nBody\n";

/// Runs `build`, expects exit 1, no output written and the message on stderr.
fn build_fails_with(dir: &Path, expected: &str) -> String {
    let output = adrmap(dir).arg("build").output().unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    assert_eq!(output.status.code(), Some(1), "stderr: {stderr}");
    assert!(
        stderr.contains(expected),
        "expected {expected:?} in:\n{stderr}"
    );
    assert!(stdout.is_empty(), "nothing on stdout: {stdout}");
    assert!(!dir.join(".adrmap/out").exists(), "no output written");
    stderr
}

#[test]
fn unknown_status() {
    let tmp = project();
    // Line 4 of the file is `status: foo`.
    add(
        tmp.path(),
        "20200101-x.md",
        "---\ntitle: X\ndate: 2020-01-01\nstatus: foo\n---\n",
    );
    build_fails_with(
        tmp.path(),
        "docs/adr/20200101-x.md:4: unknown status \"foo\" (expected one of: draft, proposed, accepted, rejected, deprecated, superseded)",
    );
}

#[test]
fn missing_frontmatter() {
    let tmp = project();
    add(tmp.path(), "20200101-x.md", "# Just a heading\n");
    build_fails_with(tmp.path(), "docs/adr/20200101-x.md:1: missing frontmatter");
}

#[test]
fn yaml_syntax_error_has_a_line_number() {
    let tmp = project();
    add(
        tmp.path(),
        "20200101-x.md",
        "---\ntitle: X\nstatus: draft\n  date: x: y\n---\n",
    );
    build_fails_with(tmp.path(), "docs/adr/20200101-x.md:4: invalid YAML");
}

#[test]
fn unknown_supersedes_target() {
    let tmp = project();
    add(
        tmp.path(),
        "20200101-x.md",
        &VALID.replace("---\nBody", "supersedes: [20990101-nincs]\n---\nBody"),
    );
    build_fails_with(
        tmp.path(),
        "docs/adr/20200101-x.md:5: supersedes unknown ADR 20990101-nincs",
    );
}

#[test]
fn unknown_supersedes_target_in_a_block_list() {
    let tmp = project();
    add(
        tmp.path(),
        "20190101-a.md",
        &VALID.replace("2020-01-01", "2019-01-01"),
    );
    add(
        tmp.path(),
        "20200101-x.md",
        &VALID.replace(
            "---\nBody",
            "supersedes:\n  - 20190101-a\n  - 20990101-nincs\n---\nBody",
        ),
    );
    build_fails_with(
        tmp.path(),
        "docs/adr/20200101-x.md:7: supersedes unknown ADR 20990101-nincs",
    );
}

#[test]
fn missing_title_and_date() {
    let tmp = project();
    add(tmp.path(), "20200101-x.md", "---\nstatus: draft\n---\n");
    let stderr = build_fails_with(
        tmp.path(),
        "docs/adr/20200101-x.md:1: missing required field `title`",
    );
    assert!(
        stderr.contains("docs/adr/20200101-x.md:1: missing required field `date`"),
        "{stderr}"
    );
}

#[test]
fn invalid_date() {
    let tmp = project();
    add(
        tmp.path(),
        "20200101-x.md",
        &VALID.replace("2020-01-01", "2020-02-30"),
    );
    build_fails_with(
        tmp.path(),
        "docs/adr/20200101-x.md:4: invalid date \"2020-02-30\" (expected YYYY-MM-DD)",
    );
}

#[test]
fn every_error_is_reported_in_one_run() {
    let tmp = project();
    add(tmp.path(), "20200101-a.md", "no frontmatter\n");
    add(
        tmp.path(),
        "20200102-b.md",
        &VALID.replace("status: accepted", "status: foo"),
    );
    add(tmp.path(), "20200103-c.md", "---\ntitle: C\n---\n");
    let stderr = build_fails_with(tmp.path(), "20200101-a.md:1: missing frontmatter");
    for expected in [
        "20200102-b.md:3: unknown status \"foo\"",
        "20200103-c.md:1: missing required field `status`",
        "20200103-c.md:1: missing required field `date`",
        "error: 4 errors in the ADRs, the site was not built",
    ] {
        assert!(stderr.contains(expected), "{expected:?} in:\n{stderr}");
    }
}

#[test]
fn unconventional_file_name_is_only_a_warning() {
    let tmp = project();
    add(tmp.path(), "use-postgres.md", VALID);
    adrmap(tmp.path())
        .arg("build")
        .assert()
        .success()
        .stdout(predicate::str::contains("Rendered 2 ADRs"))
        .stderr(predicate::str::contains(
            "docs/adr/use-postgres.md: warning: file name `use-postgres.md` does not follow the YYYYMMDD-slug.md pattern",
        ));
}

#[test]
fn valid_project_builds_without_warnings() {
    let tmp = project();
    add(
        tmp.path(),
        "20200101-x.md",
        &VALID.replace("---\nBody", "supersedes: []\ntags: [db]\n---\nBody"),
    );
    adrmap(tmp.path())
        .arg("build")
        .assert()
        .code(0)
        .stderr(predicate::str::is_empty());
}
