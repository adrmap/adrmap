//! Theming from adrmap.toml: name, logo, favicon, primary colour; and the dark mode markup.

use std::fs;
use std::path::Path;

use assert_cmd::Command;
use tempfile::TempDir;

fn adrmap(dir: &Path) -> Command {
    let mut cmd = Command::cargo_bin("adrmap").unwrap();
    cmd.current_dir(dir);
    cmd
}

/// A project made by `adrmap init`, with `config` as its adrmap.toml and a logo in docs/.
fn project(config: &str) -> TempDir {
    let tmp = TempDir::new().unwrap();
    adrmap(tmp.path()).arg("init").assert().success();
    fs::write(tmp.path().join("adrmap.toml"), config).unwrap();
    fs::write(tmp.path().join("docs/logo.svg"), "<svg>acme</svg>").unwrap();
    tmp
}

fn read(dir: &Path, rel: &str) -> String {
    fs::read_to_string(dir.join(".adrmap/out").join(rel)).unwrap()
}

#[test]
fn name_logo_and_primary_color_on_every_page() {
    let tmp = project(
        "[project]\nname = \"Acme Platform\"\nlogo = \"docs/logo.svg\"\n\
         [theme]\nprimary_color = \"#e4572e\"\n",
    );
    adrmap(tmp.path()).arg("build").assert().success();

    assert_eq!(read(tmp.path(), "assets/logo.svg"), "<svg>acme</svg>");
    let index = read(tmp.path(), "index.html");
    assert!(index.contains("<title>Acme Platform</title>"), "{index}");
    assert!(
        index.contains(
            "<img class=\"site-logo\" src=\"./assets/logo.svg\" alt=\"\">Acme Platform</a>"
        ),
        "{index}"
    );
    // Without a favicon the logo is the tab icon.
    assert!(
        index.contains("<link rel=\"icon\" href=\"./assets/logo.svg\">"),
        "{index}"
    );
    assert!(index.contains(":root { --primary: #e4572e; }"), "{index}");

    let adr = fs::read_dir(tmp.path().join(".adrmap/out/adr"))
        .unwrap()
        .map(|e| e.unwrap().path().join("index.html"))
        .find(|p| p.is_file())
        .unwrap();
    let page = fs::read_to_string(adr).unwrap();
    assert!(page.contains(" – Acme Platform</title>"), "{page}");
    // Relative, so it works from file:// too.
    assert!(page.contains("src=\"../../assets/logo.svg\""), "{page}");
}

#[test]
fn defaults_builtin_favicon_no_logo_no_color() {
    let tmp = project("[project]\nname = \"demo\"\n");
    adrmap(tmp.path()).arg("build").assert().success();
    let index = read(tmp.path(), "index.html");
    assert!(
        index.contains("<link rel=\"icon\" href=\"./assets/favicon.svg\">"),
        "{index}"
    );
    assert!(read(tmp.path(), "assets/favicon.svg").starts_with("<svg"));
    assert!(!index.contains("site-logo"), "{index}");
    assert!(!index.contains("--primary"), "{index}");
    assert!(!tmp.path().join(".adrmap/out/assets/logo.svg").exists());
}

#[test]
fn own_favicon_is_copied() {
    let tmp = project("[project]\nlogo = \"docs/logo.svg\"\nfavicon = \"docs/icon.PNG\"\n");
    fs::write(tmp.path().join("docs/icon.PNG"), "png").unwrap();
    adrmap(tmp.path()).arg("build").assert().success();
    let index = read(tmp.path(), "index.html");
    assert!(
        index.contains("<link rel=\"icon\" href=\"./assets/favicon.png\">"),
        "{index}"
    );
    assert_eq!(read(tmp.path(), "assets/favicon.png"), "png");
}

#[test]
fn dark_mode_script_runs_before_the_stylesheet() {
    let tmp = project("");
    adrmap(tmp.path()).arg("build").assert().success();
    let index = read(tmp.path(), "index.html");
    let script = index
        .find("localStorage.getItem(\"adrmap-theme\")")
        .unwrap();
    let css = index.find("assets/style.css").unwrap();
    assert!(script < css, "the theme is set before the CSS loads");
    assert!(index.contains("<select id=\"theme\""), "{index}");
    let css = read(tmp.path(), "assets/style.css");
    assert!(css.contains(":root[data-theme=\"dark\"]"));
    assert!(css.contains("@media (prefers-color-scheme: dark)"));
}

/// Runs `build`, expects exit 1 with `expected` on stderr and nothing written.
fn build_fails_with(dir: &Path, expected: &str) {
    let output = adrmap(dir).arg("build").output().unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(1), "stderr: {stderr}");
    assert!(
        stderr.contains(expected),
        "expected {expected:?} in:\n{stderr}"
    );
    assert!(!dir.join(".adrmap/out").exists(), "no output written");
}

#[test]
fn missing_logo_fails_the_build() {
    let tmp = project("[project]\nlogo = \"docs/nincs.svg\"\n");
    build_fails_with(
        tmp.path(),
        "adrmap.toml: project.logo: file not found: docs/nincs.svg",
    );
}

#[test]
fn missing_favicon_fails_the_build() {
    let tmp = project("[project]\nfavicon = \"nincs.ico\"\n");
    build_fails_with(
        tmp.path(),
        "adrmap.toml: project.favicon: file not found: nincs.ico",
    );
}

#[test]
fn invalid_primary_color_fails_the_build() {
    let tmp = project("[theme]\nprimary_color = \"orange\"\n");
    build_fails_with(
        tmp.path(),
        "adrmap.toml: theme.primary_color: invalid colour \"orange\" (expected #rgb or #rrggbb)",
    );
}
