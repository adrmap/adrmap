//! The client-side search index, generated at build time.
//!
//! The site is written out as `search-index.js` (`window.ADRMAP_INDEX = {...};`) and loaded with a
//! `<script>` tag, because `fetch` does not work from `file://`. `assets/app.js` feeds it to the
//! vendored MiniSearch. Every ADR carries its metadata too, so filters can work from the same index.

use std::collections::BTreeMap;

use chrono::NaiveDate;
use pulldown_cmark::{Event, Parser, TagEnd};
use serde::Serialize;
use serde_json::{json, Value};

use crate::adr::{Adr, Status};

/// One ADR as the search and the filters see it: the entries of the site's search index, and the
/// documents `adrmap mcp` searches and filters ([`crate::query`]). One struct for both, so they
/// cannot drift apart.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct IndexDoc {
    /// The key of the ADR: `backend/<id>` in a package, see [`crate::adr::AdrKey`].
    pub id: String,
    /// `None` (`null`) for a global ADR.
    pub package: Option<String>,
    pub title: String,
    pub status: Status,
    pub date: NaiveDate,
    pub tags: Vec<String>,
    pub deciders: Vec<String>,
    /// The body as plain text, without Markdown.
    pub text: String,
}

impl IndexDoc {
    pub fn new(adr: &Adr) -> IndexDoc {
        IndexDoc {
            id: adr.key().to_string(),
            package: adr.package.clone(),
            title: adr.title.clone(),
            status: adr.status,
            date: adr.date,
            tags: adr.tags.clone(),
            deciders: adr.deciders.clone(),
            text: plain_text(&adr.body),
        }
    }
}

/// The index documents of `adrs`, in their order.
pub fn index_docs(adrs: &[Adr]) -> Vec<IndexDoc> {
    adrs.iter().map(IndexDoc::new).collect()
}

/// The search index: `{"adrs": [IndexDoc, ...], "facets": ...}`, `adrs` in the order of `adrs`.
/// `facets` are the values the filters offer, see [`facets`].
pub fn build_index(adrs: &[Adr]) -> Value {
    json!({ "adrs": index_docs(adrs), "facets": facets(adrs) })
}

/// The number of ADRs per status, tag, decider and package: `{"status": {"accepted": 2},
/// "tags": {"db": 3}, "deciders": {"Alice": 1}, "package": {"backend": 2}}`, keys sorted.
/// An ADR listing a tag twice counts once; global ADRs count in no package.
pub fn facets(adrs: &[Adr]) -> Value {
    let mut package: BTreeMap<&str, usize> = BTreeMap::new();
    let mut status: BTreeMap<&str, usize> = BTreeMap::new();
    let mut tags: BTreeMap<&str, usize> = BTreeMap::new();
    let mut deciders: BTreeMap<&str, usize> = BTreeMap::new();
    for adr in adrs {
        *status.entry(adr.status.as_str()).or_default() += 1;
        if let Some(name) = adr.package.as_deref() {
            *package.entry(name).or_default() += 1;
        }
        count_distinct(&mut tags, &adr.tags);
        count_distinct(&mut deciders, &adr.deciders);
    }
    json!({ "status": status, "tags": tags, "deciders": deciders, "package": package })
}

fn count_distinct<'a>(counts: &mut BTreeMap<&'a str, usize>, values: &'a [String]) {
    for (i, value) in values.iter().enumerate() {
        if !values[..i].contains(value) {
            *counts.entry(value.as_str()).or_default() += 1;
        }
    }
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
        adr_with(id, "accepted", "[db, infra]", "[Alice]", body)
    }

    fn adr_with(id: &str, status: &str, tags: &str, deciders: &str, body: &str) -> Adr {
        let src = format!(
            "---\ntitle: Title of {id}\nstatus: {status}\ndate: 2026-12-01\ntags: {tags}\ndeciders: {deciders}\n---\n{body}"
        );
        Adr::parse(Path::new(&format!("docs/adr/{id}.md")), &src).unwrap()
    }

    #[test]
    fn facets_count_adrs_per_status_tag_and_decider() {
        let adrs = [
            adr_with("a", "accepted", "[db, infra]", "[Alice, Bob]", ""),
            adr_with("b", "proposed", "[db, db]", "[Bob]", ""),
            adr_with("c", "accepted", "[]", "[]", ""),
        ];
        assert_eq!(
            facets(&adrs),
            json!({
                "status": {"accepted": 2, "proposed": 1},
                "tags": {"db": 2, "infra": 1},
                "deciders": {"Alice": 1, "Bob": 2},
                "package": {},
            })
        );
        assert_eq!(build_index(&adrs)["facets"], facets(&adrs));
    }

    #[test]
    fn facets_of_no_adrs_are_empty() {
        assert_eq!(
            facets(&[]),
            json!({"status": {}, "tags": {}, "deciders": {}, "package": {}})
        );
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
                "package": null,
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
    fn packages_in_the_index_and_facets() {
        let mut a = adr("20261201-use-postgres", "");
        a.package = Some("backend".into());
        let mut b = adr("20261201-use-postgres", "");
        b.package = Some("frontend".into());
        let c = adr("20261101-global", "");
        let index = build_index(&[a, b, c]);
        let ids: Vec<&str> = index["adrs"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| e["id"].as_str().unwrap())
            .collect();
        assert_eq!(
            ids,
            [
                "backend/20261201-use-postgres",
                "frontend/20261201-use-postgres",
                "20261101-global"
            ]
        );
        assert_eq!(index["adrs"][0]["package"], "backend");
        assert_eq!(index["adrs"][2]["package"], Value::Null);
        assert_eq!(
            index["facets"]["package"],
            json!({"backend": 1, "frontend": 1})
        );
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
