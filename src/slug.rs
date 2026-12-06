//! File-name slugs from ADR titles.

/// Turns a title into a lowercase ASCII slug: accents are transliterated
/// (`á` → `a`), every run of other characters becomes a single `-`, and there is
/// no leading or trailing `-`. The result is empty if the title has no letters or digits.
pub fn slugify(title: &str) -> String {
    let ascii = deunicode::deunicode(title).to_ascii_lowercase();
    let mut slug = String::with_capacity(ascii.len());
    for c in ascii.chars() {
        if c.is_ascii_alphanumeric() {
            slug.push(c);
        } else if !slug.is_empty() && !slug.ends_with('-') {
            slug.push('-');
        }
    }
    while slug.ends_with('-') {
        slug.pop();
    }
    slug
}

/// The names to try, in order, so a new file never overwrites another: `base`, then
/// `base-2`, `base-3`, ...
pub fn candidates(base: &str) -> impl Iterator<Item = String> + '_ {
    std::iter::once(base.to_string()).chain((2..).map(move |n| format!("{base}-{n}")))
}

#[cfg(test)]
mod tests {
    use super::{candidates, slugify};

    #[test]
    fn candidates_add_a_number_on_a_clash() {
        let names: Vec<String> = candidates("20260101-a").take(3).collect();
        assert_eq!(names, ["20260101-a", "20260101-a-2", "20260101-a-3"]);
    }

    #[test]
    fn lowercases_and_joins_words_with_dashes() {
        assert_eq!(slugify("Use Postgres"), "use-postgres");
    }

    #[test]
    fn transliterates_accents() {
        assert_eq!(slugify("Használjunk Postgrest"), "hasznaljunk-postgrest");
        assert_eq!(slugify("Árvíztűrő tükörfúrógép"), "arvizturo-tukorfurogep");
    }

    #[test]
    fn removes_punctuation() {
        assert_eq!(slugify("Use Postgres (v16)!"), "use-postgres-v16");
        assert_eq!(slugify("REST vs. gRPC: why?"), "rest-vs-grpc-why");
        assert_eq!(slugify("don't/can't"), "don-t-can-t");
    }

    #[test]
    fn collapses_whitespace_and_trims() {
        assert_eq!(slugify("  Use   Postgres \t now  "), "use-postgres-now");
        assert_eq!(slugify("--Use--Postgres--"), "use-postgres");
    }

    #[test]
    fn empty_when_nothing_is_left() {
        assert_eq!(slugify(""), "");
        assert_eq!(slugify("   "), "");
        assert_eq!(slugify("?!. -"), "");
    }
}
