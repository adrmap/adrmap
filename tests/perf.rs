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

/// Writes `count` ADRs (frontmatter, ~1 KB of Markdown and a code block each) into `root`.
fn generate_fixture(root: &Path, count: usize) {
    fs::write(
        root.join("adrmap.toml"),
        "[project]\nname = \"perf\"\n\n[adr]\ndirs = [\"docs/adr\"]\n",
    )
    .unwrap();
    let dir = root.join("docs/adr");
    fs::create_dir_all(&dir).unwrap();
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
        fs::write(dir.join(format!("{id}.md")), src).unwrap();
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
    let tmp = tempfile::TempDir::new().unwrap();
    generate_fixture(tmp.path(), ADR_COUNT);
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
    let pages = fs::read_dir(tmp.path().join(".adrmap/out/adr"))
        .map(|d| d.count())
        .unwrap_or(0);
    assert!(
        pages >= ADR_COUNT,
        "expected {ADR_COUNT} ADR pages, found {pages}"
    );

    let verdict = if elapsed <= LIMIT { "≤" } else { ">" };
    println!(
        "{ADR_COUNT} ADR build: {:.3} s {verdict} {} s ({})",
        elapsed.as_secs_f64(),
        LIMIT.as_secs(),
        bin.display()
    );
    assert!(
        elapsed <= LIMIT,
        "build of {ADR_COUNT} ADRs took {elapsed:?}, limit is {LIMIT:?}"
    );
}
