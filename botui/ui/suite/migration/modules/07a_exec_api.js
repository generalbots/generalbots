"use strict";

/* Execution console — the job-control surface (#3135).
 *
 * Every path below is under `/api/migrations/**`, the contract published in
 * the epic (#3131, "API and data contract (app-facing)"). 02_api.js already
 * owns the transport (auth headers, JSON parsing, `engine_unavailable`), so
 * this module only builds job paths and routes preview-vs-live.
 *
 * Contract paths used here (all listed by #3131):
 *   POST /api/migrations/:id/start     pause   resume   cancel
 *   GET  /api/migrations/:id           report   events
 *
 * Four calls extend the contract because #3135 requires the capability and the
 * table in #3131 has no row for it. They are marked `extended: true` below and
 * must be added to the epic table when the engine lands (#3124):
 *   POST /api/migrations/:id/throttle   live rate change (control 4)
 *   POST /api/migrations/:id/priority   surface order (control 5)
 *   POST /api/migrations/:id/retry      retry failed items (control 3)
 *   POST /api/migrations/:id/skip       dead-letter skip with a reason (errors 4)
 *
 * Verified against this working tree on 2026-12-09:
 *   grep -rn "api/migrations" botserver --include=*.rs   # no route, no crate
 * so every live call answers 404 and the console renders the
 * `migration-engine-missing` banner instead of inventing progress. */

(function (namespace) {
  var M = namespace;
  var state = M.state;

  var BASE = (M.api && M.api.BASE) || "/api/migrations";

  var ROUTES = {
    start: { method: "POST", suffix: "/start" },
    pause: { method: "POST", suffix: "/pause" },
    resume: { method: "POST", suffix: "/resume" },
    cancel: { method: "POST", suffix: "/cancel" },
    throttle: { method: "POST", suffix: "/throttle", extended: true },
    priority: { method: "POST", suffix: "/priority", extended: true },
    retry: { method: "POST", suffix: "/retry", extended: true },
    skip: { method: "POST", suffix: "/skip", extended: true }
  };

  function jobId() {
    if (!state.jobId) {
      var missing = new Error("no_job");
      missing.code = "no_job";
      throw missing;
    }
    return state.jobId;
  }

  function jobPath(suffix) {
    return BASE + "/" + encodeURIComponent(jobId()) + (suffix || "");
  }

  /* jobPath throws when no job is selected. Callers use promises, so turn that
   * synchronous throw into a rejection instead of letting it escape connect(). */
  function guarded(work) {
    try {
      return Promise.resolve(work());
    } catch (err) {
      return Promise.reject(err);
    }
  }

  function codedError(code) {
    var error = new Error(code);
    error.code = code;
    return error;
  }

  function previewUnavailable() {
    return codedError("preview_unavailable");
  }

  function staleScope() {
    return codedError("stale_scope");
  }

  function isStale(error) {
    return !!error && error.code === "stale_scope";
  }

  function isPreviewUnavailable(error) {
    return !!error && error.code === "preview_unavailable";
  }

  function transport() {
    if (M.api && typeof M.api.request === "function") return M.api.request;
    return null;
  }

  /* A request belongs to the source and job selected when it started. A late
   * answer from a previous source or job is discarded instead of being applied
   * to the new selection. */
  function scopeKey() {
    return String(state.source || "") + "\u0000" +
      String(state.jobId === null || state.jobId === undefined ? "" : state.jobId);
  }

  function discardLate(token, promise) {
    return Promise.resolve(promise).then(function (value) {
      if (token !== scopeKey()) throw staleScope();
      return value;
    }, function (error) {
      if (token !== scopeKey()) throw staleScope();
      throw error;
    });
  }

  /* Branch on the selected source before resolving any fixture. Preview mode
   * only ever calls a local method; a missing module, missing method or fixture
   * failure settles as local preview_unavailable and can never reach live. */
  function localCall(name, args) {
    var token = scopeKey();
    return Promise.resolve().then(function () {
      var fixture = window.GBMigrationExecPreview;
      if (!fixture || typeof fixture[name] !== "function") throw previewUnavailable();
      return fixture[name].apply(fixture, args || []);
    }).then(function (value) {
      if (token !== scopeKey()) throw staleScope();
      return value;
    }, function () {
      if (token !== scopeKey()) throw staleScope();
      throw previewUnavailable();
    });
  }

  function liveCall(work) {
    var token = scopeKey();
    return discardLate(token, guarded(work));
  }

  /* Preview mode answers from the local fixture; live mode always goes through
   * 02_api.js so there is exactly one place that knows about tokens/errors. */
  function send(name, body) {
    if (state.source === "preview") return localCall(name, [body || {}]);
    return liveCall(function () {
      var request = transport();
      if (!request) throw codedError("engine_unavailable");
      var route = ROUTES[name];
      return request(jobPath(route.suffix), { method: route.method, body: body || {} });
    });
  }

  function snapshot() {
    if (state.source === "preview") return localCall("snapshot", []);
    return liveCall(function () {
      var request = transport();
      if (!request) throw codedError("engine_unavailable");
      return request(jobPath(""));
    });
  }

  function report(kind, format) {
    if (state.source === "preview") return localCall("report", [kind]);
    return liveCall(function () {
      var request = transport();
      if (!request) throw codedError("engine_unavailable");
      var query = "?kind=" + encodeURIComponent(kind || "execution") +
        "&format=" + encodeURIComponent(format || "json");
      return request(jobPath("/report") + query);
    });
  }

  function reportUrl(kind, format) {
    if (state.source === "preview" || !state.jobId) return "";
    try {
      return jobPath("/report") +
        "?kind=" + encodeURIComponent(kind || "execution") +
        "&format=" + encodeURIComponent(format || "json");
    } catch (err) {
      return "";
    }
  }

  function eventsUrl() {
    if (state.source === "preview" || !state.jobId) return "";
    try {
      return jobPath("/events");
    } catch (err) {
      return "";
    }
  }

  /* A control call that the server did not accept must never leave the console
   * claiming a state the engine never reached: the caller re-reads the job.
   * 02_api.js already owns the operator-facing wording for every error code,
   * so this is a straight delegation instead of a second vocabulary. */
  function describe(error) {
    if (M.api && typeof M.api.describe === "function") return M.api.describe(error);
    if (isPreviewUnavailable(error)) {
      return M.t("migration-preview-unavailable",
        "Preview data is unavailable. No server request was sent.");
    }
    return M.t("migration-engine-unknown", "The migration engine did not answer.");
  }

  M.execApi = {
    BASE: BASE,
    ROUTES: ROUTES,
    jobPath: jobPath,
    start: function (body) { return send("start", body); },
    pause: function (body) { return send("pause", body); },
    resume: function (body) { return send("resume", body); },
    resumePreview: function () {
      if (state.source === "preview") return localCall("resumePreview", []);
      return liveCall(function () {
        var request = transport();
        if (!request) throw codedError("engine_unavailable");
        return request(jobPath("/resume-preview"));
      });
    },
    cancel: function (body) { return send("cancel", body); },
    throttle: function (body) { return send("throttle", body); },
    priority: function (body) { return send("priority", body); },
    retry: function (body) { return send("retry", body); },
    skip: function (body) { return send("skip", body); },
    snapshot: snapshot,
    report: report,
    reportUrl: reportUrl,
    eventsUrl: eventsUrl,
    describe: describe,
    isStale: isStale,
    isPreviewUnavailable: isPreviewUnavailable,
    scopeKey: scopeKey
  };
})(window.GBMigration = window.GBMigration || {});
