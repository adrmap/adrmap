//! ADR templates: `new --template`, `adr.template`, `init --template`, `adrmap templates`.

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

fn init(args: &[&str]) -> TempDir {
    let tmp = TempDir::new().unwrap();
    adrmap(tmp.path()).arg("init").args(args).assert().success();
    tmp
}

/// Runs `adrmap new <args>` and returns the content of the new ADR.
fn new(dir: &Path, args: &[&str]) -> String {
    let out = adrmap(dir).arg("new").args(args).output().unwrap();
    assert!(out.status.success(), "{out:?}");
    let path = String::from_utf8(out.stdout).unwrap();
    fs::read_to_string(dir.join(path.trim())).unwrap()
}

fn set_template(dir: &Path, template: &str) {
    let path = dir.join("adrmap.toml");
    let config = fs::read_to_string(&path).unwrap();
    let config = config.replace("[adr]\n", &format!("[adr]\ntemplate = \"{template}\"\n"));
    fs::write(path, config).unwrap();
}

fn body(adr: &str) -> &str {
    let end = adr[3..].find("\n---\n").unwrap() + 3 + 5;
    adr[end..].trim_start()
}

const NYGARD: [&str; 3] = ["## Context\n", "## Decision\n", "## Consequences\n"];

fn assert_nygard(adr: &str) {
    for section in NYGARD {
        assert!(adr.contains(section), "{adr}");
    }
    assert!(!adr.contains("## Considered Options"), "{adr}");
}

fn assert_madr(adr: &str) {
    assert!(
        body(adr).starts_with("## Context and Problem Statement\n"),
        "{adr}"
    );
    assert!(adr.contains("## Considered Options"), "{adr}");
    assert!(adr.contains("## Decision Outcome"), "{adr}");
}

#[test]
fn new_with_nygard_template() {
    let tmp = init(&[]);
    let adr = new(tmp.path(), &["X", "--template", "nygard"]);
    assert!(adr.starts_with("---\ntitle: X\nstatus: draft\n"), "{adr}");
    assert_nygard(&adr);
}

#[test]
fn new_defaults_to_madr() {
    let tmp = init(&[]);
    assert_madr(&new(tmp.path(), &["X"]));
}

#[test]
fn config_template_is_the_default_and_the_flag_overrides_it() {
    let tmp = init(&[]);
    set_template(tmp.path(), "nygard");
    assert_nygard(&new(tmp.path(), &["X"]));
    assert_madr(&new(tmp.path(), &["Y", "--template", "madr"]));
}

#[test]
fn own_template_file_is_rendered_and_left_out_of_the_build() {
    let tmp = init(&[]);
    fs::write(
        tmp.path().join("docs/adr/template.md"),
        "# {{ title }}\n\n## Why\n\nDecided on {{ date }}.\n",
    )
    .unwrap();
    set_template(tmp.path(), "docs/adr/template.md");

    let adr = new(tmp.path(), &["Use Kafka", "--date", "2026-12-01"]);
    assert_eq!(
        body(&adr),
        "# Use Kafka\n\n## Why\n\nDecided on 2026-12-01.\n"
    );

    adrmap(tmp.path())
        .arg("build")
        .assert()
        .success()
        .stdout(predicate::str::contains("Rendered 2 ADRs"))
        .stderr("");
    let out = tmp.path().join(".adrmap/out");
    let index = fs::read_to_string(out.join("index.html")).unwrap();
    assert!(!index.contains("template"), "{index}");
    assert!(index.contains("Use Kafka"), "{index}");
    assert!(!out.join("adr/template").exists());
}

#[test]
fn own_template_with_another_name_is_not_an_adr() {
    let tmp = init(&[]);
    fs::write(tmp.path().join("docs/adr/our-adr.md"), "## Why\n").unwrap();
    set_template(tmp.path(), "docs/adr/our-adr.md");
    adrmap(tmp.path())
        .arg("build")
        .assert()
        .success()
        .stdout(predicate::str::contains("Rendered 1 ADR to"))
        .stderr("");
}

#[test]
fn unknown_template_is_an_error_listing_the_builtins() {
    let tmp = init(&[]);
    for name in ["foo", "docs/adr/nope.md"] {
        adrmap(tmp.path())
            .args(["new", "X", "--template", name])
            .assert()
            .failure()
            .stderr(predicate::str::contains(format!(
                "unknown template `{name}`"
            )))
            .stderr(predicate::str::contains("madr, nygard"));
    }
    set_template(tmp.path(), "missing.md");
    adrmap(tmp.path())
        .args(["new", "X"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("unknown template `missing.md`"));
    assert_eq!(
        fs::read_dir(tmp.path().join("docs/adr")).unwrap().count(),
        1
    );
}

#[test]
fn init_with_nygard_template() {
    let tmp = init(&["--template", "nygard"]);
    let config = fs::read_to_string(tmp.path().join("adrmap.toml")).unwrap();
    assert!(config.contains("template = \"nygard\""), "{config}");
    let first = fs::read_dir(tmp.path().join("docs/adr"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    assert_nygard(&fs::read_to_string(first).unwrap());
    assert_nygard(&new(tmp.path(), &["X"]));
    adrmap(tmp.path()).arg("build").assert().success();
}

#[test]
fn init_with_unknown_template_changes_nothing() {
    let tmp = TempDir::new().unwrap();
    adrmap(tmp.path())
        .args(["init", "--template", "foo"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("madr, nygard"));
    assert_eq!(fs::read_dir(tmp.path()).unwrap().count(), 0);
}

#[test]
fn templates_lists_builtins_and_the_project_template() {
    let tmp = init(&[]);
    adrmap(tmp.path())
        .arg("templates")
        .assert()
        .success()
        .stdout("madr (default)\nnygard\n");

    fs::write(tmp.path().join("docs/adr/template.md"), "## Why\n").unwrap();
    adrmap(tmp.path())
        .arg("templates")
        .assert()
        .success()
        .stdout("madr (default)\nnygard\ndocs/adr/template.md\n");

    set_template(tmp.path(), "docs/adr/template.md");
    adrmap(tmp.path())
        .arg("templates")
        .assert()
        .success()
        .stdout("madr\nnygard\ndocs/adr/template.md (default)\n");
}

#[test]
fn templates_works_without_a_project() {
    let tmp = TempDir::new().unwrap();
    adrmap(tmp.path())
        .arg("templates")
        .assert()
        .success()
        .stdout("madr (default)\nnygard\n");
}
