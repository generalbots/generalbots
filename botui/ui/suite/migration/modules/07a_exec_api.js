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

  function preview() {
    return state.source === "preview" ? window.GBMigrationExecPreview || null : null;
  }

  function transport() {
    if (M.api && typeof M.api.request === "function") return M.api.request;
    return null;
  }

  /* Preview mode answers from the local fixture; live mode always goes through
   * 02_api.js so there is exactly one place that knows about tokens/errors. */
  function send(name, body) {
    var fixture = preview();
    if (fixture) {
      if (typeof fixture[name] === "function") return fixture[name](body || {});
      return Promise.reject(new Error("preview_unavailable"));
    }
    return guarded(function () {
      var request = transport();
      if (!request) throw new Error("engine_unavailable");
      var route = ROUTES[name];
      return request(jobPath(route.suffix), { method: route.method, body: body || {} });
    });
  }

  function snapshot() {
    var fixture = preview();
    if (fixture) return Promise.resolve(fixture.snapshot());
    return guarded(function () {
      var request = transport();
      if (!request) throw new Error("engine_unavailable");
      return request(jobPath(""));
    });
  }

  function report(kind, format) {
    var fixture = preview();
    if (fixture) return fixture.report(kind);
    return guarded(function () {
      var request = transport();
      if (!request) throw new Error("engine_unavailable");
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
    return M.api.describe(error);
  }

  M.execApi = {
    BASE: BASE,
    ROUTES: ROUTES,
    jobPath: jobPath,
    start: function (body) { return send("start", body); },
    pause: function (body) { return send("pause", body); },
    resume: function (body) { return send("resume", body); },
    resumePreview: function () {
      var fixture = preview();
      if (fixture) return Promise.resolve(fixture.resumePreview());
      return guarded(function () {
        return transport()(jobPath("/resume-preview"));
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
    describe: describe
  };
})(window.GBMigration = window.GBMigration || {});
