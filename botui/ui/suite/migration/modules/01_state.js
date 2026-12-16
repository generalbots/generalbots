"use strict";

/* Migration console — shared state, translation and formatting helpers.
 *
 * The console is the truth layer of the Migration app (#3134): it reads the
 * inventory snapshot, the mapping draft and the dry-run report. It never
 * writes to the source and never invents a count: every number rendered here
 * came from one of the `/api/migrations/**` responses (02_api.js). */

(function (namespace) {
  var M = namespace || {};

  /* Item and conflict vocabulary shared by every module. */
  var SURFACES = ["identity", "mail", "calendar", "contacts", "files", "knowledge", "bots", "settings"];
  var CONFLICT_CLASSES = ["blocking", "warning", "info"];

  var state = {
    page: "overview",
    jobs: [],
    draft: null,
    job: null,
    admin: false,
    filters: { source: "", state: "", query: "" },
    jobId: null,
    /* "live" talks to /api/migrations/**; "preview" renders the local fixture
     * from 00_preview.js and is only reachable when a rig sets
     * window.GB_MIGRATION_PREVIEW = true. */
    source: window.GB_MIGRATION_PREVIEW === true ? "preview" : "live",
    engine: { available: false, checked: false, message: "" },
    inventory: {
      snapshotId: null,
      snapshots: [],
      surface: "all",
      status: "all",
      query: "",
      surfaces: [],
      totals: null,
      tables: [],
      nodes: [],
      items: [],
      loadedAt: null
    },
    mapping: {
      rows: [],
      selected: {},
      version: null,
      savedVersion: null,
      dirty: false,
      availableTargets: [],
      matches: [],
      unmatchedCount: 0,
      scope: { jobId: null, target: "", source: "" }
    },
    dryRun: {
      status: "none",
      mode: "none",
      kind: "",
      verified: false,
      result: null,
      staleReason: "",
      accepted: {},
      mapVersionAtRun: null,
      snapshotIdAtRun: null,
      runGeneration: 0
    }
  };

  /* ---------------------------------------------------------------------
   * Translation: every visible string goes through gbT (i18n catalogs in
   * botlib/locales/<locale>/migration.ftl). The fallback is the English
   * text, never a hardcoded label in the render path.
   * ------------------------------------------------------------------- */
  function t(key, fallback, params) {
    if (typeof window.gbT === "function") {
      return window.gbT(key, fallback, params);
    }
    var text = fallback === undefined ? key : String(fallback);
    if (params && typeof params === "object") {
      Object.keys(params).forEach(function (name) {
        text = text.replace(new RegExp("\\{\\s*" + name + "\\s*\\}", "g"), String(params[name]));
      });
    }
    return text;
  }

  function fmtInt(value) {
    var number = Number(value);
    if (!isFinite(number)) return "—";
    return new Intl.NumberFormat(document.documentElement.lang || "en").format(number);
  }

  function fmtBytes(value) {
    var bytes = Number(value);
    if (!isFinite(bytes) || bytes < 0) return "—";
    var units = ["B", "KB", "MB", "GB", "TB"];
    var index = 0;
    var size = bytes;
    while (size >= 1024 && index < units.length - 1) {
      size = size / 1024;
      index += 1;
    }
    var rounded = index === 0 ? String(Math.round(size)) : size.toFixed(size >= 10 ? 0 : 1);
    return rounded + " " + units[index];
  }

  /* Compose a catalogue key from parts. Kept out of the t("...") call sites so
   * the i18n gate never reads a partial prefix as a missing key. */
  function key() {
    return "migration-" + Array.prototype.slice.call(arguments).join("-");
  }

  function surfaceLabel(name) {
    return t(key("surface", name), name);
  }

  function stateAssumeTone(status) {
    if (status === "blocking" || status === "blocked") return "danger";
    if (status === "warning" || status === "stale") return "warn";
    if (status === "ready") return "ok";
    return "info";
  }

  function el(tag, className, text) {
    var node = document.createElement(tag);
    if (className) node.className = className;
    if (text !== undefined && text !== null) node.textContent = String(text);
    return node;
  }

  /* Tiny tolerant reader: the engine (#3124) owns the payload shape, so read
   * a value from the first alias that exists instead of inventing defaults. */
  function pick(source, keys, fallback) {
    if (!source || typeof source !== "object") return fallback;
    for (var i = 0; i < keys.length; i += 1) {
      var value = source[keys[i]];
      if (value !== undefined && value !== null) return value;
    }
    return fallback;
  }

  function status(message, tone) {
    var region = document.querySelector("[data-status]");
    if (!region) return;
    region.textContent = message || "";
    if (tone) region.setAttribute("data-tone", tone);
    else region.removeAttribute("data-tone");
  }

  M.t = t;
  M.state = state;
  M.SURFACES = SURFACES;
  M.CONFLICT_CLASSES = CONFLICT_CLASSES;
  M.fmtInt = fmtInt;
  M.fmtBytes = fmtBytes;
  M.surfaceLabel = surfaceLabel;
  M.key = key;
  M.toneFor = stateAssumeTone;
  M.el = el;
  M.pick = pick;
  M.status = status;
  M.isPreview = function () { return state.source === "preview"; };

  M.escape = function (value) { return String(value == null ? "" : value).replace(/[&<>"']/g, function (c) { return ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]; }); };
  M.request = async function (path, options) {
    options = options || {}; var headers = Object.assign({ "Accept": "application/json" }, options.headers || {});
    var security = window.GBSecurity;
    var token = security && (security.getToken ? security.getToken() : security.token);
    if (token) headers.Authorization = "Bearer " + token;
    if (options.body) headers["Content-Type"] = "application/json";
    var tries = options.method && options.method !== "GET" ? 1 : 2;
    for (var i = 0; i < tries; i++) {
      try {
        var response = await fetch(path, Object.assign({}, options, { headers: headers, credentials: "same-origin" }));
        var body = await response.json().catch(function () { return {}; });
        if (!response.ok) { var err = new Error(body.message || body.error || response.statusText); err.status = response.status; err.requestId = response.headers.get("x-request-id") || body.request_id || "—"; throw err; }
        return body;
      } catch (error) { if (error.status || i + 1 === tries) throw error; }
    }
  };
  M.showError = function (error, retry) {
    var content = document.querySelector("[data-content]"); if (!content) return;
    var request = error.requestId || "—";
    content.innerHTML = '<section class="migration-card"><h2>' + M.t("migration-load-error", "Could not load migration data") + '</h2><p>' + M.escape(error.message) + '</p><p>' + M.t("migration-request-id", "Request id") + ': ' + M.escape(request) + '</p><button data-retry>' + M.t("migration-retry", "Retry") + '</button></section>';
    content.querySelector("[data-retry]").addEventListener("click", retry);
  };
  M.loadJobs = async function () { var data = await M.request("/api/admin/migrations"); M.state.jobs = data.jobs || data.items || []; };

  window.GBMigration = M;
})(window.GBMigration || {});
