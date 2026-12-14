"use strict";
(function (global) {
  var ns = global.GBSegments;
  if (!ns) return;

  ns.PREVIEW_ENDPOINT = "/api/xrm/segments/preview";
  ns.previewState = { serverAvailable: null };

  /* #3554 — sample rows are opt-in. A normal session never substitutes the
   * sample contacts for a server answer; only an explicit demo/sample marker
   * (the isolated #3382 run) may show the clearly labelled sample preview. */
  ns.sampleModeEnabled = function () {
    if (global.GB_DEMO_MODE === true || global.GB_SAMPLE_MODE === true) return true;
    try {
      var root = global.document && global.document.documentElement;
      if (root && typeof root.getAttribute === "function" &&
          (root.getAttribute("data-gb-demo-mode") === "true" ||
           root.getAttribute("data-gb-sample-mode") === "true")) return true;
    } catch (error) { void error; }
    try {
      var search = global.location && typeof global.location.search === "string"
        ? global.location.search : "";
      var query = new global.URLSearchParams(search);
      return query.get("demo") === "1" || query.get("sample") === "1";
    } catch (error) { return false; }
  };

  function unavailable(reason) {
    return {
      source: reason === "denied" ? "denied" : "unavailable",
      matched: null,
      suppressed: null,
      items: [],
      explicit: false
    };
  }

  var activeController = null;

  ns.cancelPreview = function () {
    if (activeController && typeof activeController.abort === "function") {
      activeController.abort();
    }
    activeController = null;
  };

  function toRows(values) {
    if (!Array.isArray(values)) return [];
    return values.slice(0, 10).map(function (row) {
      if (!row || typeof row !== "object") return null;
      var name = row.name || [row.first_name, row.last_name].filter(Boolean).join(" ").trim();
      return {
        name: String(name || "—"),
        email: String(row.email || ""),
        status: String(row.lifecycle_status || row.status || "")
      };
    }).filter(Boolean);
  }

  function fromServer(payload) {
    if (!payload || typeof payload !== "object") return null;
    var matched = payload.matched != null ? payload.matched : payload.count;
    var suppressed = payload.suppressed != null ? payload.suppressed : 0;
    if (!isFinite(Number(matched)) || !isFinite(Number(suppressed))) return null;
    var rows = toRows(payload.matches || payload.items || payload.contacts || []);
    return {
      source: "server",
      matched: Number(matched),
      suppressed: Number(suppressed),
      items: rows
    };
  }

  function unavailableStatus(status) {
    return status === 404 || status === 405 || status === 501 || status === 0;
  }

  ns.requestPreview = function (model, done) {
    ns.cancelPreview();
    var fallback = function (reason) {
      done(ns.sampleModeEnabled() ? ns.offlinePreview(model) : unavailable(reason));
    };

    if (ns.previewState.serverAvailable === false || typeof global.fetch !== "function") {
      fallback("unavailable");
      return;
    }

    var controller = typeof global.AbortController === "function" ? new AbortController() : null;
    activeController = controller;
    var failureStatus = 0;
    var headers = { "Content-Type": "application/json", "Accept": "application/json" };
    var token = global.localStorage && global.localStorage.getItem("gb-access-token")
      ? global.localStorage.getItem("gb-access-token")
      : (global.sessionStorage && global.sessionStorage.getItem("gb-access-token")
        ? global.sessionStorage.getItem("gb-access-token") : "");
    if (token) headers.Authorization = "Bearer " + token;
    var options = {
      method: "POST",
      headers: headers,
      body: JSON.stringify({ segment: ns.normalize(model) })
    };
    if (controller) options.signal = controller.signal;

    global.fetch(ns.PREVIEW_ENDPOINT, options).then(function (response) {
      if (activeController !== controller) return null;  
      if (!response || !response.ok) {
        failureStatus = response ? Number(response.status) || 0 : 0;
        if (response && unavailableStatus(response.status)) ns.previewState.serverAvailable = false;
        return null;
      }
      return response.json();
    }).then(function (payload) {
      if (activeController !== controller) return;
      var result = payload ? fromServer(payload) : null;
      if (result) {
        ns.previewState.serverAvailable = true;
        done(result);
      } else {
        fallback(failureStatus === 401 || failureStatus === 403 ? "denied" : "unavailable");
      }
    }).catch(function (error) {
      if (activeController !== controller) return;
      ns.previewState.serverAvailable = false;
      var status = error && error.status ? Number(error.status) : 0;
      fallback(status === 401 || status === 403 ? "denied" : "unavailable");
    });
  };

  ns.previewSourceLabel = function (result) {
    var source = result && result.source;
    if (source === "server") return ns.t("segments-preview-source-server", "Live preview from server");
    if (source === "sample") return ns.t("segments-preview-source-sample", "SAMPLE DATA — OFFLINE ESTIMATE (not from server)");
    if (source === "denied") return ns.t("segments-preview-source-denied", "Preview unavailable — access denied");
    return ns.t("segments-preview-source-unavailable", "Preview unavailable — no server response");
  };
})(window);
