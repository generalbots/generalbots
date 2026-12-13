"use strict";
/**
 * #3571 — a shared view must re-check its link, not keep showing bytes.
 *
 * A revoked link is deleted on the server, so the next request is a 404. A
 * reader page that fetched the document once kept rendering that copy until a
 * manual reload. This helper revalidates when the tab becomes visible or gets
 * focus, and clears the rendered body before telling the page the link is
 * gone. It never polls and never caches.
 */
(function (window, document) {
  function tokenFromSearch(search) {
    var match = /[?&]link=([^&#]+)/.exec(String(search || ""));
    return match ? decodeURIComponent(match[1]) : "";
  }

  function clear(node) {
    if (!node) return;
    while (node.firstChild) node.removeChild(node.firstChild);
    node.hidden = true;
  }

  function check(options) {
    var opts = options || {};
    var token = String(opts.token || "").trim();
    if (!token) {
      if (typeof opts.onRevoked === "function") opts.onRevoked();
      return Promise.resolve(false);
    }
    var fetchImpl = opts.fetch || window.fetch;
    var endpoint = String(opts.endpoint || "") + encodeURIComponent(token);
    return fetchImpl(endpoint, {
      headers: { Accept: "application/json" },
      credentials: "omit",
      cache: "no-store",
    })
      .then(function (response) {
        if (response.status === 404 || response.status === 410 || response.status === 403) {
          if (typeof opts.onRevoked === "function") opts.onRevoked();
          return false;
        }
        if (!response.ok) {
          if (typeof opts.onError === "function") opts.onError("http " + response.status);
          return false;
        }
        return response
          .json()
          .then(function (body) {
            if (typeof opts.onDocument === "function") opts.onDocument(body);
            return true;
          })
          .catch(function () {
            if (typeof opts.onError === "function") opts.onError("shape");
            return false;
          });
      })
      .catch(function (error) {
        if (typeof opts.onError === "function") {
          opts.onError(error && error.message ? error.message : "network");
        }
        return false;
      });
  }

  /**
   * Wires revalidation to the moments a reader can see stale content again.
   * Returns an unsubscribe function; the page calls it when torn down.
   */
  function watch(options) {
    var opts = options || {};
    var doc = opts.document || document;
    var win = opts.window || window;
    var running = false;

    function revalidate() {
      if (running) return;
      running = true;
      check(opts).then(function () {
        running = false;
      });
    }

    function onVisibility() {
      if (doc.visibilityState === "visible") revalidate();
    }

    doc.addEventListener("visibilitychange", onVisibility);
    win.addEventListener("focus", revalidate);
    win.addEventListener("pageshow", revalidate);
    return function unwatch() {
      doc.removeEventListener("visibilitychange", onVisibility);
      win.removeEventListener("focus", revalidate);
      win.removeEventListener("pageshow", revalidate);
    };
  }

  window.GBSharedLink = {
    tokenFromSearch: tokenFromSearch,
    clear: clear,
    check: check,
    watch: watch,
  };
})(window, document);
