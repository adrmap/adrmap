use std::fs;
use std::path::Path;

use assert_cmd::Command;
use predicates::prelude::*;
use tempfile::TempDir;

fn adrmap(dir: &Path) -> Command {
    let mut cmd = Command::cargo_bin("adrmap").unwrap();
    cmd.current_dir(dir);
    cmd
}

fn today() -> String {
    chrono::Local::now()
        .date_naive()
        .format("%Y%m%d")
        .to_string()
}

fn init() -> TempDir {
    let tmp = TempDir::new().unwrap();
    adrmap(tmp.path()).arg("init").assert().success();
    tmp
}

fn adr_count(dir: &Path) -> usize {
    fs::read_dir(dir.join("docs/adr")).unwrap().count()
}

#[test]
fn new_with_flags_writes_frontmatter_and_prints_the_path() {
    let tmp = init();
    let rel = format!("docs/adr/{}-use-postgres.md", today());
    adrmap(tmp.path())
        .args([
            "new",
            "Use Postgres",
            "--status",
            "proposed",
            "--tags",
            "db",
        ])
        .args(["--deciders", "Alice,Bob Smith"])
        .assert()
        .success()
        .stdout(format!("{rel}\n"));

    let adr = fs::read_to_string(tmp.path().join(&rel)).unwrap();
    let date = chrono::Local::now().date_naive().format("%Y-%m-%d");
    let expected = format!(
        "---\n\
         title: Use Postgres\n\
         status: proposed\n\
         date: {date}\n\
         tags: [db]\n\
         deciders: [Alice, Bob Smith]\n\
         supersedes: []\n\
         ---\n\
         \n\
         ## Context and Problem Statement\n"
    );
    assert!(adr.starts_with(&expected), "{adr}");
    for section in [
        "## Considered Options",
        "## Decision Outcome",
        "### Consequences",
    ] {
        assert!(adr.contains(section), "{adr}");
    }
}

#[test]
fn new_defaults_to_draft_and_splits_tags() {
    let tmp = init();
    adrmap(tmp.path())
        .args(["new", "Használjunk Postgrest", "--tags", "db, storage"])
        .assert()
        .success()
        .stdout(format!("docs/adr/{}-hasznaljunk-postgrest.md\n", today()));

    let adr = fs::read_to_string(
        tmp.path()
            .join(format!("docs/adr/{}-hasznaljunk-postgrest.md", today())),
    )
    .unwrap();
    assert!(adr.contains("title: Használjunk Postgrest\n"), "{adr}");
    assert!(adr.contains("status: draft\n"), "{adr}");
    assert!(adr.contains("tags: [db, storage]\n"), "{adr}");
}

#[test]
fn new_with_unknown_status_fails_and_creates_nothing() {
    let tmp = init();
    adrmap(tmp.path())
        .args(["new", "Use Postgres", "--status", "foo"])
        .assert()
        .failure()
        .stdout("")
        .stderr(predicate::str::contains(
            "allowed: draft, proposed, accepted, rejected, deprecated, superseded",
        ));
    assert_eq!(adr_count(tmp.path()), 1);
}

#[test]
fn new_does_not_overwrite_on_the_same_day() {
    let tmp = init();
    let base = format!("docs/adr/{}-use-postgres", today());
    for expected in [
        format!("{base}.md"),
        format!("{base}-2.md"),
        format!("{base}-3.md"),
    ] {
        adrmap(tmp.path())
            .args(["new", "Use Postgres"])
            .assert()
            .success()
            .stdout(format!("{expected}\n"));
        assert!(tmp.path().join(expected).is_file());
    }
}

#[test]
fn new_with_date_and_dir() {
    let tmp = init();
    adrmap(tmp.path())
        .args([
            "new",
            "Use Postgres",
            "--date",
            "2020-01-31",
            "--dir",
            "decisions",
        ])
        .assert()
        .success()
        .stdout("decisions/20200131-use-postgres.md\n");
    let adr = fs::read_to_string(tmp.path().join("decisions/20200131-use-postgres.md")).unwrap();
    assert!(adr.contains("date: 2020-01-31\n"), "{adr}");

    adrmap(tmp.path())
        .args(["new", "Use Postgres", "--date", "2020-02-30"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("--date"));
}

#[test]
fn new_without_title_asks_for_one() {
    let tmp = init();
    adrmap(tmp.path())
        .arg("new")
        .assert()
        .code(1)
        .stderr(predicate::str::contains("please provide a title"));
    adrmap(tmp.path())
        .args(["new", "?!"])
        .assert()
        .code(1)
        .stderr(predicate::str::contains("no letters or digits"));
    assert_eq!(adr_count(tmp.path()), 1);
}

#[test]
fn new_without_config_fails() {
    let tmp = TempDir::new().unwrap();
    adrmap(tmp.path())
        .args(["new", "Use Postgres"])
        .assert()
        .code(1)
        .stderr(predicate::str::contains("run: adrmap init"));
}

#[test]
fn build_lists_the_new_adrs() {
    let tmp = init();
    adrmap(tmp.path())
        .args([
            "new",
            "Use Postgres",
            "--status",
            "proposed",
            "--tags",
            "db",
        ])
        .assert()
        .success();
    adrmap(tmp.path())
        .args(["new", "Use Postgres"])
        .assert()
        .success();
    adrmap(tmp.path())
        .arg("build")
        .assert()
        .success()
        .stdout(predicate::str::contains("Rendered 3 ADRs"));

    let index = fs::read_to_string(tmp.path().join(".adrmap/out/index.html")).unwrap();
    assert_eq!(
        index
            .matches("<span class=\"timeline-title\">Use Postgres</span>")
            .count(),
        2,
        "{index}"
    );
    for id in ["use-postgres", "use-postgres-2"] {
        let href = format!("href=\"./adr/{}-{id}/index.html\"", today());
        assert!(index.contains(&href), "{href}\n{index}");
    }
}

#[test]
fn without_a_title_outside_a_terminal_fails_at_once() {
    let tmp = init();
    adrmap(tmp.path())
        .arg("new")
        .write_stdin("")
        .timeout(std::time::Duration::from_secs(10))
        .assert()
        .failure()
        .stderr(predicate::str::contains("please provide a title"))
        .stderr(predicate::str::contains("interactive terminal"));
    assert_eq!(adr_count(tmp.path()), 1);
}

/// Writes an editor script that appends a marker to the file it gets, then exits with `code`.
#[cfg(unix)]
fn fake_editor(dir: &Path, code: i32) -> String {
    use std::os::unix::fs::PermissionsExt;
    let path = dir.join("fake editor.sh");
    fs::write(
        &path,
        format!(
            "#!/bin/sh\n[ \"$1\" = --wait ] && shift\necho EDITED-BY-TEST >> \"$1\"\nexit {code}\n"
        ),
    )
    .unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    // Quoted (the path has a space) and with an argument, like `code --wait`.
    format!("'{}' --wait", path.display())
}

#[cfg(unix)]
#[test]
fn edit_opens_the_editor_with_arguments() {
    let tmp = init();
    let rel = format!("docs/adr/{}-use-redis.md", today());
    adrmap(tmp.path())
        .args(["new", "Use Redis", "--edit"])
        .env_remove("VISUAL")
        .env("EDITOR", fake_editor(tmp.path(), 0))
        .assert()
        .success()
        .stdout(format!("{rel}\n"));
    let adr = fs::read_to_string(tmp.path().join(&rel)).unwrap();
    assert!(adr.starts_with("---\ntitle: Use Redis\n"));
    assert!(adr.ends_with("EDITED-BY-TEST\n"));
}

#[cfg(unix)]
#[test]
fn with_a_title_the_editor_opens_only_with_edit() {
    let tmp = init();
    for args in [
        &["new", "Use Redis"][..],
        &["new", "Use Kafka", "--no-edit"],
    ] {
        adrmap(tmp.path())
            .args(args)
            .env("VISUAL", fake_editor(tmp.path(), 0))
            .assert()
            .success();
    }
    for entry in fs::read_dir(tmp.path().join("docs/adr")).unwrap() {
        let adr = fs::read_to_string(entry.unwrap().path()).unwrap();
        assert!(!adr.contains("EDITED-BY-TEST"));
    }
}

#[cfg(unix)]
#[test]
fn a_failing_editor_warns_and_keeps_the_file() {
    let tmp = init();
    let rel = format!("docs/adr/{}-use-redis.md", today());
    adrmap(tmp.path())
        .args(["new", "Use Redis", "--edit"])
        .env("VISUAL", fake_editor(tmp.path(), 3))
        .assert()
        .success()
        .stdout(format!("{rel}\n"))
        .stderr(predicate::str::contains("warning: the editor"))
        .stderr(predicate::str::contains("the ADR was kept"));
    assert!(tmp.path().join(&rel).exists());
}

#[test]
fn edit_and_no_edit_conflict() {
    let tmp = init();
    adrmap(tmp.path())
        .args(["new", "X", "--edit", "--no-edit"])
        .assert()
        .failure();
    assert_eq!(adr_count(tmp.path()), 1);
}
