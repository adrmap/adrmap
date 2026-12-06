//! `adrmap check` runs the validation of `build` without writing anything.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Output;

use assert_cmd::Command;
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

fn run(dir: &Path, cmd: &str) -> (Option<i32>, String, String) {
    let Output {
        status,
        stdout,
        stderr,
    } = adrmap(dir).arg(cmd).output().unwrap();
    (
        status.code(),
        String::from_utf8_lossy(&stdout).into_owned(),
        String::from_utf8_lossy(&stderr).into_owned(),
    )
}

/// The diagnostic lines of stderr, without the final `error: …` summary.
fn diagnostics(stderr: &str) -> Vec<&str> {
    stderr
        .lines()
        .filter(|line| !line.starts_with("error: "))
        .collect()
}

#[test]
fn valid_project_has_no_problems() {
    let tmp = project();
    let (code, stdout, stderr) = run(tmp.path(), "check");
    assert_eq!(code, Some(0), "stderr: {stderr}");
    assert_eq!(stdout, "Checked 1 ADR: no problems\n");
    assert_eq!(stderr, "");
}

#[test]
fn monorepo_summary_counts_the_locations() {
    let tmp = TempDir::new().unwrap();
    for dir in ["docs/adr", "packages/api/docs/adr", "packages/web/docs/adr"] {
        let dir = tmp.path().join(dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("20200101-x.md"), VALID).unwrap();
    }
    fs::write(
        tmp.path().join("adrmap.toml"),
        "[project]\nname = \"Acme\"\n",
    )
    .unwrap();
    let (code, stdout, stderr) = run(tmp.path(), "check");
    assert_eq!(code, Some(0), "stderr: {stderr}");
    assert_eq!(stdout, "Checked 3 ADRs from 3 locations: no problems\n");
}

#[test]
fn unknown_status_fails() {
    let tmp = project();
    add(
        tmp.path(),
        "20200101-x.md",
        "---\ntitle: X\ndate: 2020-01-01\nstatus: foo\n---\n",
    );
    let (code, stdout, stderr) = run(tmp.path(), "check");
    assert_eq!(code, Some(1), "stderr: {stderr}");
    assert!(stdout.is_empty(), "nothing on stdout: {stdout}");
    assert!(
        stderr.contains(
            "docs/adr/20200101-x.md:4: unknown status \"foo\" (expected one of: draft, proposed, accepted, rejected, deprecated, superseded)"
        ),
        "{stderr}"
    );
    assert!(stderr.ends_with("error: 1 error in the ADRs\n"), "{stderr}");
}

#[test]
fn warnings_alone_pass() {
    let tmp = project();
    add(tmp.path(), "use-redis.md", VALID);
    add(
        tmp.path(),
        "20200102-y.md",
        &format!("{VALID}\n![](./img/nincs.png)\n"),
    );
    let (code, stdout, stderr) = run(tmp.path(), "check");
    assert_eq!(code, Some(0), "stderr: {stderr}");
    assert_eq!(stdout, "Checked 3 ADRs: 0 errors, 2 warnings\n");
    assert!(
        stderr.contains("docs/adr/use-redis.md: warning: file name `use-redis.md` does not follow the YYYYMMDD-slug.md pattern"),
        "{stderr}"
    );
    assert!(
        stderr.contains("docs/adr/20200102-y.md:8: warning: image not found: ./img/nincs.png"),
        "{stderr}"
    );
}

#[test]
fn config_errors_fail() {
    let tmp = project();
    fs::write(
        tmp.path().join("adrmap.toml"),
        "[project]\nname = \"Acme\"\nlogo = \"docs/nincs.svg\"\n",
    )
    .unwrap();
    let (code, _, stderr) = run(tmp.path(), "check");
    assert_eq!(code, Some(1), "stderr: {stderr}");
    assert!(
        stderr.contains("adrmap.toml: project.logo: file not found: docs/nincs.svg"),
        "{stderr}"
    );
}

#[test]
fn without_config_fails_like_build() {
    let tmp = TempDir::new().unwrap();
    let (code, _, check) = run(tmp.path(), "check");
    let (_, _, build) = run(tmp.path(), "build");
    assert_ne!(code, Some(0));
    assert!(check.contains("run: adrmap init"), "{check}");
    assert_eq!(check, build);
}

#[test]
fn writes_nothing() {
    let tmp = project();
    add(tmp.path(), "use-redis.md", VALID);
    run(tmp.path(), "check");
    assert!(!tmp.path().join(".adrmap").exists());

    fs::write(
        tmp.path().join("adrmap.toml"),
        "[project]\nname = \"Acme\"\n[build]\nout_dir = \"site\"\n",
    )
    .unwrap();
    run(tmp.path(), "check");
    assert!(!tmp.path().join("site").exists());
}

#[test]
fn same_diagnostics_as_build_in_the_same_order() {
    let tmp = project();
    add(tmp.path(), "use-redis.md", VALID);
    add(
        tmp.path(),
        "20200101-a.md",
        &VALID.replace("status: accepted", "status: foo"),
    );
    add(tmp.path(), "20200102-b.md", "# Just a heading\n");
    add(
        tmp.path(),
        "20200103-c.md",
        &VALID.replace("date: 2020-01-01", "date: 2020-02-31"),
    );

    let (check_code, _, check) = run(tmp.path(), "check");
    let (build_code, _, build) = run(tmp.path(), "build");
    assert_eq!(check_code, Some(1));
    assert_eq!(build_code, Some(1));
    assert_eq!(diagnostics(&check).len(), 4, "{check}");
    assert_eq!(diagnostics(&check), diagnostics(&build));
    assert!(check.ends_with("error: 3 errors in the ADRs\n"), "{check}");
    assert!(
        build.ends_with("error: 3 errors in the ADRs, the site was not built\n"),
        "{build}"
    );
}

#[test]
fn help_lists_check() {
    let output = adrmap(Path::new(".")).arg("--help").output().unwrap();
    let help = String::from_utf8_lossy(&output.stdout);
    assert!(
        help.lines()
            .any(|l| l.trim_start().starts_with("check ") && l.contains("without writing")),
        "{help}"
    );
}
