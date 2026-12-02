//! The client-side search index, generated at build time.
//!
//! The site is written out as `search-index.js` (`window.ADRMAP_INDEX = {...};`) and loaded with a
//! `<script>` tag, because `fetch` does not work from `file://`. `assets/app.js` feeds it to the
//! vendored MiniSearch. Every ADR carries its metadata too, so filters can work from the same index.

use pulldown_cmark::{Event, Parser, TagEnd};
use serde_json::{json, Value};

use crate::adr::Adr;

/// The search index: `{"adrs": [{id, title, status, date, tags, deciders, text}, ...]}`, in the
/// order of `adrs`. `text` is the body as plain text, without Markdown.
pub fn build_index(adrs: &[Adr]) -> Value {
    let adrs: Vec<Value> = adrs
        .iter()
        .map(|adr| {
            json!({
                "id": adr.id,
                "title": adr.title,
                "status": adr.status,
                "date": adr.date,
                "tags": adr.tags,
                "deciders": adr.deciders,
                "text": plain_text(&adr.body),
            })
        })
        .collect();
    json!({ "adrs": adrs })
}

/// The index as a script: `window.ADRMAP_INDEX = {...};`.
pub fn index_script(adrs: &[Adr]) -> String {
    format!("window.ADRMAP_INDEX = {};\n", build_index(adrs))
}

/// The text of a Markdown document: text and inline code, words of separate blocks separated by
/// whitespace. Markup, raw HTML, link targets and image URLs are dropped.
fn plain_text(markdown: &str) -> String {
    let mut out = String::new();
    for event in Parser::new_ext(markdown, crate::markdown::options()) {
        match event {
            Event::Text(text) | Event::Code(text) => out.push_str(&text),
            Event::SoftBreak | Event::HardBreak | Event::Rule | Event::End(TagEnd::TableCell) => {
                out.push(' ')
            }
            Event::End(
                TagEnd::Emphasis
                | TagEnd::Strong
                | TagEnd::Strikethrough
                | TagEnd::Superscript
                | TagEnd::Subscript
                | TagEnd::Link
                | TagEnd::Image,
            ) => {}
            // The end of a block.
            Event::End(_) => out.push('\n'),
            _ => {}
        }
    }
    // One space between words, one newline between blocks.
    out.lines()
        .map(|line| line.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    fn adr(id: &str, body: &str) -> Adr {
        let src = format!(
            "---\ntitle: Title of {id}\nstatus: accepted\ndate: 2026-12-01\ntags: [db, infra]\ndeciders: [Alice]\n---\n{body}"
        );
        Adr::parse(Path::new(&format!("docs/adr/{id}.md")), &src).unwrap()
    }

    #[test]
    fn plain_text_has_no_markdown() {
        let text = plain_text(
            "## Context\n\nWe use **Postgres** and _`sqlx`_, see [the docs](https://example.com).\n\n\
             - one\n- two\n\n| a | b |\n|---|---|\n| 1 | 2 |\n\n```rust\nfn main() {}\n```\n\n\
             <div>raw</div>\n\n![logo](logo.png)\n",
        );
        assert_eq!(
            text,
            "Context\nWe use Postgres and sqlx, see the docs.\none\ntwo\na b\n1 2\nfn main() {}\nlogo"
        );
        for markup in [
            "#", "*", "_", "`", "[", "](", "|", "https://", "<div>", "logo.png",
        ] {
            assert!(!text.contains(markup), "{markup:?} in {text:?}");
        }
    }

    #[test]
    fn index_has_every_adr_with_its_fields() {
        let adrs = [adr("a", "Body *a*.\n"), adr("b", "")];
        let index = build_index(&adrs);
        let entries = index["adrs"].as_array().unwrap();
        assert_eq!(entries.len(), 2);
        assert_eq!(
            entries[0],
            json!({
                "id": "a",
                "title": "Title of a",
                "status": "accepted",
                "date": "2026-12-01",
                "tags": ["db", "infra"],
                "deciders": ["Alice"],
                "text": "Body a.",
            })
        );
        assert_eq!(entries[1]["id"], "b");
        assert_eq!(entries[1]["text"], "");
    }

    #[test]
    fn script_assigns_the_index() {
        let script = index_script(&[adr("a", "")]);
        assert!(
            script.starts_with("window.ADRMAP_INDEX = {\"adrs\":[{"),
            "{script}"
        );
        assert!(script.ends_with("};\n"), "{script}");
    }
}
