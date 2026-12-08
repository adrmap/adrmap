//! Finding ADRs the way the site does: the metadata filters of `assets/filter.js` ([`Filters`]) and
//! the fuzzy search of the site's MiniSearch ([`search`]), both on the documents of the site's
//! search index ([`IndexDoc`]). `adrmap mcp` uses them; the parity tests
//! (`tests/fixtures/search-parity/`) check them against the JavaScript.

pub mod search;

use chrono::NaiveDate;
use serde::Deserialize;

use crate::adr::Status;
use crate::site::search::IndexDoc;

/// The metadata filters, as in `assets/filter.js`: values of one kind are alternatives (OR),
/// kinds combine with AND, an empty kind does not filter. `from` and `to` are inclusive.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Filters {
    /// The monorepo package; a global ADR has none, so it never matches.
    pub package: Vec<String>,
    pub status: Vec<Status>,
    pub tag: Vec<String>,
    pub decider: Vec<String>,
    pub from: Option<NaiveDate>,
    pub to: Option<NaiveDate>,
}

impl Filters {
    pub fn is_empty(&self) -> bool {
        self == &Filters::default()
    }

    /// Whether `doc` passes: `filterAdrs` of `assets/filter.js` for one ADR.
    pub fn matches(&self, doc: &IndexDoc) -> bool {
        any_of(&self.package, doc.package.as_slice())
            && any_of(&self.status, &[doc.status])
            && any_of(&self.tag, &doc.tags)
            && any_of(&self.decider, &doc.deciders)
            && self.from.is_none_or(|from| doc.date >= from)
            && self.to.is_none_or(|to| doc.date <= to)
    }
}

/// One list filter (`LISTS` in `assets/filter.js`): nothing wanted, or one of `values` wanted.
fn any_of<T: PartialEq>(wanted: &[T], values: &[T]) -> bool {
    wanted.is_empty() || wanted.iter().any(|w| values.contains(w))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn doc(id: &str, status: Status, date: &str, tags: &[&str], deciders: &[&str]) -> IndexDoc {
        IndexDoc {
            id: id.into(),
            package: None,
            title: id.into(),
            status,
            date: date.parse().unwrap(),
            tags: tags.iter().map(|t| t.to_string()).collect(),
            deciders: deciders.iter().map(|d| d.to_string()).collect(),
            text: String::new(),
        }
    }

    /// The index of `tests/js/filter.test.js`, plus a packaged ADR.
    fn docs() -> Vec<IndexDoc> {
        let mut e = doc("e", Status::Accepted, "2026-10-01", &[], &[]);
        e.package = Some("payments".into());
        vec![
            doc("a", Status::Accepted, "2026-12-10", &["db"], &["Alice"]),
            doc(
                "b",
                Status::Proposed,
                "2026-12-01",
                &["db", "infra"],
                &["Bob"],
            ),
            doc(
                "c",
                Status::Accepted,
                "2026-11-30",
                &["infra"],
                &["Alice", "Bob"],
            ),
            doc("d", Status::Rejected, "2026-11-01", &[], &[]),
            e,
        ]
    }

    fn ids(filters: Filters) -> Vec<String> {
        docs()
            .into_iter()
            .filter(|d| filters.matches(d))
            .map(|d| d.id)
            .collect()
    }

    fn strings(values: &[&str]) -> Vec<String> {
        values.iter().map(|v| v.to_string()).collect()
    }

    fn date(s: &str) -> Option<NaiveDate> {
        Some(s.parse().unwrap())
    }

    #[test]
    fn an_empty_filter_keeps_every_adr_in_order() {
        assert!(Filters::default().is_empty());
        assert_eq!(ids(Filters::default()), ["a", "b", "c", "d", "e"]);
    }

    #[test]
    fn values_of_one_kind_are_alternatives() {
        let status = |s: Vec<Status>| Filters {
            status: s,
            ..Filters::default()
        };
        assert_eq!(ids(status(vec![Status::Accepted])), ["a", "c", "e"]);
        assert_eq!(
            ids(status(vec![Status::Accepted, Status::Proposed])),
            ["a", "b", "c", "e"]
        );
        let tags = Filters {
            tag: strings(&["db", "infra"]),
            ..Filters::default()
        };
        assert_eq!(ids(tags), ["a", "b", "c"]);
        let deciders = Filters {
            decider: strings(&["Bob"]),
            ..Filters::default()
        };
        assert_eq!(ids(deciders), ["b", "c"]);
    }

    #[test]
    fn kinds_combine_with_and() {
        let f = Filters {
            status: vec![Status::Accepted],
            tag: strings(&["db"]),
            ..Filters::default()
        };
        assert_eq!(ids(f), ["a"]);
        let f = Filters {
            status: vec![Status::Accepted],
            decider: strings(&["Bob"]),
            tag: strings(&["infra"]),
            ..Filters::default()
        };
        assert_eq!(ids(f), ["c"]);
        let f = Filters {
            status: vec![Status::Rejected],
            tag: strings(&["db"]),
            ..Filters::default()
        };
        assert!(ids(f).is_empty());
    }

    #[test]
    fn the_date_range_includes_both_bounds() {
        let range = |from: Option<NaiveDate>, to: Option<NaiveDate>| Filters {
            from,
            to,
            ..Filters::default()
        };
        assert_eq!(
            ids(range(date("2026-11-30"), date("2026-12-01"))),
            ["b", "c"]
        );
        assert_eq!(ids(range(date("2026-12-01"), None)), ["a", "b"]);
        assert_eq!(ids(range(None, date("2026-11-01"))), ["d", "e"]);
        assert!(ids(range(date("2026-12-11"), None)).is_empty());
        let f = Filters {
            status: vec![Status::Accepted],
            from: date("2026-12-01"),
            ..Filters::default()
        };
        assert_eq!(ids(f), ["a"]);
    }

    #[test]
    fn a_package_never_matches_a_global_adr() {
        let f = |p: &[&str]| Filters {
            package: strings(p),
            ..Filters::default()
        };
        assert_eq!(ids(f(&["payments"])), ["e"]);
        assert!(ids(f(&["ledger"])).is_empty());
    }

    #[test]
    fn filters_read_from_json_like_filter_js() {
        let f: Filters = serde_json::from_str(
            r#"{"status": ["accepted"], "tag": ["db"], "from": "2026-11-01"}"#,
        )
        .unwrap();
        assert_eq!(
            f,
            Filters {
                status: vec![Status::Accepted],
                tag: strings(&["db"]),
                from: date("2026-11-01"),
                ..Filters::default()
            }
        );
    }
}

/// Parity with the site on `tests/fixtures/search-parity/` (see `tests/js/search-parity.test.js`):
/// the same index as the site's for demo/, the same first 3 search results and the same filtered
/// ADRs as `expected.json`, which the site's JavaScript gives.
#[cfg(test)]
mod parity {
    use std::fs;
    use std::path::{Path, PathBuf};

    use serde::Deserialize;
    use serde_json::Value;

    use super::search::search;
    use super::Filters;
    use crate::repo::Project;
    use crate::site::search::{index_docs, IndexDoc};

    const UPDATE: &str = "UPDATE_PARITY=1 cargo test parity, then \
        UPDATE_PARITY=1 node --test tests/js/search-parity.test.js";

    fn dir() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/search-parity")
    }

    fn read(name: &str) -> Value {
        serde_json::from_str(&fs::read_to_string(dir().join(name)).unwrap()).unwrap()
    }

    fn demo() -> Vec<IndexDoc> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("demo");
        index_docs(&Project::load(&root).unwrap().project.adrs)
    }

    #[derive(Deserialize)]
    struct Expected {
        searches: Vec<ExpectedSearch>,
        filters: Vec<ExpectedFilter>,
    }

    #[derive(Deserialize)]
    struct ExpectedSearch {
        query: String,
        filters: Filters,
        total: usize,
        top: Vec<String>,
    }

    #[derive(Deserialize)]
    struct ExpectedFilter {
        filters: Filters,
        ids: Vec<String>,
    }

    #[test]
    fn parity_index_is_the_demo_index() {
        let docs = serde_json::to_value(demo()).unwrap();
        if std::env::var_os("UPDATE_PARITY").is_some() {
            let json = serde_json::to_string_pretty(&docs).unwrap() + "\n";
            fs::write(dir().join("index.json"), json).unwrap();
        }
        assert!(
            read("index.json") == docs,
            "tests/fixtures/search-parity/index.json is not the index of demo/: run {UPDATE}"
        );
    }

    #[test]
    fn parity_searches_and_filters_match_the_site() {
        let docs = demo();
        let expected: Expected = serde_json::from_value(read("expected.json")).unwrap();
        assert!(!expected.searches.is_empty() && !expected.filters.is_empty());
        for case in &expected.searches {
            let found: Vec<&str> = search(&docs, &case.query)
                .into_iter()
                .map(|hit| &docs[hit.doc])
                .filter(|doc| case.filters.matches(doc))
                .map(|doc| doc.id.as_str())
                .collect();
            let top: Vec<&str> = found.iter().take(3).copied().collect();
            assert_eq!(
                (top, found.len()),
                (case.top.iter().map(String::as_str).collect(), case.total),
                "search {:?} {:?} (if the site changed: {UPDATE})",
                case.query,
                case.filters
            );
        }
        for case in &expected.filters {
            let ids: Vec<&str> = docs
                .iter()
                .filter(|doc| case.filters.matches(doc))
                .map(|doc| doc.id.as_str())
                .collect();
            assert_eq!(ids, case.ids, "filters {:?}", case.filters);
        }
    }
}
