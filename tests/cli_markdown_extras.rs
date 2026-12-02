//! Markdown extras on the built site: highlighted code, Mermaid, attachments, GFM, and the warning
//! for a missing attachment.

use std::fs;
use std::path::Path;

use assert_cmd::Command;
use predicates::prelude::*;
use tempfile::TempDir;

const PNG: &[u8] = b"\x89PNG\r\n\x1a\nnot really";

const EXTRAS: &str = "---
title: Use extras
status: accepted
date: 2026-12-02
---

## Code

```rust
fn main() {
    println!(\"hi\");
}
```

```mermaid
graph TD; A-->B
```

![arch](./img/arch.png)

[The spec](./files/spec.pdf)

| Option | Cost |
|--------|------|
| A      | low  |

- [x] decided
- [ ] announced

~~MySQL~~ Postgres[^why]

[^why]: Because of JSONB.
";

const PLAIN: &str = "---
title: Plain
status: accepted
date: 2026-12-01
---

No diagrams here.
";

fn adrmap(root: &Path) -> Command {
    let mut cmd = Command::cargo_bin("adrmap").unwrap();
    cmd.current_dir(root);
    cmd
}

fn project() -> TempDir {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();
    fs::write(root.join("adrmap.toml"), "[project]\nname = \"demo\"\n").unwrap();
    let dir = root.join("docs/adr");
    fs::create_dir_all(dir.join("img")).unwrap();
    fs::create_dir_all(dir.join("files")).unwrap();
    fs::write(dir.join("20261202-use-extras.md"), EXTRAS).unwrap();
    fs::write(dir.join("20261201-plain.md"), PLAIN).unwrap();
    fs::write(dir.join("img/arch.png"), PNG).unwrap();
    fs::write(dir.join("files/spec.pdf"), "%PDF-1.4").unwrap();
    fs::write(dir.join(".DS_Store"), "").unwrap();
    tmp
}

fn out(root: &Path, rel: &str) -> String {
    fs::read_to_string(root.join(".adrmap/out").join(rel)).unwrap()
}

#[test]
fn renders_code_mermaid_attachments_and_gfm() {
    let tmp = project();
    let root = tmp.path();
    adrmap(root)
        .arg("build")
        .assert()
        .success()
        .stderr(predicate::str::is_empty());

    let page = out(root, "adr/20261202-use-extras/index.html");
    // Highlighted at build time, with classes and no CDN.
    assert!(
        page.contains("<pre class=\"highlight\"><code class=\"language-rust\">"),
        "{page}"
    );
    assert!(page.contains("hl-storage"), "{page}");
    assert!(
        !page.contains("cdn") && !page.contains("https://unpkg"),
        "{page}"
    );
    // Mermaid source for the browser, and the script on this page only.
    assert!(
        page.contains("<pre class=\"mermaid\">graph TD; A--&gt;B\n</pre>"),
        "{page}"
    );
    assert!(
        page.contains("<script src=\"../../assets/mermaid.min.js\" defer></script>"),
        "{page}"
    );
    let plain = out(root, "adr/20261201-plain/index.html");
    assert!(!plain.contains("mermaid.min.js"), "{plain}");
    assert!(!out(root, "index.html").contains("mermaid.min.js"));
    let mermaid = fs::metadata(root.join(".adrmap/out/assets/mermaid.min.js")).unwrap();
    assert!(mermaid.len() > 1_000_000);
    // Attachments: copied next to the pages, links rewritten to reach them.
    assert!(
        page.contains("<img src=\"../img/arch.png\" alt=\"arch\""),
        "{page}"
    );
    assert!(
        page.contains("<a href=\"../files/spec.pdf\">The spec</a>"),
        "{page}"
    );
    assert_eq!(
        fs::read(root.join(".adrmap/out/adr/img/arch.png")).unwrap(),
        PNG
    );
    assert!(root.join(".adrmap/out/adr/files/spec.pdf").is_file());
    assert!(!root.join(".adrmap/out/adr/.DS_Store").exists());
    // GFM.
    assert!(page.contains("<table>"), "{page}");
    assert!(page.contains("type=\"checkbox\" checked=\"\""), "{page}");
    assert!(page.contains("<del>MySQL</del>"), "{page}");
    assert!(page.contains("class=\"footnote-definition\""), "{page}");
}

#[test]
fn no_mermaid_script_without_diagrams() {
    let tmp = project();
    let root = tmp.path();
    fs::write(
        root.join("docs/adr/20261202-use-extras.md"),
        EXTRAS.replace("```mermaid", "```text"),
    )
    .unwrap();
    adrmap(root).arg("build").assert().success();
    assert!(!root.join(".adrmap/out/assets/mermaid.min.js").exists());
    assert!(!out(root, "adr/20261202-use-extras/index.html").contains("mermaid.min.js"));
}

#[test]
fn missing_attachment_is_a_warning() {
    let tmp = project();
    let root = tmp.path();
    fs::write(
        root.join("docs/adr/20261202-use-extras.md"),
        EXTRAS.replace("./img/arch.png", "./img/nincs.png"),
    )
    .unwrap();
    adrmap(root)
        .arg("build")
        .assert()
        .success()
        .stderr(predicate::str::contains(
            "docs/adr/20261202-use-extras.md:19: warning: image not found: ./img/nincs.png",
        ));
    assert!(root
        .join(".adrmap/out/adr/20261202-use-extras/index.html")
        .is_file());
}
