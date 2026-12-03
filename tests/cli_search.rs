//! The client-side search: `build` writes the search index and the search engine next to the pages.

use std::fs;

use assert_cmd::Command;
use tempfile::TempDir;

/// (id, title, body)
const ADRS: &[(&str, &str, &str)] = &[
    (
        "20261201-use-postgres",
        "Use Postgres",
        "We need a **relational** database.\n",
    ),
    (
        "20261202-use-kafka-for-events",
        "Use Kafka for events",
        "Events go to `Kafka`.\n",
    ),
    (
        "20261203-adopt-rust",
        "Adopt Rust",
        "## Context\n\nLow *latency* matters, see [benchmarks](https://example.com/bench).\n",
    ),
];

fn build() -> TempDir {
    let tmp = TempDir::new().unwrap();
    fs::write(
        tmp.path().join("adrmap.toml"),
        "[project]\nname = \"demo\"\n",
    )
    .unwrap();
    let dir = tmp.path().join("docs/adr");
    fs::create_dir_all(&dir).unwrap();
    for (id, title, body) in ADRS {
        fs::write(
            dir.join(format!("{id}.md")),
            format!("---\ntitle: {title}\nstatus: accepted\ndate: {}-{}-{}\ntags: [demo]\n---\n\n{body}", &id[..4], &id[4..6], &id[6..8]),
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

fn read(tmp: &TempDir, rel: &str) -> String {
    fs::read_to_string(tmp.path().join(".adrmap/out").join(rel)).unwrap()
}

#[test]
fn build_writes_the_search_index_with_every_adr() {
    let tmp = build();
    let script = read(&tmp, "search-index.js");
    let json = script
        .strip_prefix("window.ADRMAP_INDEX = ")
        .and_then(|s| s.strip_suffix(";\n"))
        .unwrap_or_else(|| panic!("not an index script: {script}"));
    let index: serde_json::Value = serde_json::from_str(json).unwrap();
    let adrs = index["adrs"].as_array().unwrap();
    assert_eq!(adrs.len(), ADRS.len());
    for (id, title, _) in ADRS {
        let adr = adrs
            .iter()
            .find(|a| a["id"] == *id)
            .unwrap_or_else(|| panic!("{id} missing: {script}"));
        assert_eq!(adr["title"], *title);
        assert_eq!(adr["status"], "accepted");
        assert_eq!(adr["tags"], serde_json::json!(["demo"]));
        assert!(adr["date"].is_string());
        assert!(adr["deciders"].is_array());
    }
    let rust = adrs.iter().find(|a| a["title"] == "Adopt Rust").unwrap();
    assert_eq!(
        rust["text"],
        "Context\nLow latency matters, see benchmarks."
    );
}

#[test]
fn every_page_loads_the_search_with_relative_paths() {
    let tmp = build();
    let engine = read(&tmp, "assets/vendor/minisearch.js");
    assert!(engine.contains("MiniSearch"));
    assert!(read(&tmp, "assets/app.js").contains("ADRMAP_INDEX"));

    let index = read(&tmp, "index.html");
    assert!(
        index.contains("<script src=\"./search-index.js\" defer></script>"),
        "{index}"
    );
    assert!(index.contains("<script src=\"./assets/vendor/minisearch.js\" defer></script>"));
    assert!(index.contains("<input id=\"search\""), "{index}");

    let page = read(&tmp, "adr/20261203-adopt-rust/index.html");
    assert!(
        page.contains("<script src=\"../../search-index.js\" defer></script>"),
        "{page}"
    );
    assert!(
        page.contains("<li data-id=\"20261201-use-postgres\">"),
        "{page}"
    );
}

#[test]
fn build_writes_filter_facets_and_links_tags_to_the_filtered_view() {
    let tmp = build();
    let script = read(&tmp, "search-index.js");
    let json = script
        .strip_prefix("window.ADRMAP_INDEX = ")
        .and_then(|s| s.strip_suffix(";\n"))
        .unwrap();
    let index: serde_json::Value = serde_json::from_str(json).unwrap();
    assert_eq!(
        index["facets"],
        serde_json::json!({"status": {"accepted": 3}, "tags": {"demo": 3}, "deciders": {}, "package": {}})
    );
    assert!(read(&tmp, "assets/filter.js").contains("filterAdrs"));

    let home = read(&tmp, "index.html");
    // Before app.js, which uses it; hidden until app.js shows it.
    let filter_js = home
        .find("<script src=\"./assets/filter.js\"></script>")
        .unwrap();
    assert!(filter_js < home.find("assets/app.js").unwrap(), "{home}");
    assert!(home.contains("<div class=\"filters\" hidden>"), "{home}");

    let page = read(&tmp, "adr/20261203-adopt-rust/index.html");
    assert!(
        page.contains("<a class=\"tag\" href=\"../../index.html?tag=demo\">demo</a>"),
        "{page}"
    );
}
