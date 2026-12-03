//! Performance gate: `adrmap build` of a 100-ADR project must take ≤ 1 s (PRD success criterion).
//!
//! Ignored by default, because timing a debug build means nothing. CI runs it against the release
//! binary:
//!
//! ```sh
//! cargo build --release
//! ADRMAP_BIN=target/release/adrmap cargo test --release --test perf -- --ignored --nocapture
//! ```
//!
//! Without `ADRMAP_BIN` it times the binary Cargo built for this test run.

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

const ADR_COUNT: usize = 100;
const LIMIT: Duration = Duration::from_secs(1);
const STATUSES: &[&str] = &[
    "draft",
    "proposed",
    "accepted",
    "rejected",
    "deprecated",
    "superseded",
];

/// Writes `count` ADRs (frontmatter, ~1 KB of Markdown and a code block each) into `root`. With
/// `packages`, a monorepo: the ADRs are spread over `docs/adr` and `packages/<name>/docs/adr`,
/// discovered (no `adr.dirs`), each superseding the previous one across packages.
fn generate_fixture(root: &Path, count: usize, packages: &[&str]) {
    let config = if packages.is_empty() {
        "[project]\nname = \"perf\"\n\n[adr]\ndirs = [\"docs/adr\"]\n"
    } else {
        "[project]\nname = \"perf\"\n"
    };
    fs::write(root.join("adrmap.toml"), config).unwrap();
    // Location i: `None` is the global docs/adr.
    let locations: Vec<Option<&str>> = std::iter::once(None)
        .chain(packages.iter().map(|p| Some(*p)))
        .collect();
    let location = |i: usize| locations[i % locations.len()];
    let dir_of = |package: Option<&str>| match package {
        Some(p) => root.join("packages").join(p).join("docs/adr"),
        None => root.join("docs/adr"),
    };
    for package in &locations {
        fs::create_dir_all(dir_of(*package)).unwrap();
    }
    for i in 0..count {
        let day = 1 + i % 28;
        let month = 1 + (i / 28) % 12;
        let id = format!("2026{month:02}{day:02}-decision-{i:03}");
        let mut src = format!(
            "---\ntitle: Decision number {i}\nstatus: {status}\ndate: 2026-{month:02}-{day:02}\n\
             tags: [perf, group-{group}]\ndeciders: [Alice, Bob]\n",
            status = STATUSES[i % STATUSES.len()],
            group = i % 7,
        );
        if i > 0 {
            let prev = format!(
                "2026{:02}{:02}-decision-{:03}",
                1 + ((i - 1) / 28) % 12,
                1 + (i - 1) % 28,
                i - 1
            );
            let prev = match location(i - 1) {
                Some(package) if location(i) != Some(package) => format!("{package}/{prev}"),
                _ => prev,
            };
            writeln!(src, "supersedes: [{prev}]").unwrap();
        }
        src.push_str("---\n\n## Context and Problem Statement\n\n");
        for _ in 0..4 {
            src.push_str(
                "We need to decide how the system handles this concern. The options differ in \
                 cost, operability and how well the team knows them. *Emphasis*, **strong** and \
                 a [link](https://adr.github.io/) keep the Markdown renderer honest.\n\n",
            );
        }
        src.push_str(
            "## Decision Outcome\n\n- Option A, because it is boring.\n- Not option B.\n\n",
        );
        src.push_str("```rust\nfn main() {\n    println!(\"decision {}\", 42);\n}\n```\n");
        fs::write(dir_of(location(i)).join(format!("{id}.md")), src).unwrap();
    }
}

fn adrmap_bin() -> PathBuf {
    match std::env::var_os("ADRMAP_BIN") {
        Some(bin) => fs::canonicalize(bin).expect("ADRMAP_BIN does not exist"),
        None => PathBuf::from(env!("CARGO_BIN_EXE_adrmap")),
    }
}

#[test]
#[ignore = "timing gate; run with --release -- --ignored"]
fn build_100_adrs_within_one_second() {
    time_build("", &[]);
}

#[test]
#[ignore = "timing gate; run with --release -- --ignored"]
fn build_100_adrs_in_several_packages_within_one_second() {
    time_build(
        ", monorepo of 4 locations",
        &["backend", "frontend", "infra"],
    );
}

/// Builds a generated project of [`ADR_COUNT`] ADRs and fails beyond [`LIMIT`].
fn time_build(label: &str, packages: &[&str]) {
    let tmp = tempfile::TempDir::new().unwrap();
    generate_fixture(tmp.path(), ADR_COUNT, packages);
    let bin = adrmap_bin();

    let start = Instant::now();
    let out = Command::new(&bin)
        .arg("build")
        .current_dir(tmp.path())
        .output()
        .unwrap();
    let elapsed = start.elapsed();

    assert!(
        out.status.success(),
        "adrmap build failed:\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let pages = count_pages(&tmp.path().join(".adrmap/out/adr"));
    assert_eq!(pages, ADR_COUNT, "expected {ADR_COUNT} ADR pages");

    let verdict = if elapsed <= LIMIT { "≤" } else { ">" };
    println!(
        "{ADR_COUNT} ADR build: {:.3} s {verdict} {} s{label} ({})",
        elapsed.as_secs_f64(),
        LIMIT.as_secs(),
        bin.display()
    );
    assert!(
        elapsed <= LIMIT,
        "build of {ADR_COUNT} ADRs{label} took {elapsed:?}, limit is {LIMIT:?}"
    );
}

/// The `index.html` files below `dir`: the ADR pages.
fn count_pages(dir: &Path) -> usize {
    fs::read_dir(dir)
        .map(|entries| {
            entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.is_dir())
                .map(|p| usize::from(p.join("index.html").is_file()) + count_pages(&p))
                .sum()
        })
        .unwrap_or(0)
}
