//! `adrmap status`, `adrmap supersede` and `adrmap new --supersedes`, and the links they
//! produce on the website.

use std::fs;
use std::path::Path;

use assert_cmd::Command;
use predicates::prelude::*;
use tempfile::TempDir;

const MYSQL: &str = "docs/adr/20261101-use-mysql.md";
const POSTGRES: &str = "docs/adr/20261201-use-postgres.md";

fn adrmap(dir: &Path) -> Command {
    let mut cmd = Command::cargo_bin("adrmap").unwrap();
    cmd.current_dir(dir);
    cmd
}

/// A project with the first ADR of `init` removed, plus Use MySQL (accepted) and
/// Use Postgres (proposed).
fn project() -> TempDir {
    let tmp = TempDir::new().unwrap();
    let dir = tmp.path();
    adrmap(dir).arg("init").assert().success();
    for entry in fs::read_dir(dir.join("docs/adr")).unwrap() {
        fs::remove_file(entry.unwrap().path()).unwrap();
    }
    adrmap(dir)
        .args([
            "new",
            "Use MySQL",
            "--status",
            "accepted",
            "--date",
            "2026-11-01",
        ])
        .assert()
        .success();
    adrmap(dir)
        .args([
            "new",
            "Use Postgres",
            "--status",
            "proposed",
            "--date",
            "2026-12-01",
        ])
        .assert()
        .success();
    tmp
}

fn read(dir: &Path, rel: &str) -> String {
    fs::read_to_string(dir.join(rel)).unwrap()
}

#[test]
fn status_changes_only_the_status_line() {
    let tmp = project();
    let dir = tmp.path();
    // A hand-edited file: a comment and an extra field must survive.
    let before = read(dir, POSTGRES).replace(
        "status: proposed\n",
        "status: proposed   # review on Friday\nowner: platform\n",
    );
    fs::write(dir.join(POSTGRES), &before).unwrap();

    adrmap(dir)
        .args(["status", "use-postgres", "accepted"])
        .assert()
        .success()
        .stdout(format!("{POSTGRES}: status accepted\n"));
    assert_eq!(
        read(dir, POSTGRES),
        before.replace("status: proposed ", "status: accepted ")
    );
}

#[test]
fn status_rejects_an_unknown_status() {
    let tmp = project();
    let before = read(tmp.path(), POSTGRES);
    adrmap(tmp.path())
        .args(["status", "use-postgres", "done"])
        .assert()
        .failure()
        .stderr(predicate::str::contains(
            "draft, proposed, accepted, rejected, deprecated, superseded",
        ));
    assert_eq!(read(tmp.path(), POSTGRES), before);
}

#[test]
fn status_of_a_missing_adr_fails() {
    let tmp = project();
    adrmap(tmp.path())
        .args(["status", "use-oracle", "accepted"])
        .assert()
        .failure()
        .stderr("error: ADR not found: use-oracle\n");
}

#[test]
fn ambiguous_reference_lists_the_candidates() {
    let tmp = project();
    adrmap(tmp.path())
        .args(["status", "use", "accepted"])
        .assert()
        .failure()
        .stderr(
            "error: ambiguous ADR reference `use`, candidates: 20261101-use-mysql, 20261201-use-postgres\n",
        );
}

#[test]
fn supersede_links_both_adrs_once() {
    let tmp = project();
    let dir = tmp.path();
    let mysql = read(dir, MYSQL);
    let postgres = read(dir, POSTGRES);
    for _ in 0..2 {
        adrmap(dir)
            .args(["supersede", "use-mysql", "use-postgres"])
            .assert()
            .success()
            .stdout("20261201-use-postgres supersedes 20261101-use-mysql\n");
    }
    assert_eq!(
        read(dir, MYSQL),
        mysql.replace("status: accepted", "status: superseded")
    );
    assert_eq!(
        read(dir, POSTGRES),
        postgres.replace("supersedes: []", "supersedes: [20261101-use-mysql]")
    );
}

#[test]
fn an_adr_cannot_supersede_itself() {
    let tmp = project();
    let before = read(tmp.path(), MYSQL);
    adrmap(tmp.path())
        .args(["supersede", "use-mysql", "20261101-use-mysql"])
        .assert()
        .failure()
        .stderr("error: an ADR cannot supersede itself: 20261101-use-mysql\n");
    assert_eq!(read(tmp.path(), MYSQL), before);
}

#[test]
fn new_with_supersedes() {
    let tmp = project();
    let dir = tmp.path();
    adrmap(dir)
        .args(["new", "Use CockroachDB", "--date", "2026-12-02"])
        .args(["--supersedes", "use-postgres"])
        .assert()
        .success()
        .stdout("docs/adr/20261202-use-cockroachdb.md\n");
    assert!(read(dir, "docs/adr/20261202-use-cockroachdb.md")
        .contains("supersedes: [20261201-use-postgres]\n"));
    assert!(read(dir, POSTGRES).contains("status: superseded\n"));
}

#[test]
fn new_with_an_unknown_supersedes_creates_nothing() {
    let tmp = project();
    adrmap(tmp.path())
        .args(["new", "Use Oracle", "--supersedes", "use-db2"])
        .assert()
        .failure()
        .stderr("error: ADR not found: use-db2\n");
    assert_eq!(
        fs::read_dir(tmp.path().join("docs/adr")).unwrap().count(),
        2
    );
}

#[test]
fn site_links_both_directions() {
    let tmp = project();
    let dir = tmp.path();
    adrmap(dir)
        .args(["supersede", "use-mysql", "use-postgres"])
        .assert()
        .success();
    adrmap(dir)
        .args(["build", "--out", "site"])
        .assert()
        .success();

    let mysql = read(dir, "site/adr/20261101-use-mysql/index.html");
    assert!(
        mysql.contains(
            "Superseded by <a href=\"../20261201-use-postgres/index.html\">Use Postgres</a>."
        ),
        "{mysql}"
    );
    assert!(mysql.contains("class=\"superseded-banner\""), "{mysql}");
    assert!(mysql.contains("<dt>Superseded by</dt>"), "{mysql}");

    let postgres = read(dir, "site/adr/20261201-use-postgres/index.html");
    assert!(postgres.contains("<dt>Supersedes</dt>"), "{postgres}");
    assert!(
        postgres.contains("<a href=\"../20261101-use-mysql/index.html\">Use MySQL</a>"),
        "{postgres}"
    );
    assert!(!postgres.contains("superseded-banner"), "{postgres}");
}

#[test]
fn validation_still_rejects_an_unknown_supersedes_target() {
    let tmp = project();
    let dir = tmp.path();
    let src = read(dir, POSTGRES).replace("supersedes: []", "supersedes: [20990101-nincs]");
    fs::write(dir.join(POSTGRES), src).unwrap();
    adrmap(dir)
        .arg("build")
        .assert()
        .failure()
        .stderr(predicate::str::contains(
            "supersedes unknown ADR 20990101-nincs",
        ));
}
