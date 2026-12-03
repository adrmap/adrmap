// adrmap site script: the mobile menu, client-side navigation, the search, the metadata filters,
// Mermaid diagrams and the light/dark theme switch.
//
// Every page is a complete HTML document, so all of this is an enhancement: without JavaScript
// the links are plain navigation and Mermaid blocks show their source. Navigation fetches the
// target page and swaps the <main> element; from file:// (where fetch does not work) links stay
// plain navigation.
//
// The search runs in the browser: search-index.js (window.ADRMAP_INDEX, generated at build time)
// is fed to the vendored MiniSearch. Both are plain <script>s, so it works from file:// too.
//
// The filters (package, status, tags, deciders, date range) narrow the timeline and the search results to
// the ADRs that match (assets/filter.js decides which). Their state is the query string of the
// URL, so a filtered view can be shared; it is kept when moving between pages.
(function () {
  "use strict";

  // Pages with a diagram load assets/mermaid.min.js themselves; after client-side navigation to
  // such a page it is loaded from next to this script.
  var mermaidSrc = document.currentScript
    ? document.currentScript.src.replace(/app\.js(\?.*)?$/, "mermaid.min.js")
    : null;
  var mermaidLoading = null;
  var diagramCount = 0;

  // The theme: "light" or "dark" saved in localStorage (the inline script in the <head> applies it
  // as data-theme before the first paint), or "system" (nothing saved): follow the OS setting.
  var THEME_KEY = "adrmap-theme";
  var darkQuery = window.matchMedia ? window.matchMedia("(prefers-color-scheme: dark)") : null;

  function savedTheme() {
    try {
      var theme = localStorage.getItem(THEME_KEY);
      return theme === "light" || theme === "dark" ? theme : "system";
    } catch (e) {
      return "system";
    }
  }

  function isDark() {
    var theme = document.documentElement.getAttribute("data-theme");
    if (theme) return theme === "dark";
    return !!(darkQuery && darkQuery.matches);
  }

  function setTheme(theme) {
    var root = document.documentElement;
    try {
      if (theme === "system") localStorage.removeItem(THEME_KEY);
      else localStorage.setItem(THEME_KEY, theme);
    } catch (e) {
      // Storage blocked: the choice still applies to this page.
    }
    if (theme === "system") root.removeAttribute("data-theme");
    else root.setAttribute("data-theme", theme);
    rerenderDiagrams();
  }

  function initThemeSwitch() {
    var select = document.getElementById("theme");
    if (!select) return;
    select.value = savedTheme();
    select.addEventListener("change", function () {
      setTheme(select.value);
    });
    select.parentNode.hidden = false;
    // The OS switched between light and dark: diagrams follow when the reader chose "system".
    if (darkQuery && darkQuery.addEventListener) {
      darkQuery.addEventListener("change", function () {
        if (!document.documentElement.hasAttribute("data-theme")) rerenderDiagrams();
      });
    }
  }

  // Mermaid draws its colours into the SVG: after a theme change, draw the diagrams again.
  function rerenderDiagrams() {
    document.querySelectorAll("main .mermaid-diagram[data-source]").forEach(function (figure) {
      var pre = document.createElement("pre");
      pre.className = "mermaid";
      pre.textContent = figure.getAttribute("data-source");
      figure.parentNode.replaceChild(pre, figure);
    });
    renderDiagrams();
  }

  function loadMermaid() {
    if (window.mermaid) return Promise.resolve(window.mermaid);
    if (!mermaidLoading) {
      mermaidLoading = new Promise(function (resolve, reject) {
        if (!mermaidSrc) return reject(new Error("mermaid.min.js not found"));
        var script = document.createElement("script");
        script.src = mermaidSrc;
        script.onload = function () {
          resolve(window.mermaid);
        };
        script.onerror = reject;
        document.head.appendChild(script);
      });
    }
    return mermaidLoading;
  }

  // Replaces each <pre class="mermaid"> (its text is the diagram source) with the diagram. A
  // diagram that does not parse keeps its source, under an error message.
  function renderDiagrams() {
    var blocks = Array.prototype.slice.call(
      document.querySelectorAll("main pre.mermaid:not([data-processed])")
    );
    if (!blocks.length) return;
    blocks.forEach(function (pre) {
      pre.setAttribute("data-processed", "true");
    });
    loadMermaid()
      .then(function (mermaid) {
        mermaid.initialize({
          startOnLoad: false,
          securityLevel: "strict",
          // The editorial style is greyscale, so are its diagrams.
          theme: isDark()
            ? "dark"
            : document.documentElement.getAttribute("data-style") === "editorial"
              ? "neutral"
              : "default",
        });
        blocks.forEach(function (pre) {
          renderDiagram(mermaid, pre);
        });
      })
      .catch(function (err) {
        blocks.forEach(function (pre) {
          showDiagramError(pre, err);
        });
      });
  }

  function renderDiagram(mermaid, pre) {
    var source = pre.textContent;
    var id = "adrmap-mermaid-" + ++diagramCount;
    Promise.resolve()
      .then(function () {
        return mermaid.parse(source);
      })
      .then(function () {
        return mermaid.render(id, source);
      })
      .then(function (result) {
        var figure = document.createElement("div");
        figure.className = "mermaid-diagram";
        figure.setAttribute("data-source", source);
        figure.innerHTML = result.svg;
        if (pre.parentNode) pre.parentNode.replaceChild(figure, pre);
      })
      .catch(function (err) {
        // A failed render can leave its scratch element behind.
        var stray = document.getElementById("d" + id);
        if (stray) stray.remove();
        showDiagramError(pre, err);
      });
  }

  function showDiagramError(pre, err) {
    if (!pre.parentNode) return;
    pre.classList.add("mermaid-error");
    var message = document.createElement("p");
    message.className = "mermaid-error-message";
    message.setAttribute("role", "alert");
    message.textContent =
      "Mermaid diagram error: " + ((err && err.message) || String(err || "unknown error"));
    pre.parentNode.insertBefore(message, pre);
  }

  // Loaded in <head>: lets the CSS collapse the sidebar before the first paint.
  document.documentElement.classList.add("js");

  var canFetch =
    (location.protocol === "http:" || location.protocol === "https:") &&
    !!(window.fetch && window.DOMParser && history.pushState);

  // The path a page is shown under: ".../adr/x/index.html" and ".../adr/x/" are the same page.
  function pagePath(url) {
    return url.pathname.replace(/index\.html$/, "");
  }

  // Makes the links and images of `root` absolute against `base`, so they keep working
  // whatever URL the document is shown under.
  function absolutize(root, base) {
    root.querySelectorAll("a[href]").forEach(function (a) {
      var href = a.getAttribute("href");
      if (href.charAt(0) === "#") return; // footnotes and headings on the same page
      a.setAttribute("href", new URL(href, base).href);
    });
    root.querySelectorAll("img[src]").forEach(function (img) {
      img.setAttribute("src", new URL(img.getAttribute("src"), base).href);
    });
  }

  function markActive(url) {
    var path = pagePath(url);
    document.querySelectorAll(".sidebar a[href]").forEach(function (a) {
      if (pagePath(new URL(a.href)) === path) {
        a.setAttribute("aria-current", "page");
      } else {
        a.removeAttribute("aria-current");
      }
    });
  }

  function setMenu(open) {
    var sidebar = document.getElementById("sidebar");
    var toggle = document.querySelector(".nav-toggle");
    if (!sidebar || !toggle) return;
    sidebar.classList.toggle("open", open);
    toggle.setAttribute("aria-expanded", open ? "true" : "false");
  }

  // A link we can load in place: same origin, a page of this site, no new tab.
  function navigable(a, event) {
    if (event.defaultPrevented || event.button !== 0) return false;
    if (event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) return false;
    if (a.target && a.target !== "_self") return false;
    if (a.hasAttribute("download")) return false;
    var url = new URL(a.href);
    if (url.origin !== location.origin) return false;
    if (!/(\/|\/index\.html)$/.test(url.pathname)) return false;
    // A link to a heading on this page.
    if (url.hash && pagePath(url) === pagePath(location)) return false;
    return true;
  }

  // The ids of the ADRs the filters let through ({id: true}), or null when no filter is set.
  var allowed = null;
  // Set by initSearch: shows the results again after the filters changed.
  var refreshSearch = function () {};
  // Set by initFilters: takes the filters from the URL (after navigation or the back button).
  var filtersFromUrl = function () {};

  // The lists of ADRs in <main> (the home page of a theme style) follow the filters: an element
  // with a data-id is hidden when the filters leave its ADR out, a [data-filter-group] when the
  // filters leave none of its ADRs.
  function filterMain() {
    document.querySelectorAll("main [data-id]").forEach(function (el) {
      el.hidden = !!allowed && !allowed[el.getAttribute("data-id")];
    });
    document.querySelectorAll("main [data-filter-group]").forEach(function (group) {
      group.hidden = !group.querySelector("[data-id]:not([hidden])");
    });
  }

  var current = 0; // the latest navigation; older responses are dropped
  var shownPath = null;

  function load(url, push) {
    var id = ++current;
    return fetch(url.href, { headers: { Accept: "text/html" } })
      .then(function (res) {
        if (!res.ok) throw new Error(res.status);
        return res.text();
      })
      .then(function (text) {
        if (id !== current) return;
        var doc = new DOMParser().parseFromString(text, "text/html");
        var main = doc.querySelector("main");
        if (!main) throw new Error("no <main>");
        absolutize(main, url);
        // Show the clean URL: ".../adr/x/" instead of ".../adr/x/index.html".
        var shown = new URL(url.href);
        shown.pathname = pagePath(shown);
        if (push) {
          history.pushState({ adrmap: true }, "", shown.href);
          filtersFromUrl();
        }
        shownPath = pagePath(shown);
        document.querySelector("main").innerHTML = main.innerHTML;
        filterMain();
        document.title = doc.title;
        renderDiagrams();
        markActive(shown);
        setMenu(false);
        if (shown.hash) {
          var target = document.getElementById(decodeURIComponent(shown.hash.slice(1)));
          if (target) target.scrollIntoView();
        } else if (push) {
          window.scrollTo(0, 0);
        }
        document.querySelector("main").focus({ preventScroll: true });
      })
      .catch(function () {
        if (id === current) location.href = url.href; // fall back to plain navigation
      });
  }


  // Fuzzy search (1-2 typos) and prefix search, a title match ranks above a body match.
  var SEARCH_OPTIONS = { fuzzy: 0.2, prefix: true, boost: { title: 3 }, combineWith: "AND" };
  // MiniSearch's default tokenizer, kept to find the matched words in a title.
  var SEPARATOR = /([\n\r\p{Z}\p{P}]+)/u;

  // Ranks the ADRs matching `query`: title matches first, then body matches, each by score.
  function rank(engine, query) {
    return engine
      .search(query)
      .map(function (result, i) {
        var titleTerms = Object.keys(result.match).filter(function (term) {
          return result.match[term].indexOf("title") !== -1;
        });
        return { id: result.id, titleTerms: titleTerms, order: i };
      })
      .sort(function (a, b) {
        return (b.titleTerms.length > 0) - (a.titleTerms.length > 0) || a.order - b.order;
      });
  }

  // Fills `el` with `title`, the words in `terms` (lowercase) wrapped in <mark>.
  function highlight(el, title, terms) {
    el.textContent = "";
    title.split(SEPARATOR).forEach(function (part) {
      if (terms.indexOf(part.toLowerCase()) !== -1) {
        var mark = document.createElement("mark");
        mark.textContent = part;
        el.appendChild(mark);
      } else if (part) {
        el.appendChild(document.createTextNode(part));
      }
    });
  }

  function initSearch() {
    var sidebar = document.getElementById("sidebar");
    var input = document.getElementById("search");
    var results = document.getElementById("search-results");
    var index = window.ADRMAP_INDEX;
    if (!sidebar || !input || !results || !window.MiniSearch || !index) return;
    var box = input.parentNode;
    var empty = box.querySelector(".search-empty");
    var titles = {};
    index.adrs.forEach(function (adr) {
      titles[adr.id] = adr.title;
    });
    var engine = null; // built on first use
    var timer = 0;

    function show(query) {
      clearTimeout(timer);
      query = query.trim();
      results.textContent = "";
      sidebar.classList.toggle("searching", query !== "");
      if (query === "") {
        results.hidden = true;
        empty.hidden = true;
        return;
      }
      if (!engine) {
        engine = new window.MiniSearch({ fields: ["title", "text"], searchOptions: SEARCH_OPTIONS });
        engine.addAll(index.adrs);
      }
      var found = rank(engine, query).filter(function (hit) {
        return !allowed || allowed[hit.id];
      });
      found.forEach(function (hit) {
        // The timeline entry of the ADR: same link, date and status badge.
        var entry = sidebar.querySelector('.timeline-group li[data-id="' + CSS.escape(hit.id) + '"]');
        if (!entry) return;
        var item = entry.cloneNode(true);
        highlight(item.querySelector(".timeline-title"), titles[hit.id], hit.titleTerms);
        results.appendChild(item);
      });
      results.hidden = found.length === 0;
      // With nothing left by the filters, the filters' own message says so.
      empty.hidden = found.length !== 0 || (!!allowed && Object.keys(allowed).length === 0);
      empty.textContent = 'No ADRs match "' + query + '"';
    }

    refreshSearch = function () {
      if (input.value.trim() !== "") show(input.value);
    };

    function clear() {
      input.value = "";
      show("");
    }

    input.addEventListener("input", function () {
      clearTimeout(timer);
      if (input.value.trim() === "") return show("");
      timer = setTimeout(function () {
        show(input.value);
      }, 60);
    });
    input.addEventListener("keydown", function (event) {
      if (event.key === "Escape") {
        event.preventDefault();
        if (input.value) clear();
        else input.blur();
      } else if (event.key === "Enter") {
        event.preventDefault();
        show(input.value);
        var first = results.querySelector("a[href]");
        if (first) first.click();
      }
    });
    document.addEventListener("keydown", function (event) {
      if (event.key !== "/" || event.metaKey || event.ctrlKey || event.altKey) return;
      var target = event.target;
      if (target.isContentEditable || /^(INPUT|TEXTAREA|SELECT)$/.test(target.tagName)) return;
      event.preventDefault();
      setMenu(true);
      input.focus();
      input.select();
    });

    box.hidden = false;
    if (input.value) show(input.value); // the browser restored the field
  }

  var FILTER_LABELS = {
    package: "Packages",
    status: "Status",
    tag: "Tags",
    decider: "Deciders",
    from: "From",
    to: "To",
  };
  var CHIP_LABELS = {
    package: "Package",
    status: "Status",
    tag: "Tag",
    decider: "Decider",
    from: "From",
    to: "To",
  };

  function initFilters() {
    var F = window.ADRMAP_FILTER;
    var sidebar = document.getElementById("sidebar");
    var box = sidebar && sidebar.querySelector(".filters");
    var index = window.ADRMAP_INDEX;
    if (!F || !box || !index) return;
    var fields = box.querySelector(".filter-fields");
    var chips = box.querySelector(".filter-chips");
    var empty = box.querySelector(".filter-empty");
    var facets = index.facets || {};
    var filters = F.emptyFilters();

    function add(parent, tag, className, text) {
      var el = document.createElement(tag);
      if (className) el.className = className;
      if (text !== undefined) el.textContent = text;
      parent.appendChild(el);
      return el;
    }

    // One fieldset of checkboxes per list filter, with the values of the index and their counts.
    F.LISTS.forEach(function (list) {
      var options = F.facetOptions(facets[list.field], list.key);
      if (!options.length) return;
      var set = add(fields, "fieldset", "filter-group");
      add(set, "legend", "", FILTER_LABELS[list.key]);
      options.forEach(function (option) {
        var label = add(set, "label", "filter-option");
        var check = add(label, "input");
        check.type = "checkbox";
        check.name = list.key;
        check.value = option.value;
        add(label, "span", "filter-value", option.value);
        add(label, "span", "filter-count", String(option.count));
      });
    });
    var dates = add(fields, "fieldset", "filter-group filter-dates");
    add(dates, "legend", "", "Date");
    ["from", "to"].forEach(function (name) {
      var label = add(dates, "label", "filter-date", FILTER_LABELS[name] + " ");
      var input = add(label, "input");
      input.type = "date";
      input.name = name;
    });

    // The filters the controls show.
    function fromControls() {
      var next = F.emptyFilters();
      fields.querySelectorAll("input[type=checkbox]:checked").forEach(function (box) {
        next[box.name].push(box.value);
      });
      // Values without a checkbox (from a URL) stay.
      F.LISTS.forEach(function (list) {
        filters[list.key].forEach(function (value) {
          if (!fields.querySelector('input[name="' + list.key + '"][value="' + CSS.escape(value) + '"]')) {
            next[list.key].push(value);
          }
        });
      });
      next.from = fields.querySelector("input[name=from]").value;
      next.to = fields.querySelector("input[name=to]").value;
      return next;
    }

    // Shows `next`; with `write`, also puts it into the URL (without a new history entry).
    function set(next, write) {
      filters = next;
      if (write) {
        var url = new URL(location.href);
        url.search = F.toQuery(filters);
        try {
          history.replaceState(history.state, "", url.href);
        } catch (e) {
          // Some browsers refuse it on file://; the view still filters.
        }
      }
      render();
    }

    function render() {
      fields.querySelectorAll("input[type=checkbox]").forEach(function (box) {
        box.checked = filters[box.name].indexOf(box.value) !== -1;
      });
      fields.querySelector("input[name=from]").value = filters.from;
      fields.querySelector("input[name=to]").value = filters.to;

      allowed = null;
      if (!F.isEmpty(filters)) {
        allowed = {};
        F.filterAdrs(index, filters).forEach(function (adr) {
          allowed[adr.id] = true;
        });
      }
      var shown = 0;
      sidebar.querySelectorAll(".timeline-group").forEach(function (group) {
        var visible = 0;
        group.querySelectorAll("li[data-id]").forEach(function (li) {
          var keep = !allowed || !!allowed[li.getAttribute("data-id")];
          li.hidden = !keep;
          if (keep) visible++;
        });
        group.hidden = visible === 0;
        shown += visible;
      });
      empty.hidden = !allowed || shown > 0;
      filterMain();

      chips.textContent = "";
      var chipFor = function (key, value, text) {
        var chip = add(chips, "button", "filter-chip", text);
        chip.type = "button";
        chip.setAttribute("aria-label", "Remove filter " + text);
        add(chip, "span", "filter-chip-x", "\u00d7").setAttribute("aria-hidden", "true");
        chip.addEventListener("click", function () {
          var next = F.parseFilters(F.toQuery(filters));
          if (key === "from" || key === "to") next[key] = "";
          else next[key] = next[key].filter(function (v) {
            return v !== value;
          });
          set(next, true);
        });
      };
      F.LISTS.forEach(function (list) {
        filters[list.key].forEach(function (value) {
          chipFor(list.key, value, CHIP_LABELS[list.key] + ": " + value);
        });
      });
      ["from", "to"].forEach(function (name) {
        if (filters[name]) chipFor(name, null, CHIP_LABELS[name] + ": " + filters[name]);
      });
      if (allowed) {
        var all = add(chips, "button", "filter-clear filter-clear-all", "Clear filters");
        all.type = "button";
      }
      chips.hidden = !allowed;

      // Links to the pages of the site carry the filters, so they also survive plain navigation
      // (file://). Links with a query of their own (tag links) keep it.
      var query = F.toQuery(filters);
      document.querySelectorAll(".site-header a[href], .sidebar a[href], main a[href]").forEach(function (a) {
        var plain = a.getAttribute("data-plain-href");
        if (!plain) {
          if (a.getAttribute("href").charAt(0) === "#") return;
          var target = new URL(a.getAttribute("href"), location.href);
          if (target.search || target.origin !== location.origin) return;
          if (!/(\/|\/index\.html)$/.test(target.pathname)) return;
          plain = target.href;
          a.setAttribute("data-plain-href", plain);
        }
        var url = new URL(plain);
        url.search = query;
        a.setAttribute("href", url.href);
      });
      refreshSearch();
    }

    fields.addEventListener("change", function () {
      set(fromControls(), true);
    });
    box.addEventListener("click", function (event) {
      if (event.target.closest(".filter-clear")) set(F.emptyFilters(), true);
    });
    filtersFromUrl = function () {
      set(F.parseFilters(location.search), false);
    };

    box.hidden = false;
    filtersFromUrl();
  }

  function init() {
    initThemeSwitch();
    initSearch();
    initFilters();
    var toggle = document.querySelector(".nav-toggle");
    if (toggle) {
      toggle.addEventListener("click", function () {
        setMenu(toggle.getAttribute("aria-expanded") !== "true");
      });
    }
    renderDiagrams();
    if (!canFetch) return;

    // The header and the sidebar stay while the URL changes: make their links absolute.
    absolutize(document.querySelector(".site-header"), location.href);
    absolutize(document.getElementById("sidebar"), location.href);
    shownPath = pagePath(location);
    history.replaceState({ adrmap: true }, "", location.href);

    document.addEventListener("click", function (event) {
      var a = event.target.closest && event.target.closest("a[href]");
      if (!a || !navigable(a, event)) return;
      event.preventDefault();
      var url = new URL(a.href);
      // Links to other pages of the site without filters of their own keep the current ones.
      if (!url.search) url.search = location.search;
      if (pagePath(url) === shownPath && !url.hash) {
        // The same page with other filters (a tag link): a new history entry, no reload.
        if (url.search !== location.search) {
          url.pathname = pagePath(url);
          history.pushState({ adrmap: true }, "", url.href);
          filtersFromUrl();
        }
        setMenu(false);
        return;
      }
      load(url, true);
    });

    window.addEventListener("popstate", function () {
      filtersFromUrl();
      // Only a hash or the filters changed: the browser scrolls by itself.
      if (pagePath(location) === shownPath) return;
      load(new URL(location.href), false);
    });
  }

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", init);
  } else {
    init();
  }
})();
