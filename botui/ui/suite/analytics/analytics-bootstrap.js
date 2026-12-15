(function (window, document) {
  "use strict";

  // #3693 — the standalone analytics route is a fragment full of `hx-get`
  // panels, but it is also opened directly (`/suite/analytics/analytics.html`),
  // where the desktop shell that normally supplies htmx is absent. htmx stayed
  // undefined, so no panel ever fired: four "Loading chart data…" placeholders
  // waited forever and every metric card stayed at "--".
  //
  // Load htmx, the credential transports and then process the placeholders
  // ourselves. htmx only self-initialises from its own DOMContentLoaded
  // listener, so a dynamically appended htmx that arrives after the document
  // parsed never touches the `hx-get` attributes.
  //
  // The desktop shell injects this same file into a window that already has
  // htmx and calls htmx.process(content) itself, so every step is guarded and
  // idempotent.
  if (window.__GBAnalyticsBootstrap) { return; }
  var state = (window.__GBAnalyticsBootstrap = { started: false, processed: false });

  var HTMX = "/suite/js/vendor/htmx.min.js";
  var HTMX_AUTH = "/suite/js/htmx-auth.js?v=1";
  // Same shared bootstrap the standalone settings route loads: it is what
  // turns a readable credential into an Authorization/X-Session-ID header
  // (and the CSRF double-submit header for state-changing htmx requests).
  var SECURITY = [
    "/suite/js/security-bootstrap/01_tokens.js?v=9",
    "/suite/js/security-bootstrap/01a_token_storage.js?v=1",
    "/suite/js/security-bootstrap/02_interceptors.js?v=9",
    "/suite/js/security-bootstrap/99_init.js?v=9"
  ];

  function analyticsRoot() {
    return document.getElementById("analytics-app") || document.body || document.documentElement;
  }

  function processPlaceholders() {
    if (!window.htmx || typeof window.htmx.process !== "function") {
      console.error("analytics: htmx is unavailable; hx-get panels stay empty");
      return;
    }
    var root = analyticsRoot();
    if (!root) {
      document.addEventListener("DOMContentLoaded", processPlaceholders, { once: true });
      return;
    }
    try {
      // htmx.process is idempotent per node (initHash), so a second pass from
      // the shell or the load event cannot double-fire a placeholder that is
      // still in the DOM.
      window.htmx.process(root);
      if (window.GBAnalyticsPeriods) window.GBAnalyticsPeriods.mount();
      if (window.GBAnalyticsKpis) window.GBAnalyticsKpis.mount();
      state.processed = true;
    } catch (error) {
      console.error("analytics: htmx.process failed", error);
    }
  }

  function start() {
    if (state.started) { return; }
    state.started = true;

    var files = [];
    if (!window.htmx) { files.push(HTMX); }
    if (!window.GBSecurity) { files = files.concat(SECURITY); }
    if (!window.__GB_HTMX_AUTH__) { files.push(HTMX_AUTH); }

    (function loadNext(index) {
      if (index >= files.length) {
        processPlaceholders();
        // The document may still be parsing when the scripts settle (the
        // loader can sit at the top of the fragment); run again once the DOM
        // is complete so the last parsed placeholders are processed too.
        if (document.readyState === "loading") {
          document.addEventListener("DOMContentLoaded", processPlaceholders, { once: true });
        }
        return;
      }
      var script = document.createElement("script");
      script.src = files[index];
      script.async = false;
      script.onload = function () { loadNext(index + 1); };
      script.onerror = function () {
        console.error("analytics: failed to load " + files[index]);
        loadNext(index + 1);
      };
      (document.head || document.documentElement).appendChild(script);
    })(0);
  }

  // Order-independent: never wait for `load` (a stalled subresource would keep
  // every panel empty). `start` is idempotent, and `load` re-runs the
  // placeholder pass for a document that parsed while the loader was fetching.
  start();
  if (document.readyState !== "complete") {
    window.addEventListener("load", processPlaceholders, { once: true });
  }
})(window, document);
