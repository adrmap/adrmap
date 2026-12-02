// Injected by `adrmap preview` only: reloads the page when the ADRs change.
(function () {
  var events = new EventSource("/__adrmap/events");
  events.addEventListener("reload", function () {
    location.reload();
  });
})();
