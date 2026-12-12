"use strict";

/* Migration cutover — endpoint contract (#3139, wired by #3325).
 *
 * `GET /api/migrations/:id/cutover` is the readiness/freeze/switch/verify/
 * rollback/decommission document. Every action posts a sibling path (see
 * 02_api.js, which owns the requests and the CSRF/cookie details). The preview
 * fixture in 08h is a fallback for the rig only: when the server answers, the
 * document and every action are real.
 *
 * Contract consumed here (all admin-only, tenant-scoped, audited):
 *   GET  .../cutover            → { gates, approvals, approvals_required,
 *                                   freeze, delta, switch, verification,
 *                                   rollback, decommission, coexistence }
 *   POST .../cutover/freeze     { cutoff_at }
 *   POST .../cutover/final-delta
 *   POST .../cutover/approve    { decision, note }
 *   POST .../cutover/switch     { surfaces }
 *   POST .../cutover/verify     { surfaces }
 *   POST .../cutover/rollback   { reason }
 *   POST .../cutover/decommission { confirm }
 *   GET  .../report?kind=verification|cutover&format=json
 */

(function (namespace) {
  var M = namespace;
  var state = M.state;

  function requireJob() {
    if (!state.jobId) {
      var missing = new Error("no_job");
      missing.code = "no_job";
      throw missing;
    }
  }

  function reportUrl(kind) {
    requireJob();
    return M.api.reportUrl(kind || "verification");
  }

  /* Preview source (rig only): 08h_cutover_preview.js. Never selected unless
   * window.GB_MIGRATION_PREVIEW === true, exactly like 00_preview.js. */
  function preview() {
    return window.GBMigrationCutoverPreview || null;
  }

  var LIVE = {
    load: function () { return M.api.cutover(); },
    freeze: function (body) { return M.api.freeze(body); },
    "final-delta": function () { return M.api.finalDelta(); },
    approve: function (body) { return M.api.approve(body); },
    switch: function (body) { return M.api.switchSurfaces(body); },
    verify: function (body) { return M.api.verify(body); },
    rollback: function (body) { return M.api.rollback(body); },
    decommission: function (body) { return M.api.decommission(body); }
  };

  function call(name, args) {
    if (state.source === "preview") {
      var fixture = preview();
      if (fixture && typeof fixture[name] === "function") {
        return fixture[name].apply(fixture, args || []);
      }
      return Promise.reject(new Error("preview_unavailable"));
    }
    if (name === "report") return Promise.resolve({ url: reportUrl(args[0]) });
    var action = LIVE[name];
    if (!action) return Promise.reject(new Error("engine_unavailable"));
    return action(args && args[0]);
  }

  M.cutoverApi = {
    load: function () { return call("load", []); },
    freeze: function (body) { return call("freeze", [body]); },
    finalDelta: function () { return call("final-delta", []); },
    approve: function (body) { return call("approve", [body]); },
    switchSurfaces: function (body) { return call("switch", [body]); },
    verify: function (body) { return call("verify", [body]); },
    rollback: function (body) { return call("rollback", [body]); },
    decommission: function (body) { return call("decommission", [body]); },
    reportUrl: reportUrl,
    report: function (kind) { return call("report", [kind]); },
    describe: function (error) { return M.api.describe(error); }
  };
})(window.GBMigration = window.GBMigration || {});
