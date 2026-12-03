// adrmap metadata filters: pure functions, no DOM. The site loads this file as a plain <script>
// (window.ADRMAP_FILTER), node --test loads it as a CommonJS module.
//
// A filter is { package: [], status: [], tag: [], decider: [], from: "", to: "" }. Values of one
// kind are alternatives (OR), kinds combine with AND; `from` and `to` are ISO dates and both are
// inclusive. In the URL it is the query string: ?status=accepted&status=proposed&tag=db&from=2026-11-01
// `package` is the package of a monorepo (global ADRs have none, so they never match it).
(function (root, factory) {
  var api = factory();
  if (typeof module === "object" && module.exports) module.exports = api;
  else root.ADRMAP_FILTER = api;
})(this, function () {
  "use strict";

  // The list filters: the query parameter and the field of an index entry it matches.
  var LISTS = [
    { key: "package", field: "package" },
    { key: "status", field: "status" },
    { key: "tag", field: "tags" },
    { key: "decider", field: "deciders" },
  ];
  var DATES = ["from", "to"];
  // The order the status filter lists the statuses in: the lifecycle.
  var STATUSES = ["draft", "proposed", "accepted", "rejected", "deprecated", "superseded"];

  function emptyFilters() {
    return { package: [], status: [], tag: [], decider: [], from: "", to: "" };
  }

  function isEmpty(filters) {
    return (
      LISTS.every(function (l) {
        return !filters[l.key] || filters[l.key].length === 0;
      }) &&
      DATES.every(function (d) {
        return !filters[d];
      })
    );
  }

  // The ADRs of `index` ({adrs: [...]}) that match `filters`, in index order.
  function filterAdrs(index, filters) {
    return index.adrs.filter(function (adr) {
      for (var i = 0; i < LISTS.length; i++) {
        var wanted = filters[LISTS[i].key];
        if (!wanted || wanted.length === 0) continue;
        var values = [].concat(adr[LISTS[i].field] || []);
        var any = wanted.some(function (w) {
          return values.indexOf(w) !== -1;
        });
        if (!any) return false;
      }
      if (filters.from && adr.date < filters.from) return false;
      if (filters.to && adr.date > filters.to) return false;
      return true;
    });
  }

  // Filters from a query string ("?status=accepted&tag=db" or URLSearchParams). Unknown
  // parameters are ignored, repeated values kept once, dates that are not YYYY-MM-DD dropped.
  function parseFilters(search) {
    var params = typeof search === "string" ? new URLSearchParams(search) : search;
    var filters = emptyFilters();
    LISTS.forEach(function (l) {
      params.getAll(l.key).forEach(function (value) {
        if (value && filters[l.key].indexOf(value) === -1) filters[l.key].push(value);
      });
    });
    DATES.forEach(function (d) {
      var value = params.get(d) || "";
      if (/^\d{4}-\d{2}-\d{2}$/.test(value)) filters[d] = value;
    });
    return filters;
  }

  // The query string of `filters`: "" when empty, otherwise "?status=...&tag=...".
  function toQuery(filters) {
    var params = new URLSearchParams();
    LISTS.forEach(function (l) {
      (filters[l.key] || []).forEach(function (value) {
        params.append(l.key, value);
      });
    });
    DATES.forEach(function (d) {
      if (filters[d]) params.set(d, filters[d]);
    });
    var query = params.toString();
    return query ? "?" + query : "";
  }

  // The options of a facet ({value: count}): [{value, count}], alphabetical (case-insensitive);
  // statuses in lifecycle order.
  function facetOptions(counts, key) {
    var values = Object.keys(counts || {});
    if (key === "status") {
      values.sort(function (a, b) {
        return rank(a) - rank(b) || (a < b ? -1 : a > b ? 1 : 0);
      });
    } else {
      values.sort(function (a, b) {
        return (
          a.localeCompare(b, undefined, { sensitivity: "base" }) || (a < b ? -1 : a > b ? 1 : 0)
        );
      });
    }
    return values.map(function (value) {
      return { value: value, count: counts[value] };
    });
  }

  function rank(status) {
    var i = STATUSES.indexOf(status);
    return i === -1 ? STATUSES.length : i;
  }

  return {
    LISTS: LISTS,
    emptyFilters: emptyFilters,
    isEmpty: isEmpty,
    filterAdrs: filterAdrs,
    parseFilters: parseFilters,
    toQuery: toQuery,
    facetOptions: facetOptions,
  };
});
