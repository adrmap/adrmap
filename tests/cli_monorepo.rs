//! Monorepos: ADR directories discovered in every `docs/adr` of the repository, one package per
//! directory, all on one site.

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

fn write(path: &Path, content: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, content).unwrap();
}

fn read(dir: &Path, rel: &str) -> String {
    fs::read_to_string(dir.join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))
}

fn adr(title: &str, date: &str, supersedes: &str) -> String {
    format!("---\ntitle: {title}\nstatus: accepted\ndate: {date}\nsupersedes: [{supersedes}]\n---\n\nBody of {title}.\n")
}

/// `docs/adr` (1 ADR), `packages/backend/docs/adr` (2), `packages/frontend/docs/adr` (1, same
/// stem as a backend ADR, superseding a backend ADR), and an ignored `node_modules/x/docs/adr`.
fn monorepo() -> TempDir {
    let tmp = TempDir::new().unwrap();
    let dir = tmp.path();
    write(&dir.join("adrmap.toml"), "[project]\nname = \"mono\"\n");
    write(&dir.join(".gitignore"), "node_modules\n");
    write(
        &dir.join("docs/adr/20261001-use-adrs.md"),
        &adr("Use ADRs", "2026-10-01", ""),
    );
    write(
        &dir.join("packages/backend/docs/adr/20261101-use-mysql.md"),
        &adr("Use MySQL", "2026-11-01", ""),
    );
    write(
        &dir.join("packages/backend/docs/adr/20261201-use-postgres.md"),
        &adr("Backend uses Postgres", "2026-12-01", ""),
    );
    write(
        &dir.join("packages/frontend/docs/adr/20261201-use-postgres.md"),
        &adr(
            "Frontend uses Postgres",
            "2026-12-01",
            "backend/20261101-use-mysql",
        ),
    );
    write(&dir.join("packages/backend/docs/adr/img/arch.png"), "png");
    write(
        &dir.join("node_modules/x/docs/adr/20261115-vendored.md"),
        &adr("Vendored decision", "2026-11-15", ""),
    );
    tmp
}

#[test]
fn build_puts_every_package_on_one_site() {
    let tmp = monorepo();
    let dir = tmp.path();
    adrmap(dir)
        .arg("build")
        .assert()
        .success()
        .stdout(predicate::str::contains("Rendered 4 ADRs from 3 locations"));

    let out = dir.join(".adrmap/out");
    for page in [
        "adr/20261001-use-adrs/index.html",
        "adr/backend/20261101-use-mysql/index.html",
        "adr/backend/20261201-use-postgres/index.html",
        "adr/frontend/20261201-use-postgres/index.html",
        "adr/backend/img/arch.png",
    ] {
        assert!(out.join(page).is_file(), "{page} missing");
    }
    assert!(!out.join("adr/20261115-vendored").exists());

    let index = read(&out, "index.html");
    assert!(!index.contains("Vendored decision"), "{index}");
    // Badges on package ADRs only.
    assert!(index.contains(
        "<li data-id=\"backend/20261101-use-mysql\"><a class=\"timeline-link\" href=\"./adr/backend/20261101-use-mysql/index.html\">"
    ));
    let entry = |id: &str| {
        let start = index.find(&format!("<li data-id=\"{id}\">")).unwrap();
        let end = start + index[start..].find("</li>").unwrap();
        index[start..end].to_string()
    };
    assert!(entry("backend/20261101-use-mysql").contains("<span class=\"package\">backend</span>"));
    assert!(
        entry("frontend/20261201-use-postgres").contains("<span class=\"package\">frontend</span>")
    );
    assert!(!entry("20261001-use-adrs").contains("class=\"package\""));

    // The search index: keys as ids, the package, and the package facet.
    let script = read(&out, "search-index.js");
    let json = script
        .strip_prefix("window.ADRMAP_INDEX = ")
        .and_then(|s| s.strip_suffix(";\n"))
        .unwrap();
    let index: serde_json::Value = serde_json::from_str(json).unwrap();
    assert_eq!(
        index["facets"]["package"],
        serde_json::json!({"backend": 2, "frontend": 1})
    );
    let ids: Vec<&str> = index["adrs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a["id"].as_str().unwrap())
        .collect();
    assert!(ids.contains(&"frontend/20261201-use-postgres"), "{ids:?}");
    let global = index["adrs"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["id"] == "20261001-use-adrs")
        .unwrap();
    assert_eq!(global["package"], serde_json::Value::Null);
}

#[test]
fn cross_package_supersedes_links_both_ways() {
    let tmp = monorepo();
    let dir = tmp.path();
    adrmap(dir).arg("build").assert().success();
    let frontend = read(
        dir,
        ".adrmap/out/adr/frontend/20261201-use-postgres/index.html",
    );
    assert!(
        frontend.contains(
            "<dt>Supersedes</dt>\n        <dd><a href=\"../../../adr/backend/20261101-use-mysql/index.html\">Use MySQL</a></dd>"
        ),
        "{frontend}"
    );
    assert!(frontend.contains("<dt>Package</dt>"));
    assert!(frontend.contains("href=\"../../../index.html?package=frontend\""));
    // Sidebar and assets are reached through the deeper root.
    assert!(frontend.contains("href=\"../../../assets/style.css\""));
    assert!(frontend.contains("aria-current=\"page\""));

    let mysql = read(dir, ".adrmap/out/adr/backend/20261101-use-mysql/index.html");
    assert!(
        mysql.contains(
            "Superseded by <a href=\"../../../adr/frontend/20261201-use-postgres/index.html\">Frontend uses Postgres</a>."
        ),
        "{mysql}"
    );
}

#[test]
fn unknown_package_or_stem_in_supersedes_is_a_validation_error() {
    let tmp = monorepo();
    let dir = tmp.path();
    write(
        &dir.join("packages/frontend/docs/adr/20261202-a.md"),
        &adr(
            "A",
            "2026-12-02",
            "backend/20990101-nincs, nincs/20261101-use-mysql",
        ),
    );
    adrmap(dir)
        .arg("build")
        .assert()
        .failure()
        .stderr(predicate::str::contains(
            "packages/frontend/docs/adr/20261202-a.md:5: supersedes unknown ADR backend/20990101-nincs",
        ))
        .stderr(predicate::str::contains(
            "supersedes unknown ADR nincs/20261101-use-mysql (there is no package `nincs`)",
        ));
}

#[test]
fn new_with_package_writes_into_its_directory_and_supersedes_across_packages() {
    let tmp = monorepo();
    let dir = tmp.path();
    adrmap(dir)
        .args([
            "new",
            "Use GraphQL",
            "--package",
            "frontend",
            "--date",
            "2026-12-03",
            "--supersedes",
            "backend/20261201-use-postgres",
            "--no-edit",
        ])
        .assert()
        .success()
        .stdout("packages/frontend/docs/adr/20261203-use-graphql.md\n");
    let new = read(dir, "packages/frontend/docs/adr/20261203-use-graphql.md");
    assert!(
        new.contains("supersedes: [backend/20261201-use-postgres]"),
        "{new}"
    );
    let old = read(dir, "packages/backend/docs/adr/20261201-use-postgres.md");
    assert!(old.contains("status: superseded"), "{old}");

    adrmap(dir).arg("build").assert().success();
    let page = read(
        dir,
        ".adrmap/out/adr/frontend/20261203-use-graphql/index.html",
    );
    assert!(page.contains("Backend uses Postgres</a>"), "{page}");
    let old_page = read(
        dir,
        ".adrmap/out/adr/backend/20261201-use-postgres/index.html",
    );
    assert!(
        old_page.contains("Superseded by <a href=\"../../../adr/frontend/20261203-use-graphql/index.html\">Use GraphQL</a>."),
        "{old_page}"
    );

    adrmap(dir)
        .args(["new", "X", "--package", "nincs", "--no-edit"])
        .assert()
        .failure()
        .stderr(predicate::str::contains(
            "unknown package `nincs`, packages: backend, frontend",
        ));
}

#[test]
fn status_and_supersede_resolve_package_references() {
    let tmp = monorepo();
    let dir = tmp.path();
    adrmap(dir)
        .args(["status", "use-postgres", "rejected"])
        .assert()
        .failure()
        .stderr(predicate::str::contains(
            "candidates: backend/20261201-use-postgres, frontend/20261201-use-postgres",
        ));
    adrmap(dir)
        .args(["status", "frontend/use-postgres", "proposed"])
        .assert()
        .success();
    assert!(
        read(dir, "packages/frontend/docs/adr/20261201-use-postgres.md")
            .contains("status: proposed")
    );

    // Within a package the plain stem is written.
    adrmap(dir)
        .args(["supersede", "backend/mysql", "backend/use-postgres"])
        .assert()
        .success()
        .stdout("backend/20261201-use-postgres supersedes backend/20261101-use-mysql\n");
    let postgres = read(dir, "packages/backend/docs/adr/20261201-use-postgres.md");
    assert!(
        postgres.contains("supersedes: [20261101-use-mysql]"),
        "{postgres}"
    );
    adrmap(dir).arg("build").assert().success();
}

#[test]
fn configured_dirs_or_packages_turn_discovery_off() {
    let tmp = monorepo();
    let dir = tmp.path();
    write(&dir.join("adrmap.toml"), "[adr]\ndirs = [\"docs/adr\"]\n");
    adrmap(dir)
        .arg("build")
        .assert()
        .success()
        .stdout(predicate::str::contains("Rendered 1 ADR to"));

    write(
        &dir.join("adrmap.toml"),
        "[[adr.packages]]\nname = \"api\"\ndir = \"packages/backend/docs/adr\"\n",
    );
    adrmap(dir)
        .arg("build")
        .assert()
        .success()
        .stdout(predicate::str::contains("Rendered 2 ADRs to"));
    assert!(dir
        .join(".adrmap/out/adr/api/20261101-use-mysql/index.html")
        .is_file());
}

#[test]
fn init_in_a_monorepo_writes_only_the_config() {
    let tmp = monorepo();
    let dir = tmp.path();
    fs::remove_file(dir.join("adrmap.toml")).unwrap();
    adrmap(dir)
        .arg("init")
        .assert()
        .success()
        .stdout(predicate::str::contains(
            "Found 3 ADR directories (discovered on every build):\n  docs/adr\n  packages/backend/docs/adr (package backend)\n  packages/frontend/docs/adr (package frontend)\n",
        ));
    let config = read(dir, "adrmap.toml");
    assert!(!config.contains("dirs"), "{config}");
    assert_eq!(fs::read_dir(dir.join("docs/adr")).unwrap().count(), 1);
    adrmap(dir)
        .arg("build")
        .assert()
        .success()
        .stdout(predicate::str::contains("Rendered 4 ADRs from 3 locations"));
}

#[test]
fn single_package_repo_keeps_its_urls() {
    let tmp = TempDir::new().unwrap();
    let dir = tmp.path();
    // An adrmap.toml without dirs: discovery finds only docs/adr.
    write(&dir.join("adrmap.toml"), "");
    write(
        &dir.join("docs/adr/20261101-use-mysql.md"),
        &adr("Use MySQL", "2026-11-01", ""),
    );
    write(
        &dir.join("docs/adr/20261201-use-postgres.md"),
        &adr("Use Postgres", "2026-12-01", "20261101-use-mysql"),
    );
    adrmap(dir)
        .arg("build")
        .assert()
        .success()
        .stdout(predicate::str::contains("Rendered 2 ADRs to"));
    let out = dir.join(".adrmap/out");
    assert!(out.join("adr/20261101-use-mysql/index.html").is_file());
    let page = read(&out, "adr/20261201-use-postgres/index.html");
    assert!(page.contains("<a href=\"../20261101-use-mysql/index.html\">Use MySQL</a>"));
    assert!(page.contains("href=\"../../assets/style.css\""));
    assert!(!page.contains("class=\"package\""));
    assert!(read(&out, "search-index.js").contains("\"id\":\"20261201-use-postgres\""));
}
