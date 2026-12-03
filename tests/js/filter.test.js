// node --test tests/js/*.test.js — the pure filter functions of assets/filter.js.
"use strict";
const test = require("node:test");
const assert = require("node:assert/strict");
const path = require("node:path");
const F = require(path.join(__dirname, "../../assets/filter.js"));

const index = {
  adrs: [
    { id: "a", status: "accepted", date: "2026-12-10", tags: ["db"], deciders: ["Alice"] },
    { id: "b", status: "proposed", date: "2026-12-01", tags: ["db", "infra"], deciders: ["Bob"] },
    {
      id: "c",
      status: "accepted",
      date: "2026-11-30",
      tags: ["infra"],
      deciders: ["Alice", "Bob"],
    },
    { id: "d", status: "rejected", date: "2026-11-01", tags: [], deciders: [] },
  ],
};

function ids(filters) {
  return F.filterAdrs(index, Object.assign(F.emptyFilters(), filters)).map((a) => a.id);
}

test("an empty filter keeps every ADR, in index order", () => {
  assert.deepEqual(ids({}), ["a", "b", "c", "d"]);
  assert.ok(F.isEmpty(F.emptyFilters()));
});

test("values of one kind are alternatives (OR)", () => {
  assert.deepEqual(ids({ status: ["accepted"] }), ["a", "c"]);
  assert.deepEqual(ids({ status: ["accepted", "proposed"] }), ["a", "b", "c"]);
  assert.deepEqual(ids({ tag: ["db", "infra"] }), ["a", "b", "c"]);
  assert.deepEqual(ids({ decider: ["Bob"] }), ["b", "c"]);
});

test("kinds combine with AND", () => {
  assert.deepEqual(ids({ status: ["accepted"], tag: ["db"] }), ["a"]);
  assert.deepEqual(ids({ status: ["accepted"], decider: ["Bob"], tag: ["infra"] }), ["c"]);
  assert.deepEqual(ids({ status: ["rejected"], tag: ["db"] }), []);
});

test("the date range includes both bounds", () => {
  assert.deepEqual(ids({ from: "2026-11-30", to: "2026-12-01" }), ["b", "c"]);
  assert.deepEqual(ids({ from: "2026-12-01" }), ["a", "b"]);
  assert.deepEqual(ids({ to: "2026-11-01" }), ["d"]);
  assert.deepEqual(ids({ from: "2026-12-11" }), []);
  assert.deepEqual(ids({ status: ["accepted"], from: "2026-12-01" }), ["a"]);
});

test("filters round-trip through the query string", () => {
  const filters = F.parseFilters(
    "?status=accepted&tag=db&tag=infra&decider=Alice+Smith&from=2026-11-01&x=1",
  );
  assert.deepEqual(filters, {
    package: [],
    status: ["accepted"],
    tag: ["db", "infra"],
    decider: ["Alice Smith"],
    from: "2026-11-01",
    to: "",
  });
  assert.equal(
    F.toQuery(filters),
    "?status=accepted&tag=db&tag=infra&decider=Alice+Smith&from=2026-11-01",
  );
  assert.equal(F.toQuery(F.emptyFilters()), "");
  assert.ok(!F.isEmpty(filters));
});

test("parsing drops duplicates, empty values and malformed dates", () => {
  assert.deepEqual(F.parseFilters("?tag=db&tag=db&tag=&from=yesterday&to=2026-12-01"), {
    package: [],
    status: [],
    tag: ["db"],
    decider: [],
    from: "",
    to: "2026-12-01",
  });
});

test("the package filter keeps only that package's ADRs, never global ones", () => {
  const mono = {
    adrs: [
      { id: "backend/x", package: "backend", status: "accepted", date: "2026-12-01" },
      { id: "frontend/x", package: "frontend", status: "accepted", date: "2026-12-01" },
      { id: "g", package: null, status: "accepted", date: "2026-12-01" },
    ],
  };
  const pick = (filters) =>
    F.filterAdrs(mono, Object.assign(F.emptyFilters(), filters)).map((a) => a.id);
  assert.deepEqual(pick({ package: ["backend"] }), ["backend/x"]);
  assert.deepEqual(pick({ package: ["backend", "frontend"] }), ["backend/x", "frontend/x"]);
  assert.deepEqual(pick({}), ["backend/x", "frontend/x", "g"]);
  assert.equal(F.toQuery(F.parseFilters("?package=backend")), "?package=backend");
});

test("facet options are alphabetical, statuses in lifecycle order", () => {
  assert.deepEqual(F.facetOptions({ infra: 1, DB: 2, api: 3 }, "tag"), [
    { value: "api", count: 3 },
    { value: "DB", count: 2 },
    { value: "infra", count: 1 },
  ]);
  assert.deepEqual(
    F.facetOptions({ superseded: 1, accepted: 2, draft: 1 }, "status").map((o) => o.value),
    ["draft", "accepted", "superseded"],
  );
  assert.deepEqual(F.facetOptions(undefined, "tag"), []);
});
