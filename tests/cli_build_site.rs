//! The site layout: the sidebar timeline on every page, relative links, the active ADR.

use std::fs;
use std::path::Path;

use assert_cmd::Command;
use tempfile::TempDir;

/// (id, title, status, date), newest first.
const ADRS: &[(&str, &str, &str, &str)] = &[
    ("20261201-use-rust", "Use Rust", "accepted", "2026-12-01"),
    (
        "20261115-use-sqlite",
        "Use SQLite",
        "proposed",
        "2026-11-15",
    ),
    ("20261110-use-mysql", "Use MySQL", "rejected", "2026-11-10"),
    ("20261105-use-xml", "Use XML", "deprecated", "2026-11-05"),
    ("20251020-use-perl", "Use Perl", "superseded", "2025-10-20"),
    ("20251001-draft-idea", "Draft idea", "draft", "2025-10-01"),
];

fn project() -> TempDir {
    let tmp = TempDir::new().unwrap();
    fs::write(
        tmp.path().join("adrmap.toml"),
        "[project]\nname = \"demo\"\n",
    )
    .unwrap();
    let dir = tmp.path().join("docs/adr");
    fs::create_dir_all(&dir).unwrap();
    // Written oldest first, so the order on the page comes from the dates.
    for (id, title, status, date) in ADRS.iter().rev() {
        fs::write(
            dir.join(format!("{id}.md")),
            format!(
                "---\ntitle: {title}\nstatus: {status}\ndate: {date}\n---\n\nBody of {title}.\n"
            ),
        )
        .unwrap();
    }
    Command::cargo_bin("adrmap")
        .unwrap()
        .current_dir(tmp.path())
        .arg("build")
        .assert()
        .success();
    tmp
}

fn read(root: &Path, rel: &str) -> String {
    fs::read_to_string(root.join(".adrmap/out").join(rel)).unwrap()
}

/// The part of the page between `<nav id="sidebar"` and `</nav>`.
fn sidebar(html: &str) -> &str {
    let start = html.find("<nav id=\"sidebar\"").expect("sidebar");
    let end = start + html[start..].find("</nav>").expect("end of sidebar");
    &html[start..end]
}

fn assert_in_order(haystack: &str, needles: &[String]) {
    let mut pos = 0;
    for needle in needles {
        let found = haystack[pos..]
            .find(needle.as_str())
            .unwrap_or_else(|| panic!("`{needle}` missing or out of order in:\n{haystack}"));
        pos += found + needle.len();
    }
}

#[test]
fn index_sidebar_lists_every_adr_grouped_by_month() {
    let tmp = project();
    let index = read(tmp.path(), "index.html");
    let nav = sidebar(&index);

    let mut expected: Vec<String> = Vec::new();
    let mut month = "";
    for (id, title, status, date) in ADRS {
        let label = match &date[..7] {
            "2026-12" => "2026 December",
            "2026-11" => "2026 November",
            "2025-10" => "2025 October",
            other => panic!("unexpected month {other}"),
        };
        if label != month {
            expected.push(format!("<h2 class=\"timeline-month\">{label}</h2>"));
            month = label;
        }
        expected.push(format!("href=\"./adr/{id}/index.html\""));
        expected.push(format!("<span class=\"timeline-title\">{title}</span>"));
        expected.push(format!("<time datetime=\"{date}\">{date}</time>"));
        expected.push(format!("status-{status}\">{status}</span>"));
    }
    assert_in_order(nav, &expected);
    assert_eq!(nav.matches("timeline-month").count(), 3, "{nav}");
    assert!(
        !nav.contains("aria-current"),
        "no active ADR on the home page"
    );
}

#[test]
fn adr_page_sidebar_links_are_relative_and_marks_the_active_adr() {
    let tmp = project();
    let page = read(tmp.path(), "adr/20261110-use-mysql/index.html");
    let nav = sidebar(&page);

    for (id, ..) in ADRS {
        assert!(
            nav.contains(&format!("href=\"../../adr/{id}/index.html\"")),
            "{id} missing:\n{nav}"
        );
    }
    assert_eq!(nav.matches("aria-current=\"page\"").count(), 1, "{nav}");
    assert!(
        nav.contains("href=\"../../adr/20261110-use-mysql/index.html\" aria-current=\"page\""),
        "{nav}"
    );
    assert!(page.contains("<h1>Use MySQL</h1>"), "{page}");
    assert!(page.contains("<script src=\"../../assets/app.js\"></script>"));
    assert!(page.contains("<main id=\"content\""));
}

#[test]
fn home_page_shows_an_overview() {
    let tmp = project();
    let index = read(tmp.path(), "index.html");
    let main = &index[index.find("<main").unwrap()..];

    assert!(main.contains("<h1>demo</h1>"), "{main}");
    assert!(main.contains("6 architecture decision records"), "{main}");
    for status in [
        "draft",
        "proposed",
        "accepted",
        "rejected",
        "deprecated",
        "superseded",
    ] {
        assert!(
            main.contains(&format!(
                "status-{status}\">{status}</span> <span class=\"status-count\">1</span>"
            )),
            "{status} count missing:\n{main}"
        );
    }
    assert!(main.contains("href=\"./adr/20261201-use-rust/index.html\">Use Rust</a>"));
    assert!(index.contains("<script src=\"./assets/app.js\"></script>"));
}

#[test]
fn assets_are_embedded_with_status_colours() {
    let tmp = project();
    let js = read(tmp.path(), "assets/app.js");
    assert!(js.contains("history.pushState"), "client-side navigation");
    assert!(js.contains("popstate"));
    let css = read(tmp.path(), "assets/style.css");
    for status in [
        "draft",
        "proposed",
        "accepted",
        "rejected",
        "deprecated",
        "superseded",
    ] {
        assert!(css.contains(&format!("--status-{status}:")), "{status}");
        assert!(css.contains(&format!(".status-{status}")) || status == "draft");
    }
}
