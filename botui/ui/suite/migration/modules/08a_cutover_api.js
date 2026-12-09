"use strict";

/* Migration cutover — endpoint contract (#3139).
 *
 * `GET /api/migrations/:id/cutover` is the readiness/freeze/switch/verify/
 * rollback/decommission document. Every action posts a sibling path. None of
 * them exists in this tree:
 *
 *   grep -rn "api/migrations" botserver --include=*.rs   → no match
 *   ls botserver/crates | grep -i migr                    → no crate
 *
 * So each call resolves to `engine_unavailable` (02_api.js maps 404/405) and the
 * console renders the gate list with "engine required" instead of claiming a
 * cutover is possible. Adjacent, unrelated endpoints that this app never uses as
 * a substitute: POST /api/admin/migrate/office365 (Graph sync, api_setup.rs:420)
 * and GET /api/organizations/current/export (JSON counts, api_setup.rs:414).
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

  function base() {
    return M.api.BASE + "/" + encodeURIComponent(state.jobId) + "/cutover";
  }

  function requireJob() {
    if (!state.jobId) {
      var missing = new Error("no_job");
      missing.code = "no_job";
      throw missing;
    }
  }

  function request(suffix, options) {
    requireJob();
    var settings = options || {};
    return M.api.request(base() + (suffix || ""), settings);
  }

  function post(suffix, body) {
    return request(suffix, { method: "POST", body: body || {} });
  }

  function reportUrl(kind) {
    requireJob();
    return M.api.BASE + "/" + encodeURIComponent(state.jobId) +
      "/report?kind=" + encodeURIComponent(kind || "verification") + "&format=json";
  }

  /* Preview source (rig only): 08h_cutover_preview.js. Never selected unless
   * window.GB_MIGRATION_PREVIEW === true, exactly like 00_preview.js. */
  function preview() {
    return window.GBMigrationCutoverPreview || null;
  }

  function call(name, args) {
    if (state.source === "preview") {
      var fixture = preview();
      if (fixture && typeof fixture[name] === "function") {
        return fixture[name].apply(fixture, args || []);
      }
      return Promise.reject(new Error("preview_unavailable"));
    }
    if (name === "load") return request("");
    if (name === "report") return Promise.resolve({ url: reportUrl(args[0]) });
    return post("/" + name, args[0]);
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
