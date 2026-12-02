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

fn today() -> chrono::NaiveDate {
    chrono::Local::now().date_naive()
}

fn first_adr_path(dir: &Path) -> std::path::PathBuf {
    dir.join(format!(
        "docs/adr/{}-use-architecture-decision-records.md",
        today().format("%Y%m%d")
    ))
}

fn init(dir: &Path) {
    adrmap(dir).arg("init").assert().success();
}

#[test]
fn init_creates_config_and_first_adr() {
    let tmp = TempDir::new().unwrap();
    adrmap(tmp.path())
        .arg("init")
        .assert()
        .success()
        .stdout(predicate::str::contains("Created adrmap.toml"))
        .stdout(predicate::str::contains(
            "-use-architecture-decision-records.md",
        ));

    let config = fs::read_to_string(tmp.path().join("adrmap.toml")).unwrap();
    assert!(config.contains("[project]"), "{config}");
    assert!(config.contains("dirs = [\"docs/adr\"]"), "{config}");
    assert!(config.contains("out_dir = \".adrmap/out\""), "{config}");

    let adr = fs::read_to_string(first_adr_path(tmp.path())).unwrap();
    let expected_frontmatter = format!(
        "---\n\
         title: Use Architecture Decision Records\n\
         status: accepted\n\
         date: {}\n\
         tags: []\n\
         deciders: []\n\
         supersedes: []\n\
         ---\n",
        today().format("%Y-%m-%d")
    );
    assert!(adr.starts_with(&expected_frontmatter), "{adr}");
    assert!(adr.contains("## Context and Problem Statement"), "{adr}");
}

#[test]
fn second_init_fails_and_changes_nothing() {
    let tmp = TempDir::new().unwrap();
    init(tmp.path());
    fs::write(tmp.path().join("adrmap.toml"), "# my config\n").unwrap();

    adrmap(tmp.path())
        .arg("init")
        .assert()
        .failure()
        .stderr(predicate::str::contains("already exists"));

    assert_eq!(
        fs::read_to_string(tmp.path().join("adrmap.toml")).unwrap(),
        "# my config\n"
    );
}

#[test]
fn build_renders_index_and_adr_pages() {
    let tmp = TempDir::new().unwrap();
    init(tmp.path());
    fs::write(
        tmp.path().join("docs/adr/20200101-use-postgres.md"),
        "---\ntitle: Use Postgres\nstatus: superseded\ndate: 2020-01-01\ntags: [db]\n---\n\nWe use **Postgres**.\n",
    )
    .unwrap();

    adrmap(tmp.path())
        .arg("build")
        .assert()
        .success()
        .stdout(predicate::str::contains("Rendered 2 ADRs to"));

    let out = tmp.path().join(".adrmap/out");
    let index = fs::read_to_string(out.join("index.html")).unwrap();
    let first_id = format!(
        "{}-use-architecture-decision-records",
        today().format("%Y%m%d")
    );
    assert!(
        index.contains("Use Architecture Decision Records"),
        "{index}"
    );
    assert!(index.contains(&format!("href=\"./adr/{first_id}/index.html\"")));
    assert!(index.contains(&today().format("%Y-%m-%d").to_string()));
    assert!(index.contains("status-accepted"));
    // newest first
    let first = index.find("Use Architecture Decision Records").unwrap();
    let second = index.find("Use Postgres").unwrap();
    assert!(first < second, "ADRs are not sorted by date descending");

    let page = fs::read_to_string(out.join("adr/20200101-use-postgres/index.html")).unwrap();
    assert!(page.contains("<h1>Use Postgres</h1>"), "{page}");
    assert!(page.contains("superseded"));
    assert!(page.contains("2020-01-01"));
    assert!(page.contains("<strong>Postgres</strong>"), "{page}");
    assert!(page.contains("href=\"../../assets/style.css\""));
    assert!(page.contains("href=\"../../index.html\""));

    let css = fs::read_to_string(out.join("assets/style.css")).unwrap();
    assert!(!css.is_empty());
    for html in [&index, &page] {
        assert!(!html.contains("http://"), "external http reference");
        assert!(html.contains("<script src=\""), "site script expected");
        // The only inline script sets the saved light/dark theme before the first paint.
        assert_eq!(html.matches("<script>").count(), 1, "one inline script");
        assert!(html.contains("localStorage.getItem(\"adrmap-theme\")"));
        assert!(!html.contains("__adrmap/events"), "preview reload script");
        assert!(!html.contains("cdn"), "CDN reference");
    }
}

#[test]
fn build_out_writes_to_given_dir() {
    let tmp = TempDir::new().unwrap();
    init(tmp.path());

    adrmap(tmp.path())
        .args(["build", "--out", "site"])
        .assert()
        .success()
        .stdout(predicate::str::contains("Rendered 1 ADR to"));

    assert!(tmp.path().join("site/index.html").is_file());
    assert!(tmp.path().join("site/assets/style.css").is_file());
    assert!(!tmp.path().join(".adrmap/out").exists());
}

#[test]
fn build_without_config_fails() {
    let tmp = TempDir::new().unwrap();
    adrmap(tmp.path())
        .arg("build")
        .assert()
        .code(1)
        .stderr(predicate::str::contains("no adrmap.toml found"))
        .stderr(predicate::str::contains("run: adrmap init"));
}

#[test]
fn build_with_invalid_adr_fails() {
    let tmp = TempDir::new().unwrap();
    init(tmp.path());
    fs::write(
        tmp.path().join("docs/adr/20200101-broken.md"),
        "---\ntitle: Broken\nstatus: maybe\ndate: 2020-01-01\n---\n",
    )
    .unwrap();

    adrmap(tmp.path())
        .arg("build")
        .assert()
        .code(1)
        .stderr(predicate::str::contains("20200101-broken.md"));
}

#[test]
fn version_and_help() {
    let tmp = TempDir::new().unwrap();
    adrmap(tmp.path())
        .arg("--version")
        .assert()
        .success()
        .stdout(predicate::str::contains(env!("CARGO_PKG_VERSION")));
    adrmap(tmp.path())
        .arg("--help")
        .assert()
        .success()
        .stdout(predicate::str::contains("init").and(predicate::str::contains("build")));
}
