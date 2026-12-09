(function (window, document) {
  "use strict";

  // #3087 — this file is appended to the standalone settings document, which
  // can be (re)injected after its `load` event or fetched into a shell whose
  // htmx already exists. Keep the loader idempotent and finish by processing
  // the `hx-get` placeholders ourselves: htmx only auto-initialises from its
  // own `DOMContentLoaded` listener, registered when htmx.min.js executes, so
  // a dynamically appended htmx that arrives after DOMContentLoaded never
  // processed the placeholders and the page rendered as a bare shell until a
  // reload won the race.
  if (window.__GBSettingsStandaloneBootstrap) { return; }
  var state = (window.__GBSettingsStandaloneBootstrap = { started: false, processed: false });
  if (window.top !== window.self) { return; }

  function processPlaceholders() {
    if (!window.htmx || typeof window.htmx.process !== "function") {
      console.error("settings: htmx is unavailable; hx-get placeholders stay empty");
      return;
    }
    var root = document.body || document.documentElement;
    if (!root) {
      document.addEventListener("DOMContentLoaded", processPlaceholders, { once: true });
      return;
    }
    try {
      // htmx.process is idempotent per node (initHash), so repeated passes
      // cannot double-fire a placeholder that is still in the DOM.
      window.htmx.process(root);
      state.processed = true;
    } catch (error) {
      console.error("settings: htmx.process failed", error);
    }
  }

  function start() {
    if (state.started) { return; }
    state.started = true;

    var files = [];
    if (!window.htmx) { files.push("/suite/js/vendor/htmx.min.js"); }
    if (!window.GBSecurity) {
      files.push(
        "/suite/js/security-bootstrap/01_tokens.js?v=7",
        "/suite/js/security-bootstrap/02_interceptors.js?v=7",
        "/suite/js/security-bootstrap/99_init.js?v=7"
      );
    }
    if (!window.GBToasts) { files.push("/suite/js/gb-toasts.js?v=3"); }
    if (!window.__GB_HTMX_ERRORS_INSTALLED__) { files.push("/suite/js/base/03_htmx_errors.js?v=3"); }

    (function loadNext(index) {
      if (index >= files.length) {
        processPlaceholders();
        // The document may still be parsing when the scripts settle (the
        // loader can sit in <head>); run again once the DOM is complete.
        if (document.readyState === "loading") {
          document.addEventListener("DOMContentLoaded", processPlaceholders, { once: true });
        }
        return;
      }
      var script = document.createElement("script");
      script.src = files[index];
      script.onload = function () { loadNext(index + 1); };
      script.onerror = function () {
        console.error("settings: failed to load " + files[index]);
        loadNext(index + 1);
      };
      document.head.appendChild(script);
    })(0);
  }

  // Order-independent: never wait for `load` (a stalled subresource would keep
  // the shell empty). `start` is idempotent, and `load` re-runs the placeholder
  // pass for a document that parsed while the loader was still fetching.
  start();
  if (document.readyState !== "complete") {
    window.addEventListener("load", processPlaceholders, { once: true });
  }
})(window, document);
