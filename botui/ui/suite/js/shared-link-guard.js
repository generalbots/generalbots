"use strict";
/**
 * #3571 — a shared view must re-check its link, not keep showing bytes.
 *
 * A revoked link is deleted on the server, so the next request is a 404. A
 * reader page that fetched the document once kept rendering that copy until a
 * manual reload. This helper revalidates when the tab becomes visible or gets
 * focus, and clears the rendered body before telling the page the link is
 * gone. An idle but visible tab also revalidates on a bounded interval, so a
 * revocation reaches it without a manual reload. The interval stops while the
 * tab is hidden or unloading and resumes when the reader returns.
 */
(function (window, document) {
  // Bounded propagation: a viewer that stays visible and idle still sees a
  // revocation within this interval, without hammering the server.
  var REVALIDATE_INTERVAL_MS = 60000;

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
        if (
          response.status === 401 ||
          response.status === 403 ||
          response.status === 404 ||
          response.status === 410
        ) {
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
   * Wires revalidation to the moments a reader can see stale content again:
   * focus, visibility, page restore and a bounded interval while visible.
   * Returns an unsubscribe function; the page calls it when torn down.
   */
  function watch(options) {
    var opts = options || {};
    var doc = opts.document || document;
    var win = opts.window || window;
    var intervalMs = Number(opts.intervalMs);
    if (!isFinite(intervalMs) || intervalMs <= 0) intervalMs = REVALIDATE_INTERVAL_MS;
    var running = false;
    var timer = null;
    var stopped = false;

    function revalidate() {
      if (running) return;
      running = true;
      check(opts).then(function () {
        running = false;
      }, function () {
        running = false;
      });
    }

    function visible() {
      return doc.visibilityState !== "hidden" && !doc.hidden;
    }

    function stopTimer() {
      if (timer === null) return;
      var clearTimer = win.clearInterval ||
        (typeof clearInterval === "function" ? clearInterval : null);
      if (clearTimer) clearTimer(timer);
      timer = null;
    }

    function startTimer() {
      if (stopped || timer !== null || !visible()) return;
      var setTimer = win.setInterval ||
        (typeof setInterval === "function" ? setInterval : null);
      if (!setTimer) return;
      timer = setTimer(revalidate, intervalMs);
    }

    function onVisibility() {
      if (visible()) {
        revalidate();
        startTimer();
        return;
      }
      // A hidden tab must not spend requests; pageshow/visibility resumes it.
      stopTimer();
    }

    function onReturn() {
      if (!visible()) return;
      revalidate();
      startTimer();
    }

    function onPageHide() {
      stopTimer();
    }

    doc.addEventListener("visibilitychange", onVisibility);
    win.addEventListener("focus", onReturn);
    win.addEventListener("pageshow", onReturn);
    win.addEventListener("pagehide", onPageHide);
    startTimer();

    return function unwatch() {
      stopped = true;
      stopTimer();
      doc.removeEventListener("visibilitychange", onVisibility);
      win.removeEventListener("focus", onReturn);
      win.removeEventListener("pageshow", onReturn);
      win.removeEventListener("pagehide", onPageHide);
    };
  }

  window.GBSharedLink = {
    REVALIDATE_INTERVAL_MS: REVALIDATE_INTERVAL_MS,
    tokenFromSearch: tokenFromSearch,
    clear: clear,
    check: check,
    watch: watch,
  };
})(window, document);
