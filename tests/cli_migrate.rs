//! `adrmap migrate` on the log4brains fixtures in `tests/fixtures/`.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use assert_cmd::Command;
use predicates::prelude::*;
use tempfile::TempDir;

const WIKI: &str = "docs/adr/20200102-publish-the-adrs-with-a-wiki.md";
const SITE: &str = "docs/adr/20200105-publish-the-adrs-as-a-static-website.md";
const POSTGRES: &str = "docs/adr/20200110-use-postgresql.md";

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

/// The part of a log4brains ADR below the title and the metadata list.
fn l4b_body(src: &str) -> &str {
    let mut pos = 0;
    for line in src.split_inclusive('\n') {
        let t = line.trim();
        if !(t.is_empty() || t.starts_with("# ") || t.starts_with("- ") || t.starts_with("* ")) {
            break;
        }
        pos += line.len();
    }
    &src[pos..]
}

#[test]
fn dry_run_writes_nothing_and_reports_every_file() {
    let tmp = fixture("log4brains-sample");
    let before = snapshot(tmp.path());
    adrmap(tmp.path())
        .args(["migrate", "--dry-run"])
        .assert()
        .success()
        .stdout(predicate::str::contains("Dry run: nothing is written."))
        .stdout(predicate::str::contains(
            "docs/adr/20200101-use-markdown-architectural-decision-records.md\n  title:      Use Markdown Architectural Decision Records\n  status:     accepted\n  date:       2020-01-01\n  tags:       doc, process\n  deciders:   Alice Example, Bob Example\n",
        ))
        .stdout(predicate::str::contains(
            "warning: no `Date`, using the date of the file name: 2020-01-10",
        ))
        .stdout(predicate::str::contains("docs/adr/index.md: ignored"))
        .stdout(predicate::str::contains("adrmap.toml to be created:"))
        .stdout(predicate::str::contains(
            "dirs = [\"docs/adr\"]\n  \n  [[adr.packages]]\n  name = \"backend\"\n  dir = \"packages/backend/adr\"\n",
        ))
        .stdout(predicate::str::contains(
            "Summary: 5 migrated, 0 skipped, 1 with warnings, 2 ignored",
        ));
    assert_eq!(snapshot(tmp.path()), before);
}

#[test]
fn migrate_converts_the_sample_and_it_builds() {
    let tmp = fixture("log4brains-sample");
    let dir = tmp.path();
    let before = snapshot(dir);
    adrmap(dir)
        .arg("migrate")
        .assert()
        .success()
        .stdout(predicate::str::contains(
            "Created adrmap.toml, renamed .log4brains.yml to .log4brains.yml.bak",
        ));

    assert_eq!(
        read(dir, WIKI),
        "---\n\
         title: Publish the ADRs with a wiki\n\
         status: superseded\n\
         date: 2020-01-02\n\
         tags: [doc]\n\
         deciders: [Alice Example]\n\
         supersedes: []\n\
         ---\n\
         \n\
         ## Context and Problem Statement\n\
         \n\
         The ADRs should be easy to read for everyone, not only for developers.\n\
         \n\
         ## Decision Outcome\n\
         \n\
         Chosen option: copy the ADRs to the company wiki by hand.\n"
    );
    assert!(read(dir, SITE).starts_with(
        "---\n\
         title: Publish the ADRs as a static website\n\
         status: accepted\n\
         date: 2020-01-05\n\
         tags: [doc, ci]\n\
         deciders: [Alice Example, Carol Example]\n\
         supersedes: [20200102-publish-the-adrs-with-a-wiki]\n\
         ---\n\
         \n\
         Technical Story: the wiki copies were always out of date.\n"
    ));
    assert!(read(dir, POSTGRES).contains("date: 2020-01-10\n"));

    // Every ADR starts with a frontmatter; the rest of the body is unchanged, byte for byte.
    for (rel, old) in &before {
        let name = rel.file_name().unwrap().to_str().unwrap();
        if !name.ends_with(".md") || name == "index.md" || name == "template.md" {
            continue;
        }
        let old = String::from_utf8(old.clone()).unwrap();
        let new = fs::read_to_string(dir.join(rel)).unwrap();
        assert!(new.starts_with("---\ntitle: "), "{}", rel.display());
        let (_, body) = new[4..].split_once("\n---\n\n").unwrap();
        assert_eq!(body, l4b_body(&old), "{}", rel.display());
    }
    for unchanged in ["docs/adr/index.md", "docs/adr/template.md"] {
        assert_eq!(
            fs::read(dir.join(unchanged)).unwrap(),
            before[Path::new(unchanged)]
        );
    }

    assert!(!dir.join(".log4brains.yml").exists());
    assert_eq!(
        fs::read(dir.join(".log4brains.yml.bak")).unwrap(),
        before[Path::new(".log4brains.yml")]
    );
    let config = read(dir, "adrmap.toml");
    assert!(config.contains("name = \"Acme Platform\""), "{config}");
    // The log4brains package names carry over: its ADRs are the ADRs of package `backend`.
    assert!(
        config.contains(
            "dirs = [\"docs/adr\"]\n\n[[adr.packages]]\nname = \"backend\"\ndir = \"packages/backend/adr\"\n"
        ),
        "{config}"
    );

    adrmap(dir).arg("build").assert().success();
    let page = read(
        dir,
        ".adrmap/out/adr/20200102-publish-the-adrs-with-a-wiki/index.html",
    );
    assert!(
        page.contains("Superseded by <a href=\"../20200105-publish-the-adrs-as-a-static-website/index.html\">"),
        "{page}"
    );
    let backend = read(
        dir,
        ".adrmap/out/adr/backend/20200201-expose-a-rest-api/index.html",
    );
    assert!(
        backend.contains("<span class=\"package\">backend</span>"),
        "{backend}"
    );
}

#[test]
fn second_run_is_refused_without_force() {
    let tmp = fixture("log4brains-sample");
    let dir = tmp.path();
    adrmap(dir).arg("migrate").assert().success();
    let after = snapshot(dir);
    adrmap(dir)
        .arg("migrate")
        .assert()
        .failure()
        .stderr(predicate::str::contains("already migrated?"));
    adrmap(dir)
        .args(["migrate", "--dry-run"])
        .assert()
        .failure();
    assert_eq!(snapshot(dir), after);
}

#[test]
fn force_migrates_despite_an_existing_config() {
    let tmp = fixture("log4brains-sample");
    let dir = tmp.path();
    fs::write(dir.join("adrmap.toml"), "[project]\nname = \"old\"\n").unwrap();
    adrmap(dir).args(["migrate", "--force"]).assert().success();
    assert!(read(dir, "adrmap.toml").contains("Acme Platform"));
    assert!(read(dir, WIKI).starts_with("---\n"));
}

#[test]
fn unknown_status_and_missing_date_are_skipped_and_listed() {
    let tmp = fixture("log4brains-edge-cases");
    let dir = tmp.path();
    let kafka = read(dir, "adr/20200101-use-kafka.md");
    let redis = read(dir, "adr/use-redis.md");
    adrmap(dir)
        .arg("migrate")
        .assert()
        .success()
        .stdout(predicate::str::contains(
            "Fix by hand:\n  adr/20200101-use-kafka.md: unknown status `in progress`",
        ))
        .stdout(predicate::str::contains(
            "  adr/use-redis.md: no `Date`, and the file name has no YYYYMMDD- prefix\n",
        ))
        .stdout(predicate::str::contains(
            "Summary: 1 migrated, 2 skipped, 0 with warnings, 0 ignored",
        ));
    assert_eq!(read(dir, "adr/20200101-use-kafka.md"), kafka);
    assert_eq!(read(dir, "adr/use-redis.md"), redis);
    assert!(read(dir, "adr/20200103-use-grpc.md").starts_with(
        "---\ntitle: Use gRPC\nstatus: accepted\ndate: 2020-01-03\ntags: []\ndeciders: [Dave Example]\nsupersedes: []\n---\n\nBody of the gRPC decision.\n"
    ));
}

#[test]
fn not_a_log4brains_project() {
    let tmp = TempDir::new().unwrap();
    adrmap(tmp.path())
        .arg("migrate")
        .assert()
        .failure()
        .stderr(predicate::str::contains("cannot read .log4brains.yml"));
}
