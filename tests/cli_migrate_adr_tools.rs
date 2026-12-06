//! `adrmap migrate` on the adr-tools fixtures in `tests/fixtures/`.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use assert_cmd::Command;
use predicates::prelude::*;
use tempfile::TempDir;

const OLD_SESSIONS: &str = "doc/adr/20160220-keep-sessions-in-process-memory.md";
const NEW_SESSIONS: &str = "doc/adr/20160401-keep-sessions-in-redis.md";

fn adrmap(dir: &Path) -> Command {
    let mut cmd = Command::cargo_bin("adrmap").unwrap();
    cmd.current_dir(dir);
    cmd
}

/// A copy of `tests/fixtures/<name>` in a temporary directory.
fn fixture(name: &str) -> TempDir {
    let tmp = TempDir::new().unwrap();
    copy_dir(
        &Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures")
            .join(name),
        tmp.path(),
    );
    tmp
}

fn copy_dir(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let path = entry.unwrap().path();
        let target = to.join(path.file_name().unwrap());
        if path.is_dir() {
            copy_dir(&path, &target);
        } else {
            fs::copy(&path, &target).unwrap();
        }
    }
}

/// Every file under `dir` (relative path → content).
fn snapshot(dir: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    fn walk(root: &Path, dir: &Path, out: &mut BTreeMap<PathBuf, Vec<u8>>) {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(root, &path, out);
            } else {
                let rel = path.strip_prefix(root).unwrap().to_path_buf();
                out.insert(rel, fs::read(&path).unwrap());
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(dir, dir, &mut out);
    out
}

fn read(dir: &Path, rel: &str) -> String {
    fs::read_to_string(dir.join(rel)).unwrap()
}

fn names(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

#[test]
fn dry_run_writes_nothing_and_reports_the_new_names() {
    let tmp = fixture("adr-tools-sample");
    let before = snapshot(tmp.path());
    adrmap(tmp.path())
        .args(["migrate", "--dry-run"])
        .assert()
        .success()
        .stdout(predicate::str::contains("Dry run: nothing is written."))
        .stdout(predicate::str::contains(
            "doc/adr/0001-record-architecture-decisions.md → doc/adr/20160212-record-architecture-decisions.md\n  title:      Record architecture decisions\n  status:     accepted\n  date:       2016-02-12\n",
        ))
        .stdout(predicate::str::contains(
            "doc/adr/0003-send-reminder-emails-from-a-queue.md → doc/adr/20160304-send-reminder-emails-from-a-queue.md\n  title:      Send reminder emails from a queue\n  status:     proposed\n",
        ))
        .stdout(predicate::str::contains(
            "doc/adr/0004-split-the-admin-ui-into-its-own-app.md → doc/adr/20160310-split-the-admin-ui-into-its-own-app.md\n  title:      Split the admin UI into its own app\n  status:     draft\n  date:       2016-03-10\n  tags:       -\n  deciders:   -\n  warning: unknown status `In discussion`, set to draft\n",
        ))
        .stdout(predicate::str::contains(
            "  supersedes: 20160220-keep-sessions-in-process-memory\n",
        ))
        .stdout(predicate::str::contains(
            "adrmap.toml to be created:\n  [project]\n",
        ))
        .stdout(predicate::str::contains("  dirs = [\"doc/adr\"]\n"))
        .stdout(predicate::str::contains(
            "Summary: 5 migrated, 0 skipped, 1 with warnings, 0 ignored, 5 renamed",
        ));
    assert_eq!(snapshot(tmp.path()), before);
}

#[test]
fn migrate_renames_converts_and_checks_clean() {
    let tmp = fixture("adr-tools-sample");
    let dir = tmp.path();
    let before = snapshot(dir);
    adrmap(dir)
        .arg("migrate")
        .assert()
        .success()
        .stdout(predicate::str::contains("Created adrmap.toml\n"));

    assert_eq!(
        names(&dir.join("doc/adr")),
        [
            "20160212-record-architecture-decisions.md",
            "20160220-keep-sessions-in-process-memory.md",
            "20160304-send-reminder-emails-from-a-queue.md",
            "20160310-split-the-admin-ui-into-its-own-app.md",
            "20160401-keep-sessions-in-redis.md",
        ]
    );

    // Every ADR starts with a frontmatter; the title, `Date:` and `## Status` are gone from the
    // body, and the rest (from `## Context` on) is unchanged, byte for byte.
    for (rel, old) in &before {
        let old = String::from_utf8(old.clone()).unwrap();
        let name = rel.file_name().unwrap().to_str().unwrap();
        let slug = name.split_once('-').unwrap().1;
        let new_name = fs::read_dir(dir.join("doc/adr"))
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .find(|n| n.ends_with(&format!("-{slug}")) && n.len() == slug.len() + 9)
            .unwrap();
        let new = read(dir, &format!("doc/adr/{new_name}"));
        assert!(new.starts_with("---\ntitle: "), "{new_name}");
        let (_, body) = new[4..].split_once("\n---\n\n").unwrap();
        assert_eq!(body, &old[old.find("## Context").unwrap()..], "{new_name}");
        assert!(!body.contains("Date:") && !body.contains("## Status"));
    }

    assert_eq!(
        read(dir, "doc/adr/20160212-record-architecture-decisions.md")
            .split("---\n\n")
            .next()
            .unwrap(),
        "---\ntitle: Record architecture decisions\nstatus: accepted\ndate: 2016-02-12\ntags: []\ndeciders: []\nsupersedes: []\n"
    );
    assert!(read(dir, OLD_SESSIONS).contains("\nstatus: superseded\n"));
    assert!(read(dir, NEW_SESSIONS)
        .contains("\nsupersedes: [20160220-keep-sessions-in-process-memory]\n"));
    assert!(
        read(dir, "doc/adr/20160304-send-reminder-emails-from-a-queue.md")
            .contains("\nstatus: proposed\n")
    );
    assert!(read(
        dir,
        "doc/adr/20160310-split-the-admin-ui-into-its-own-app.md"
    )
    .contains("\nstatus: draft\n"));

    let config = read(dir, "adrmap.toml");
    assert!(config.contains("[adr]\ndirs = [\"doc/adr\"]\n"), "{config}");

    adrmap(dir)
        .arg("check")
        .assert()
        .success()
        .stdout(predicate::str::contains("Checked 5 ADRs: no problems"));
    adrmap(dir).arg("build").assert().success();
    let page = read(
        dir,
        ".adrmap/out/adr/20160220-keep-sessions-in-process-memory/index.html",
    );
    assert!(
        page.contains("Superseded by <a href=\"../20160401-keep-sessions-in-redis/index.html\">"),
        "{page}"
    );
}

#[test]
fn adr_dir_file_names_the_folder() {
    let tmp = fixture("adr-tools-sample");
    let dir = tmp.path();
    fs::create_dir_all(dir.join("architecture")).unwrap();
    fs::rename(dir.join("doc/adr"), dir.join("architecture/decisions")).unwrap();
    fs::write(dir.join(".adr-dir"), "architecture/decisions\n").unwrap();
    adrmap(dir)
        .arg("migrate")
        .assert()
        .success()
        .stdout(predicate::str::contains(
            "architecture/decisions/0001-record-architecture-decisions.md → architecture/decisions/20160212-record-architecture-decisions.md\n",
        ));
    assert!(dir
        .join("architecture/decisions/20160401-keep-sessions-in-redis.md")
        .exists());
    assert!(read(dir, "adrmap.toml").contains("dirs = [\"architecture/decisions\"]\n"));
    assert!(dir.join(".adr-dir").exists());
    adrmap(dir).arg("check").assert().success();
}

#[test]
fn both_sources_need_from() {
    let tmp = fixture("adr-tools-sample");
    let dir = tmp.path();
    let l4b = "project:\n  name: Old\n  adrFolder: ./docs/adr\n";
    fs::write(dir.join(".log4brains.yml"), l4b).unwrap();
    let before = snapshot(dir);
    adrmap(dir)
        .arg("migrate")
        .assert()
        .failure()
        .stderr(predicate::str::contains(
            "both log4brains and adr-tools found, use --from",
        ));
    assert_eq!(snapshot(dir), before);

    adrmap(dir)
        .args(["migrate", "--from", "adr-tools"])
        .assert()
        .success();
    assert!(dir
        .join("doc/adr/20160212-record-architecture-decisions.md")
        .exists());
    assert_eq!(read(dir, ".log4brains.yml"), l4b);
    assert!(read(dir, "adrmap.toml").contains("dirs = [\"doc/adr\"]"));
}

#[test]
fn no_source_is_a_clear_error() {
    let tmp = TempDir::new().unwrap();
    // A `doc/adr` without numbered ADRs is not an adr-tools project.
    fs::create_dir_all(tmp.path().join("doc/adr")).unwrap();
    fs::write(tmp.path().join("doc/adr/README.md"), "# ADRs\n").unwrap();
    adrmap(tmp.path())
        .arg("migrate")
        .assert()
        .failure()
        .stderr(predicate::str::contains(
            "no log4brains (.log4brains.yml) or adr-tools (.adr-dir, doc/adr) project found",
        ));
}

#[test]
fn existing_config_needs_force() {
    let tmp = fixture("adr-tools-sample");
    let dir = tmp.path();
    fs::write(dir.join("adrmap.toml"), "[project]\nname = \"old\"\n").unwrap();
    let before = snapshot(dir);
    adrmap(dir)
        .arg("migrate")
        .assert()
        .failure()
        .stderr(predicate::str::contains("already migrated?"));
    assert_eq!(snapshot(dir), before);

    adrmap(dir).args(["migrate", "--force"]).assert().success();
    assert!(read(dir, "adrmap.toml").contains("dirs = [\"doc/adr\"]"));
    assert!(read(dir, NEW_SESSIONS).starts_with("---\n"));
}

#[test]
fn missing_date_is_skipped_and_clashes_get_a_number() {
    let tmp = fixture("adr-tools-edge-cases");
    let dir = tmp.path();
    let no_date = read(dir, "doc/adr/0003-use-redis-for-caching.md");
    adrmap(dir)
        .arg("migrate")
        .assert()
        .success()
        .stdout(predicate::str::contains(
            "doc/adr/0003-use-redis-for-caching.md: skipped: no `Date:` line",
        ))
        .stdout(predicate::str::contains(
            "Fix by hand:\n  doc/adr/0003-use-redis-for-caching.md: no `Date:` line\n",
        ))
        .stdout(predicate::str::contains(
            "Summary: 2 migrated, 1 skipped, 0 with warnings, 0 ignored, 2 renamed",
        ));
    assert_eq!(
        names(&dir.join("doc/adr")),
        [
            "0003-use-redis-for-caching.md",
            "20200101-use-kafka-2.md",
            "20200101-use-kafka.md",
        ]
    );
    assert_eq!(read(dir, "doc/adr/0003-use-redis-for-caching.md"), no_date);
    assert!(read(dir, "doc/adr/20200101-use-kafka-2.md").contains("\nstatus: rejected\n"));
}
