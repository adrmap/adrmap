//! The fuzzy search of the site, in Rust: what the vendored MiniSearch 7.2
//! (`assets/vendor/minisearch.js`) does with the site's options (`SEARCH_OPTIONS` in
//! `assets/filter.js`: `fuzzy: 0.2, prefix: true, boost: {title: 3}, combineWith: "AND"`), and the
//! site's ranking on top of it (`rankResults`: title matches first).
//!
//! - Terms: the text split at runs of newlines, Unicode separators and punctuation, lowercased.
//! - Every query term matches index terms exactly (weight 1), as a prefix
//!   (`0.375 · len / (len + 0.3 · extra)`) and within an edit distance of
//!   `min(6, round(0.2 · len))` (`0.45 · len / (len + distance)`).
//! - A match scores BM25+ (k 1.2, b 0.7, d 0.5) per field, the title ×3. The field length is the
//!   number of distinct tokens, as in MiniSearch.
//! - Every query term must match (AND); a result's score is the sum, times the number of distinct
//!   query terms.
//!
//! Lengths count Unicode scalar values where JavaScript counts UTF-16 units, so a ranking may
//! differ outside the Basic Multilingual Plane; the parity tests hold it to the site's on the
//! fixture queries.

use std::collections::{BTreeMap, HashMap};
use std::ops::Bound;
use std::sync::LazyLock;

use regex::Regex;

use crate::site::search::IndexDoc;

/// MiniSearch's default tokenizer: `/[\n\r\p{Z}\p{P}]+/u`.
static SEPARATOR: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[\n\r\p{Z}\p{P}]+").unwrap());

/// The searched fields and their boosts, in MiniSearch's order.
const FIELDS: [f64; 2] = [3.0, 1.0];
const TITLE: usize = 0;
const TEXT: usize = 1;

/// MiniSearch's defaults.
const FUZZY: f64 = 0.2;
const MAX_FUZZY: usize = 6;
const PREFIX_WEIGHT: f64 = 0.375;
const FUZZY_WEIGHT: f64 = 0.45;
const BM25_K: f64 = 1.2;
const BM25_B: f64 = 0.7;
const BM25_D: f64 = 0.5;

/// How many characters a snippet shows around the match, on each side.
const SNIPPET_CONTEXT: usize = 80;
/// The longest snippet, in characters.
const SNIPPET_MAX: usize = 200;

/// One matching document.
#[derive(Debug, Clone, PartialEq)]
pub struct Hit {
    /// Its position in the searched documents.
    pub doc: usize,
    /// MiniSearch's score.
    pub score: f64,
    /// Whether a term matched in the title: these rank first.
    pub title_match: bool,
    /// The index terms that matched in the text, in the order they matched.
    pub text_terms: Vec<String>,
}

/// The terms of `text`: its tokens, lowercased, without empty ones.
pub fn terms(text: &str) -> Vec<String> {
    SEPARATOR
        .split(text)
        .filter(|t| !t.is_empty())
        .map(str::to_lowercase)
        .collect()
}

/// An inverted index of the title and the text of every document.
struct Index {
    /// term → per field: (document, term frequency), by document.
    postings: BTreeMap<String, [Vec<(usize, u32)>; 2]>,
    /// Per field: the length of every document (its distinct raw tokens, as MiniSearch counts).
    lengths: [Vec<f64>; 2],
    /// Per field: the average length.
    average: [f64; 2],
    count: usize,
}

impl Index {
    fn new(docs: &[IndexDoc]) -> Index {
        let mut postings: BTreeMap<String, [Vec<(usize, u32)>; 2]> = BTreeMap::new();
        let mut lengths = [Vec::new(), Vec::new()];
        for (i, doc) in docs.iter().enumerate() {
            for (field, value) in [&doc.title, &doc.text].into_iter().enumerate() {
                let mut distinct: Vec<&str> = SEPARATOR.split(value).collect();
                distinct.sort_unstable();
                distinct.dedup();
                lengths[field].push(distinct.len() as f64);
                for term in terms(value) {
                    let docs = &mut postings.entry(term).or_default()[field];
                    match docs.last_mut() {
                        Some((doc, freq)) if *doc == i => *freq += 1,
                        _ => docs.push((i, 1)),
                    }
                }
            }
        }
        let average = [TITLE, TEXT].map(|f| lengths[f].iter().sum::<f64>() / docs.len() as f64);
        Index {
            postings,
            lengths,
            average,
            count: docs.len(),
        }
    }

    /// The index terms one query term matches, with their weights: exact, then prefix, then
    /// fuzzy matches (`executeQuerySpec`).
    fn expand(&self, term: &str) -> Vec<(&str, f64)> {
        let len = term.chars().count();
        let mut matches = Vec::new();
        if let Some((exact, _)) = self.postings.get_key_value(term) {
            matches.push((exact.as_str(), 1.0));
        }
        let prefixed = self
            .postings
            .range::<str, _>((Bound::Included(term), Bound::Unbounded))
            .map(|(t, _)| t.as_str())
            .take_while(|t| t.starts_with(term))
            .filter(|t| *t != term);
        for t in prefixed {
            let t_len = t.chars().count() as f64;
            let extra = t_len - len as f64;
            matches.push((t, PREFIX_WEIGHT * t_len / (t_len + 0.3 * extra)));
        }
        let max = MAX_FUZZY.min((len as f64 * FUZZY).round() as usize);
        if max > 0 {
            let query: Vec<char> = term.chars().collect();
            for t in self.postings.keys() {
                if t.starts_with(term) {
                    continue; // exact or scored as a prefix match
                }
                if let Some(distance) = levenshtein(&query, t, max) {
                    let t_len = t.chars().count() as f64;
                    matches.push((t, FUZZY_WEIGHT * t_len / (t_len + distance as f64)));
                }
            }
        }
        matches
    }

    /// BM25+ of one field of one document (`calcBM25Score`).
    fn bm25(&self, freq: u32, matching: usize, field: usize, doc: usize) -> f64 {
        let n = self.count as f64;
        let m = matching as f64;
        let idf = (1.0 + (n - m + 0.5) / (m + 0.5)).ln();
        let freq = freq as f64;
        let norm = 1.0 - BM25_B + BM25_B * self.lengths[field][doc] / self.average[field];
        idf * (BM25_D + freq * (BM25_K + 1.0) / (freq + BM25_K * norm))
    }
}

/// A document's result so far: its score and the fields its matched terms are in.
#[derive(Default)]
struct Partial {
    score: f64,
    title_match: bool,
    text_terms: Vec<String>,
}

/// The documents matching every term of `query`, best first: title matches before the rest,
/// each by score, ties in document order. An empty query matches nothing.
pub fn search(docs: &[IndexDoc], query: &str) -> Vec<Hit> {
    let query_terms = terms(query);
    if query_terms.is_empty() {
        return Vec::new();
    }
    let index = Index::new(docs);
    let mut combined: Option<HashMap<usize, Partial>> = None;
    for term in &query_terms {
        let mut results: HashMap<usize, Partial> = HashMap::new();
        for (derived, weight) in index.expand(term) {
            let fields = &index.postings[derived];
            for (field, boost) in FIELDS.iter().enumerate() {
                for &(doc, freq) in &fields[field] {
                    let score = weight * boost * index.bm25(freq, fields[field].len(), field, doc);
                    let partial = results.entry(doc).or_default();
                    partial.score += score;
                    if field == TITLE {
                        partial.title_match = true;
                    } else if field == TEXT && !partial.text_terms.iter().any(|t| t == derived) {
                        partial.text_terms.push(derived.to_string());
                    }
                }
            }
        }
        combined = Some(match combined {
            None => results,
            // AND: only the documents every term matched, their scores summed.
            Some(mut previous) => results
                .into_iter()
                .filter_map(|(doc, next)| {
                    let mut partial = previous.remove(&doc)?;
                    partial.score += next.score;
                    partial.title_match |= next.title_match;
                    for t in next.text_terms {
                        if !partial.text_terms.contains(&t) {
                            partial.text_terms.push(t);
                        }
                    }
                    Some((doc, partial))
                })
                .collect(),
        });
    }
    // MiniSearch multiplies by the number of distinct query terms that matched: all of them.
    let mut distinct = query_terms.clone();
    distinct.sort_unstable();
    distinct.dedup();
    let quality = distinct.len() as f64;
    let mut hits: Vec<Hit> = combined
        .unwrap_or_default()
        .into_iter()
        .map(|(doc, p)| Hit {
            doc,
            score: p.score * quality,
            title_match: p.title_match,
            text_terms: p.text_terms,
        })
        .collect();
    hits.sort_by(|a, b| {
        b.title_match
            .cmp(&a.title_match)
            .then(b.score.total_cmp(&a.score))
            .then(a.doc.cmp(&b.doc))
    });
    hits
}

/// The edit distance of `a` and `b` if it is at most `max`.
fn levenshtein(a: &[char], b: &str, max: usize) -> Option<usize> {
    let b: Vec<char> = b.chars().collect();
    if a.len().abs_diff(b.len()) > max {
        return None;
    }
    let mut previous: Vec<usize> = (0..=a.len()).collect();
    let mut current = vec![0; a.len() + 1];
    for (i, cb) in b.iter().enumerate() {
        current[0] = i + 1;
        for (j, ca) in a.iter().enumerate() {
            let replace = previous[j] + usize::from(ca != cb);
            current[j + 1] = replace.min(previous[j + 1] + 1).min(current[j] + 1);
        }
        if current.iter().min().is_some_and(|&d| d > max) {
            return None;
        }
        std::mem::swap(&mut previous, &mut current);
    }
    Some(previous[a.len()]).filter(|&d| d <= max)
}

/// A short excerpt of `text` around the first word that is one of `terms` (lowercase): up to
/// [`SNIPPET_CONTEXT`] characters on each side, cut at whitespace, `…` where it is cut. Without
/// such a word, the start of the text.
pub fn snippet(text: &str, terms: &[String]) -> String {
    let chars: Vec<char> = text.chars().collect();
    // The first matching token, as a byte range, then as a character range.
    let mut found = None;
    let mut byte = 0;
    let separators = SEPARATOR.find_iter(text).map(|m| (m.start(), m.end()));
    for (start, end) in separators.chain([(text.len(), text.len())]) {
        let token = &text[byte..start];
        if !token.is_empty() && terms.contains(&token.to_lowercase()) {
            found = Some((byte, start));
            break;
        }
        byte = end;
    }
    let (first, last) = found.map_or((0, 0), |(start, end)| {
        (text[..start].chars().count(), text[..end].chars().count())
    });
    let mut from = first.saturating_sub(SNIPPET_CONTEXT);
    let mut to = (last + SNIPPET_CONTEXT).min(chars.len());
    // Whole words only: start after a space, end before one.
    if from > 0 {
        if let Some(space) = chars[from..first].iter().position(|c| c.is_whitespace()) {
            from += space + 1;
        }
    }
    if to < chars.len() {
        if let Some(space) = chars[last..to].iter().rposition(|c| c.is_whitespace()) {
            to = last + space;
        }
    }
    let mut out: String = chars[from..to]
        .iter()
        .map(|&c| if c.is_whitespace() { ' ' } else { c })
        .collect::<String>()
        .trim()
        .to_string();
    if from > 0 {
        out.insert(0, '…');
    }
    if to < chars.len() {
        out.push('…');
    }
    if out.chars().count() > SNIPPET_MAX {
        out = out.chars().take(SNIPPET_MAX - 1).collect::<String>() + "…";
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adr::Status;

    fn doc(id: &str, title: &str, text: &str) -> IndexDoc {
        IndexDoc {
            id: id.into(),
            package: None,
            title: title.into(),
            status: Status::Accepted,
            date: "2026-12-01".parse().unwrap(),
            tags: vec![],
            deciders: vec![],
            text: text.into(),
        }
    }

    fn docs() -> Vec<IndexDoc> {
        vec![
            doc(
                "pg",
                "Use PostgreSQL for the ledger",
                "We store entries in a relational database.",
            ),
            doc(
                "kafka",
                "Adopt Kafka as the event backbone",
                "Payments publish events; PostgreSQL keeps the outbox.",
            ),
            doc(
                "rest",
                "Expose a REST API",
                "Clients call the payments API over HTTP.",
            ),
            doc("empty", "Record decisions", ""),
        ]
    }

    fn ids(query: &str) -> Vec<String> {
        let docs = docs();
        search(&docs, query)
            .into_iter()
            .map(|h| docs[h.doc].id.clone())
            .collect()
    }

    #[test]
    fn tokenizes_at_unicode_separators_and_punctuation_lowercased() {
        assert_eq!(
            terms("Use PostgreSQL, not MySQL.\nÁrvíztűrő—tükörfúrógép (v2)"),
            [
                "use",
                "postgresql",
                "not",
                "mysql",
                "árvíztűrő",
                "tükörfúrógép",
                "v2"
            ]
        );
        // Symbols are not punctuation: MiniSearch keeps them in the word.
        assert_eq!(terms("C++ a+b"), ["c++", "a+b"]);
        assert!(terms(" ... ").is_empty());
    }

    #[test]
    fn levenshtein_stops_at_the_limit() {
        let q: Vec<char> = "postgrs".chars().collect();
        assert_eq!(levenshtein(&q, "postgres", 1), Some(1));
        assert_eq!(levenshtein(&q, "postgresql", 1), None);
        assert_eq!(levenshtein(&q, "postgresql", 3), Some(3));
        assert_eq!(levenshtein(&q, "postgrs", 0), Some(0));
        let q: Vec<char> = "kafka".chars().collect();
        assert_eq!(levenshtein(&q, "kafak", 2), Some(2));
        assert_eq!(levenshtein(&q, "ab", 2), None);
    }

    #[test]
    fn exact_prefix_and_fuzzy_matches() {
        assert_eq!(ids("postgresql"), ["pg", "kafka"]);
        assert_eq!(ids("postg"), ["pg", "kafka"]);
        // 10 letters: up to 2 edits.
        assert_eq!(ids("postgrsql"), ["pg", "kafka"]);
        assert_eq!(ids("kafla"), ["kafka"]);
        assert!(ids("oracle").is_empty());
        // Short terms get no fuzziness: round(0.2 · 2) = 0.
        assert!(ids("zz").is_empty());
    }

    #[test]
    fn the_fuzzy_distance_grows_with_the_term() {
        // 4 letters: 1 edit; 3 letters: 1 edit (round(0.6)); 2 letters: none.
        assert_eq!(ids("evnt"), ["kafka"]);
        assert_eq!(ids("apo"), ["rest"]);
        assert!(ids("ap").contains(&"rest".to_string()), "prefix");
    }

    #[test]
    fn a_title_match_ranks_above_a_text_match() {
        let docs = docs();
        let hits = search(&docs, "postgresql");
        assert!(hits[0].title_match);
        assert!(!hits[1].title_match);
        assert!(hits[0].score > hits[1].score);
        assert_eq!(hits[1].text_terms, ["postgresql"]);
        // Payments: only in texts.
        assert_eq!(ids("payments"), ["kafka", "rest"]);
    }

    #[test]
    fn every_term_must_match() {
        assert_eq!(ids("payments events"), ["kafka"]);
        assert_eq!(ids("payments api"), ["rest"]);
        assert!(ids("payments ledger").is_empty());
        assert!(ids("").is_empty());
        assert!(ids(" , ").is_empty());
    }

    #[test]
    fn an_exact_match_beats_prefix_and_fuzzy_matches() {
        let docs = vec![
            doc("exact", "event", ""),
            doc("prefix", "events", ""),
            doc("fuzzy", "evint", ""),
            doc("other", "nothing", ""),
        ];
        let hits = search(&docs, "event");
        let order: Vec<&str> = hits.iter().map(|h| docs[h.doc].id.as_str()).collect();
        assert_eq!(order.len(), 3, "{order:?}");
        assert_eq!(order[0], "exact");
    }

    #[test]
    fn snippet_shows_the_match_in_context_cut_at_words() {
        let text = format!(
            "{} the decision is PostgreSQL for everything {}",
            "lorem ipsum ".repeat(20),
            "dolor sit amet ".repeat(20)
        );
        let s = snippet(&text, &["postgresql".into()]);
        assert!(s.contains("PostgreSQL"), "{s}");
        assert!(s.starts_with('…') && s.ends_with('…'), "{s}");
        assert!(s.chars().count() <= SNIPPET_MAX, "{s}");
        // Whole words at both ends.
        let inner = s.trim_matches('…');
        assert!(
            ["lorem ", "ipsum "].iter().any(|w| inner.starts_with(w)),
            "{s}"
        );
        assert!(
            ["dolor", "sit", "amet"].iter().any(|w| inner.ends_with(w)),
            "{s}"
        );
    }

    #[test]
    fn snippet_of_a_short_text_or_without_a_match() {
        assert_eq!(
            snippet("We use Postgres.\nIt works.", &["postgres".into()]),
            "We use Postgres. It works."
        );
        assert_eq!(
            snippet("No match here.", &["kafka".into()]),
            "No match here."
        );
        let long = "word ".repeat(100);
        let s = snippet(&long, &[]);
        assert!(s.starts_with("word") && s.ends_with('…'), "{s}");
        assert!(s.chars().count() <= SNIPPET_MAX);
        assert_eq!(snippet("", &["x".into()]), "");
        // Non-ASCII text around the match.
        let s = snippet(
            &format!("{}árvíztűrő", "ő ".repeat(60)),
            &["árvíztűrő".into()],
        );
        assert!(s.ends_with("árvíztűrő") && s.starts_with('…'), "{s}");
    }
}
