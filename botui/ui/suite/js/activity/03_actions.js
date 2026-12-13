"use strict";
/* #3605 — transport, refresh and job actions for the desktop activity view. */
(function (window) {
  var A = window.GBActivity = window.GBActivity || {};

  A.request = function (url, options) {
    var init = Object.assign({ headers: { "Accept": "application/json" } }, options || {});
    if (init.body && typeof init.body !== "string") {
      init.body = JSON.stringify(init.body);
      init.headers["Content-Type"] = "application/json";
    }
    var call = window.GBSession && typeof window.GBSession.fetch === "function"
      ? window.GBSession.fetch.bind(window.GBSession)
      : window.fetch.bind(window);
    return call(url, init).then(function (response) {
      return response.json().catch(function () { return {}; }).then(function (body) {
        if (response.ok) return body;
        var error = new Error((body && body.error) || response.statusText || "Request failed");
        error.status = response.status;
        throw error;
      });
    });
  };

  // Translation drafts carry the reviewer state, not the run state; ask the
  // job's own status endpoint what the engine is doing. The endpoint scopes by
  // owner, so a draft that is not the caller's is a 404 and is skipped.
  A.enrichTranslation = function (items) {
    var slice = items.slice(0, 12);
    return Promise.all(slice.map(function (raw) {
      return A.request("/api/translation/jobs/" + encodeURIComponent(raw.id) + "/status")
        .then(function (data) {
          return Object.assign({}, raw, { run_state: data && data.job ? data.job.state : "" });
        })
        .catch(function () { return raw; });
    })).then(function (enriched) {
      return enriched.concat(items.slice(slice.length));
    });
  };

  A.loadAdapter = function (adapter) {
    return A.request(adapter.url)
      .then(function (data) {
        var items = adapter.items(data) || [];
        return adapter.id === "translation" ? A.enrichTranslation(items) : items;
      })
      .then(function (items) {
        return items.map(adapter.map).filter(Boolean);
      });
  };

  A.refresh = function () {
    if (A.state.loading) return Promise.resolve(A.state.jobs);
    A.state.loading = true;
    var pending = A.ADAPTERS.map(function (adapter) {
      return A.loadAdapter(adapter).then(
        function (jobs) { return { source: adapter.id, jobs: jobs, error: null }; },
        function (error) { return { source: adapter.id, jobs: null, error: error }; }
      );
    });
    return Promise.all(pending).then(function (results) {
      A.state.jobs = A.mergeResults(A.state.jobs, results);
      A.state.error = results.some(function (result) { return result.jobs === null; })
        ? A.T("activity-some-unavailable", "Some sources are unavailable right now.")
        : "";
      A.state.loading = false;
      A.updateBadge();
      if (A.state.opened) A.render();
      return A.state.jobs;
    });
  };

  A.announce = function (text) {
    if (window.GBToasts && typeof window.GBToasts.announce === "function") {
      window.GBToasts.announce(text, "info");
    }
  };

  A.runAction = function (item, entry) {
    if (entry.id === "open") { A.openJob(item); return Promise.resolve(); }
    if (entry.id === "cancel") {
      item.cancelRequested = true;
      A.render();
      A.announce(A.T("activity-cancel-requested", "Cancellation requested"));
    }
    return A.request(entry.url, { method: entry.method || "POST", body: entry.body || {} })
      .then(function (payload) {
        if (entry.id === "cancel" && A.cancelOutcome(payload) === "confirmed") {
          item.status = "cancelled";
          item.stage = A.T("activity-stage-cancelled", "Cancelled");
          item.cancelRequested = false;
        } else if (entry.id !== "cancel") {
          A.announce(A.T("activity-action-done", "Request sent"));
        }
        return A.refresh();
      })
      .catch(function (error) {
        if (entry.id === "cancel") item.cancelRequested = false;
        A.state.error = error && error.message
          ? error.message
          : A.T("activity-request-failed", "The request failed");
        if (A.state.opened) A.render();
        throw error;
      });
  };

  A.openJob = function (item) {
    var params = { job: item.id, source: item.source };
    try {
      var filters = JSON.parse(sessionStorage.getItem("gb-activity-source-filters") || "{}");
      if (filters[item.source]) params.filter = filters[item.source];
    } catch (e) { /* no saved filter */ }
    if (window.WindowManager && typeof window.WindowManager.openDeepLink === "function") {
      window.WindowManager.openDeepLink(item.app, params);
    } else if (typeof window.openDeepLink === "function") {
      window.openDeepLink(item.app, params);
    }
    A.close();
  };

  A.open = function () {
    var panel = A.ensurePanel();
    if (!panel) return;
    try {
      A.state.filter = sessionStorage.getItem(A.FILTER_KEY) || "all";
    } catch (e) { A.state.filter = "all"; }
    if (!A.ADAPTERS.some(function (adapter) { return adapter.id === A.state.filter; })) {
      A.state.filter = "all";
    }
    A.state.opened = true;
    panel.classList.add("gba2-open");
    A.render();
    if (A.state.timer) window.clearInterval(A.state.timer);
    A.state.timer = window.setInterval(function () {
      if (A.state.opened) A.refresh();
    }, A.POLL_MS);
    A.refresh();
    var closeBtn = panel.querySelector(".gba2-close");
    if (closeBtn) closeBtn.focus();
  };

  A.close = function () {
    A.state.opened = false;
    if (A.state.timer) { window.clearInterval(A.state.timer); A.state.timer = null; }
    var panel = document.getElementById(A.PANEL_ID);
    if (panel) panel.classList.remove("gba2-open");
  };

  A.toggle = function () {
    if (A.state.opened) A.close(); else A.open();
  };

  A.start = function () {
    if (typeof document === "undefined") return;
    try {
      A.state.filter = sessionStorage.getItem(A.FILTER_KEY) || "all";
    } catch (e) { A.state.filter = "all"; }
    window.setTimeout(A.refresh, 4000);
    window.setInterval(A.refresh, A.BADGE_MS);
    document.addEventListener("visibilitychange", function () {
      if (!document.hidden) A.refresh();
    });
  };
})(window);
