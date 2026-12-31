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

  /* #SSO — this route can be opened without the desktop boot, so nothing has
   * probed the HttpOnly suite cookie yet. Ask /api/auth once (only when no
   * readable token exists) so cookie-only sessions are recognised before the
   * settings modules decide there is no session. */
  var cookieProbe = null;
  function probeCookieSession() {
    if (cookieProbe) return cookieProbe;
    var hasToken = false;
    try {
      hasToken = !!(
        (window.GBSecurity && typeof window.GBSecurity.getToken === "function" && window.GBSecurity.getToken()) ||
        (window.GBSession && typeof window.GBSession.token === "function" && window.GBSession.token())
      );
    } catch (e) { hasToken = false; }
    if (hasToken || window.__GB_COOKIE_SESSION__ === true) {
      cookieProbe = Promise.resolve();
      return cookieProbe;
    }
    cookieProbe = fetch("/api/auth?bot_name=" + encodeURIComponent(window.__INITIAL_BOT_NAME__ || "default"), { credentials: "same-origin" })
      .then(function (resp) { return resp.ok ? resp.json() : null; })
      .then(function (auth) {
        window.__GB_COOKIE_SESSION__ = !!(auth && auth.is_authenticated === true);
        if (window.__GB_COOKIE_SESSION__) {
          window.__GB_SESSION__ = {
            user_id: auth.user_id || "",
            session_id: auth.session_id || "",
            bot_id: auth.bot_id || "",
            role: auth.role || ""
          };
        }
      })
      .catch(function () { window.__GB_COOKIE_SESSION__ = false; });
    return cookieProbe;
  }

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
        "/suite/js/security-bootstrap/01_tokens.js?v=9",
        "/suite/js/security-bootstrap/01a_token_storage.js?v=1",
        "/suite/js/security-bootstrap/02_interceptors.js?v=10",
        "/suite/js/security-bootstrap/99_init.js?v=9"
      );
    }
    if (!window.GBToasts) { files.push("/suite/js/gb-toasts.js?v=3"); }
    if (!window.__GB_HTMX_ERRORS_INSTALLED__) { files.push("/suite/js/base/03_htmx_errors.js?v=3"); }

    (function loadNext(index) {
      if (index >= files.length) {
        probeCookieSession().then(processPlaceholders);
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
    window.addEventListener("load", function () { probeCookieSession().then(processPlaceholders); }, { once: true });
  }
})(window, document);
