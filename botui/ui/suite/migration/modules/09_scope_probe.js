"use strict";

/* #3138 — read-only probe of the target surfaces.
 *
 * The scope map can only claim that a target exists; the probe proves it for
 * the signed-in user. One GET per scope through `M.api.request`, which already
 * carries the management token, and the result is classified from the HTTP
 * status instead of being guessed:
 *
 *   200        answers      the surface exists and this user may read it
 *   401 / 403  denied       the route exists, the role cannot read it
 *   404 / 405  no route     not registered in this build
 *   other      failed       the route exists and answered with an error
 *
 * Nothing is written, nothing is retried in a loop, and a failure is shown as
 * that failure instead of being softened into a count.
 */

(function (namespace) {
  var M = namespace;

  var results = {};
  var lastRun = null;
  var running = null;

  function classify(error) {
    var status = error && error.status ? Number(error.status) : 0;
    if (status === 401 || status === 403) return "denied";
    if (status === 404 || status === 405) return "missing";
    if (error && error.code === "engine_unavailable") return "missing";
    return "error";
  }

  function probeOne(scope) {
    if (!scope || !scope.probe) {
      return Promise.resolve({ state: "unprobed", status: 0, path: "" });
    }
    if (!M.api || typeof M.api.request !== "function") {
      return Promise.resolve({ state: "error", status: 0, path: scope.probe.path });
    }
    return M.api.request(scope.probe.path, { method: scope.probe.method || "GET" }).then(
      function () {
        return { state: "ok", status: 200, path: scope.probe.path };
      },
      function (error) {
        return {
          state: classify(error),
          status: (error && error.status) || 0,
          path: scope.probe.path
        };
      }
    );
  }

  function probeAll() {
    if (running) return running;
    var listed = (M.scopes.LIST || []).filter(function (scope) {
      return scope.probe;
    });
    var calls = listed.map(function (scope) {
      return probeOne(scope).then(function (result) {
        results[scope.id] = result;
      });
    });
    running = Promise.all(calls).then(function () {
      running = null;
      lastRun = new Date().toISOString();
      return results;
    });
    return running;
  }

  function resultFor(id) {
    return results[id] || { state: "unprobed", status: 0, path: "" };
  }

  function stateText(state) {
    if (state === "ok") return M.t("migration-scope-state-ok", "Answers");
    if (state === "denied") return M.t("migration-scope-state-denied", "Denied");
    if (state === "missing") return M.t("migration-scope-state-missing", "No route");
    if (state === "error") return M.t("migration-scope-state-error", "Failed");
    return M.t("migration-scope-state-unprobed", "Not probed");
  }

  /* Pill class from the shared stylesheet: a live surface is green, a route
   * that is missing is red, anything else is neutral. */
  function pillState(state) {
    if (state === "ok") return { attribute: "data-state", value: "ready" };
    if (state === "missing") return { attribute: "data-class", value: "blocking" };
    if (state === "denied") return { attribute: "data-class", value: "warning" };
    return { attribute: "data-class", value: "info" };
  }

  M.scopes = M.scopes || {};
  M.scopes.probe = {
    all: probeAll,
    one: probeOne,
    resultFor: resultFor,
    stateText: stateText,
    pillState: pillState,
    lastRun: function () {
      return lastRun;
    }
  };
})(window.GBMigration);
