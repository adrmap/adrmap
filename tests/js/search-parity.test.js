// node --test tests/js/*.test.js — the site's search and filters on the parity fixture.
//
// tests/fixtures/search-parity/: `index.json` is the search index of demo/ (the `adrs` of
// search-index.js), `queries.json` the searches and filters, `expected.json` what the site gives:
// the first 3 results of each search (MiniSearch with SEARCH_OPTIONS, ranked by rankResults,
// filtered by filterAdrs) and the ADRs of each filter. The Rust side (`parity` tests in
// src/query.rs) checks `index.json` against demo/ and its own results against `expected.json`.
//
// After changing demo/ or the search: UPDATE_PARITY=1 cargo test parity (writes index.json), then
// UPDATE_PARITY=1 node --test tests/js/search-parity.test.js (writes expected.json).
"use strict";
const test = require("node:test");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const MiniSearch = require(path.join(__dirname, "../../assets/vendor/minisearch.js"));
const F = require(path.join(__dirname, "../../assets/filter.js"));

const dir = path.join(__dirname, "../fixtures/search-parity");
const read = (name) => JSON.parse(fs.readFileSync(path.join(dir, name), "utf8"));
const index = { adrs: read("index.json") };
const queries = read("queries.json");

function filtersOf(filters) {
  return Object.assign(F.emptyFilters(), filters || {});
}

function siteResults() {
  const engine = new MiniSearch({ fields: F.SEARCH_FIELDS, searchOptions: F.SEARCH_OPTIONS });
  engine.addAll(index.adrs);
  return {
    searches: queries.searches.map(({ query, filters }) => {
      const allowed = new Set(F.filterAdrs(index, filtersOf(filters)).map((a) => a.id));
      const found = F.rankResults(engine.search(query)).filter((hit) => allowed.has(hit.id));
      return {
        query,
        filters: filters || {},
        total: found.length,
        top: found.slice(0, 3).map((hit) => hit.id),
      };
    }),
    filters: queries.filters.map((filters) => ({
      filters,
      ids: F.filterAdrs(index, filtersOf(filters)).map((a) => a.id),
    })),
  };
}

test("the site's search and filters give expected.json", () => {
  const actual = siteResults();
  const file = path.join(dir, "expected.json");
  if (process.env.UPDATE_PARITY) {
    fs.writeFileSync(file, JSON.stringify(actual, null, 2) + "\n");
  }
  assert.deepEqual(actual, JSON.parse(fs.readFileSync(file, "utf8")));
});

test("the fixture covers what the issue promises", () => {
  const { searches } = siteResults();
  const plain = (q) => searches.find((s) => s.query === q && !Object.keys(s.filters).length);
  // A typo and a prefix find the PostgreSQL ADR first, as the word does.
  for (const q of ["postgres", "postgrs", "postg"]) {
    assert.equal(plain(q).top[0], "20250616-build-the-core-as-a-modular-monolith", q);
  }
  assert.equal(plain("zzzzqqq").total, 0);
  assert.ok(searches.filter((s) => s.top.length === 3).length >= 15);
});

test("rankResults puts title matches first, keeping the score order", () => {
  const ranked = F.rankResults([
    { id: "a", score: 9, match: { kafka: ["text"] } },
    { id: "b", score: 5, match: { kafka: ["title", "text"] } },
    { id: "c", score: 3, match: { kafk: ["text"], kafka: ["title"] } },
  ]);
  assert.deepEqual(
    ranked.map((r) => [r.id, r.titleTerms]),
    [
      ["b", ["kafka"]],
      ["c", ["kafka"]],
      ["a", []],
    ],
  );
});
