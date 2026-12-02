// adrmap site script: the mobile menu and client-side navigation.
//
// Every page is a complete HTML document, so all of this is an enhancement: without JavaScript
// the links are plain navigation. Navigation fetches the target page and swaps the <main>
// element; from file:// (where fetch does not work) links stay plain navigation.
(function () {
  "use strict";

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
        if (push) history.pushState({ adrmap: true }, "", shown.href);
        shownPath = pagePath(shown);
        document.querySelector("main").innerHTML = main.innerHTML;
        document.title = doc.title;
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

  function init() {
    var toggle = document.querySelector(".nav-toggle");
    if (toggle) {
      toggle.addEventListener("click", function () {
        setMenu(toggle.getAttribute("aria-expanded") !== "true");
      });
    }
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
      if (pagePath(url) === shownPath && !url.hash) {
        setMenu(false);
        return;
      }
      load(url, true);
    });

    window.addEventListener("popstate", function () {
      // Only a hash changed: the browser scrolls by itself.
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
