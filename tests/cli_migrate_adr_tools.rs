//! `adrmap migrate` on the adr-tools fixtures in `tests/fixtures/`.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use assert_cmd::Command;
use predicates::prelude::*;
use tempfile::TempDir;

const OLD_SESSIONS: &str = "doc/adr/20160220-keep-sessions-in-process-memory.md";
const NEW_SESSIONS: &str = "doc/adr/20160401-keep-sessions-in-redis.md";
const QUEUE: &str = "doc/adr/20160304-send-reminder-emails-from-a-queue.md";
/// `0006-send-reminders-in-a-daily-batch.md` has no `Date:` line: in a git repository it gets
/// the date of its first commit (see [`commit_all`]).
const BATCH: &str = "doc/adr/20160502-send-reminders-in-a-daily-batch.md";

/// The ADRs of `adr-tools-sample` after the migration in a git repository.
const MIGRATED: [&str; 6] = [
    "20160212-record-architecture-decisions",
    "20160220-keep-sessions-in-process-memory",
    "20160304-send-reminder-emails-from-a-queue",
    "20160310-split-the-admin-ui-into-its-own-app",
    "20160401-keep-sessions-in-redis",
    "20160502-send-reminders-in-a-daily-batch",
];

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

/// Every file under `dir` but `.git` (relative path → content).
fn snapshot(dir: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    fn walk(root: &Path, dir: &Path, out: &mut BTreeMap<PathBuf, Vec<u8>>) {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.ends_with(".git") {
                continue;
            }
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

/// `git init` and one commit of every file, dated 2016-05-02.
fn commit_all(dir: &Path) {
    let git = |args: &[&str]| {
        let status = std::process::Command::new("git")
            .current_dir(dir)
            .args(["-c", "user.name=Test", "-c", "user.email=test@example.com"])
            .args(["-c", "commit.gpgsign=false"])
            .args(args)
            .env("GIT_AUTHOR_DATE", "2016-05-02T10:00:00Z")
            .env("GIT_COMMITTER_DATE", "2016-05-02T10:00:00Z")
            .status()
            .unwrap();
        assert!(status.success(), "git {args:?}");
    };
    git(&["init", "-q"]);
    git(&["add", "-A"]);
    git(&["commit", "-q", "-m", "ADRs"]);
}

fn today() -> String {
    chrono::Local::now().format("%Y-%m-%d").to_string()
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
            "doc/adr/0003-send-reminder-emails-from-a-queue.md → doc/adr/20160304-send-reminder-emails-from-a-queue.md\n  title:      Send reminder emails from a queue\n  status:     proposed\n  date:       2016-03-04\n  tags:       -\n  deciders:   -\n  links:      3 rewritten to the new names\n",
        ))
        .stdout(predicate::str::contains(format!(
            "  links:      1 rewritten to the new name\n  warning: no `Date:` line: date missing, using today ({})\n",
            today()
        )))
        .stdout(predicate::str::contains("not found").not())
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
            "Summary: 6 migrated, 0 skipped, 2 with warnings, 0 ignored, 6 renamed, 5 links rewritten",
        ));
    assert_eq!(snapshot(tmp.path()), before);
}

#[test]
fn migrate_renames_converts_and_checks_clean() {
    let tmp = fixture("adr-tools-sample");
    let dir = tmp.path();
    commit_all(dir);
    let before = snapshot(dir);
    adrmap(dir)
        .arg("migrate")
        .assert()
        .success()
        .stdout(predicate::str::contains("Created adrmap.toml\n"))
        .stdout(predicate::str::contains(
            "  warning: no `Date:` line: date taken from git history (2016-05-02)\n",
        ));

    let expected: Vec<String> = MIGRATED.iter().map(|id| format!("{id}.md")).collect();
    assert_eq!(names(&dir.join("doc/adr")), expected);

    // `0001-x.md` → `20160212-x.md` in a link: `[..](0001-x.md`, `[..](./0001-x.md#a`, `[1]: 0001-x.md`.
    let renamed = |text: &str| {
        let mut text = text.to_string();
        for (i, id) in MIGRATED.iter().enumerate() {
            let old = format!("{:04}-{}.md", i + 1, id.split_once('-').unwrap().1);
            for link in ["](", "](./", "]: "] {
                text = text.replace(&format!("{link}{old}"), &format!("{link}{id}.md"));
            }
        }
        text
    };

    // Every ADR starts with a frontmatter; the title, `Date:` and `## Status` are gone from the
    // body, and the rest (from `## Context` on) is unchanged, byte for byte, but for the links to
    // the renamed ADRs.
    for (rel, old) in before.iter().filter(|(rel, _)| rel.starts_with("doc/adr")) {
        let old = String::from_utf8(old.clone()).unwrap();
        let name = rel.file_name().unwrap().to_str().unwrap();
        let number: usize = name[..4].parse().unwrap();
        let new_name = format!("{}.md", MIGRATED[number - 1]);
        let new = read(dir, &format!("doc/adr/{new_name}"));
        assert!(new.starts_with("---\ntitle: "), "{new_name}");
        let (_, body) = new[4..].split_once("\n---\n\n").unwrap();
        let context = &body[body.find("## Context").unwrap()..];
        assert_eq!(
            context,
            renamed(&old[old.find("## Context").unwrap()..]),
            "{new_name}"
        );
        assert!(!body.contains("Date:") && !body.contains("## Status"));
    }

    // No link to an old name is left; external links and links to other files are unchanged.
    let old_link = regex::Regex::new(r"(\]\(|\]\(\./|\]: )0[0-9]{3}-").unwrap();
    for id in MIGRATED {
        let text = read(dir, &format!("doc/adr/{id}.md"));
        assert!(!old_link.is_match(&text), "{id}: {text}");
    }
    let queue = read(dir, QUEUE);
    assert!(queue.contains("(see [ADR 1](20160212-record-architecture-decisions.md))"));
    assert!(queue.contains("([sessions](./20160220-keep-sessions-in-process-memory.md#context))"));
    assert!(queue.contains(
        "[adr-tools example](https://github.com/npryce/adr-tools/blob/master/doc/adr/0001-record-architecture-decisions.md)"
    ));
    assert!(queue.contains("[ADR index](../README.md)"));
    assert!(
        read(dir, NEW_SESSIONS).ends_with("\n[old]: 20160220-keep-sessions-in-process-memory.md\n")
    );

    // `Amends` / `Amended by` stay in the body, where `## Status` was, with the new names.
    assert!(queue.contains(
        "---\n\nAmended by [6. Send reminders in a daily batch](20160502-send-reminders-in-a-daily-batch.md)\n\n## Context\n"
    ));
    let batch = read(dir, BATCH);
    assert!(batch.contains("\ndate: 2016-05-02\n"), "{batch}");
    assert!(batch.contains(
        "---\n\nAmends [3. Send reminder emails from a queue](20160304-send-reminder-emails-from-a-queue.md)\n\n## Context\n"
    ));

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
        .stdout(predicate::str::contains("Checked 6 ADRs: no problems"));
    adrmap(dir).arg("build").assert().success();
    let page = read(
        dir,
        ".adrmap/out/adr/20160304-send-reminder-emails-from-a-queue/index.html",
    );
    for href in [
        "../20160502-send-reminders-in-a-daily-batch/index.html",
        "../20160212-record-architecture-decisions/index.html",
        "../20160220-keep-sessions-in-process-memory/index.html#context",
    ] {
        assert!(page.contains(&format!("href=\"{href}\"")), "{href}: {page}");
    }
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
fn missing_date_without_git_is_today_and_clashes_get_a_number() {
    let tmp = fixture("adr-tools-edge-cases");
    let dir = tmp.path();
    let today = today();
    let no_date = format!("{}-use-redis-for-caching.md", today.replace('-', ""));
    adrmap(dir)
        .arg("migrate")
        .assert()
        .success()
        .stdout(predicate::str::contains(format!(
            "doc/adr/0003-use-redis-for-caching.md → doc/adr/{no_date}\n"
        )))
        .stdout(predicate::str::contains(format!(
            "  warning: no `Date:` line: date missing, using today ({today})\n"
        )))
        .stdout(predicate::str::contains(
            "Summary: 3 migrated, 0 skipped, 1 with warnings, 0 ignored, 3 renamed",
        ));
    assert_eq!(
        names(&dir.join("doc/adr")),
        [
            "20200101-use-kafka-2.md".to_string(),
            "20200101-use-kafka.md".to_string(),
            no_date.clone(),
        ]
    );
    assert!(read(dir, &format!("doc/adr/{no_date}")).contains(&format!("\ndate: {today}\n")));
    assert!(read(dir, "doc/adr/20200101-use-kafka-2.md").contains("\nstatus: rejected\n"));
    adrmap(dir).arg("check").assert().success();
}
