"use strict";

/* Migration cutover — operations (#3139).
 *
 * One place that turns a button into an engine call: it refuses when the gate
 * says the step is not allowed, marks the button busy, ingests the document the
 * engine returns and reports the outcome in the console's live region. The
 * mount (08g) owns the DOM; this module owns the requests.
 */

(function (namespace) {
  var M = namespace;
  var C = M.cutover;
  var state = M.state;

  function refresh() {
    if (M.cutoverMount && typeof M.cutoverMount.render === "function") M.cutoverMount.render();
  }

  var latestLoad = 0;

  function load() {
    var loadId = ++latestLoad;
    var jobId = state.jobId;
    if (!state.jobId && state.source !== "preview") {
      var missing = new Error("no_job");
      missing.code = "no_job";
      C.fail(missing);
      refresh();
      M.status(M.cutoverApi.describe(missing), "error");
      return Promise.resolve(false);
    }
    M.status(M.t("migration-cutover-loading", "Reading the cutover document from the engine…"), "info");
    return M.cutoverApi.load().then(function (document) {
      if (loadId !== latestLoad || jobId !== state.jobId) return false;
      state.cutover.impactJobId = jobId;
      state.cutover.impactStale = false;
      C.ingest(document);
      refresh();
      M.status(M.t("migration-cutover-loaded", "Cutover document loaded."), "ok");
      return true;
    }).catch(function (error) {
      if (loadId !== latestLoad || jobId !== state.jobId) return false;
      state.cutover.impactJobId = null;
      state.cutover.impactStale = false;
      C.fail(error);
      refresh();
      M.status(M.cutoverApi.describe(error), "error");
      return false;
    });
  }

  function ingestResponse(payload) {
    var full = payload && (payload.gates || payload.freeze || payload.approvals || payload.switch);
    if (full) {
      C.ingest(payload);
    } else if (payload) {
      var current = C.payload();
      Object.keys(payload).forEach(function (key) {
        current[key] = payload[key];
      });
      C.ingest(current);
    }
    refresh();
  }

  function run(name, request, gate) {
    var action = gate || name;
    if (!C.enabled(action)) {
      M.status(C.whyDisabled(action), "error");
      return Promise.resolve(false);
    }
    ++latestLoad;
    var jobId = state.jobId;
    C.busy(name);
    return request().then(function (payload) {
      C.busy("");
      if (jobId !== state.jobId) return false;
      ++latestLoad;
      state.cutover.impactJobId = jobId;
      state.cutover.impactStale = false;
      ingestResponse(payload);
      M.status(M.t("migration-cutover-action-done", "The engine recorded the step."), "ok");
      return true;
    }).catch(function (error) {
      C.busy("");
      if (jobId !== state.jobId) return false;
      var code = error && (error.detailCode || error.code);
      if (code === "xrm_cutover_revision_changed") {
        state.cutover.impactStale = true;
        M.status(M.t("migration-rollback-impact-obsolete",
          "This assessment is obsolete: the cutover revision changed. Refresh before using it."), "error");
      } else if (code === "xrm_cutover_recovery_expired") {
        M.status(M.t("migration-rollback-impact-expired",
          "The recorded recovery deadline has passed."), "error");
      } else {
        M.status(M.cutoverApi.describe(error), "error");
      }
      refresh();
      return false;
    });
  }

  function value(selector) {
    var node = document.querySelector(selector);
    return node ? node.value : "";
  }

  function actions() {
    return {
      "refresh-impact": load,
      approve: function () {
        return run("approve", function () {
          return M.cutoverApi.approve({
            decision: "approved",
            note: value("[data-cutover-approval-note]").trim()
          });
        });
      },
      freeze: function () {
        var draft = state.cutover.freezeDraft;
        if (!draft) {
          M.status(M.t("migration-cutover-freeze-needs-cutoff",
            "Choose the cutoff time before scheduling the freeze."), "error");
          return Promise.resolve(false);
        }
        return run("freeze", function () {
          return M.cutoverApi.freeze({ cutoff_at: new Date(draft).toISOString() });
        });
      },
      "final-delta": function () {
        return run("final-delta", function () {
          return M.cutoverApi.finalDelta();
        }, "freeze");
      },
      switch: function () {
        return run("switch", function () {
          return M.cutoverApi.switchSurfaces({
            surfaces: ["mail", "identity", "calendar", "contacts", "files", "bots"]
          });
        });
      },
      verify: function () {
        return run("verify", function () {
          return M.cutoverApi.verify({
            surfaces: ["mail", "identity", "calendar", "contacts", "files", "bots", "knowledge", "settings"]
          });
        });
      },
      rollback: function () {
        if (!state.cutover.rollbackReason) {
          M.status(M.t("migration-cutover-rollback-needs-reason",
            "A written reason is required to roll back."), "error");
          return Promise.resolve(false);
        }
        if (value("[data-cutover-rollback-confirm]").trim() !== "ROLLBACK") {
          M.status(M.t("migration-cutover-rollback-confirm-mismatch",
            "Type ROLLBACK to confirm the rollback."), "error");
          return Promise.resolve(false);
        }
        if (state.cutover.impactStale) {
          M.status(M.t("migration-rollback-impact-refresh-required",
            "The impact assessment is obsolete. Refresh it before rolling back."), "error");
          return Promise.resolve(false);
        }
        return run("rollback", function () {
          var impact = state.cutover.impactJobId === state.jobId && C.section("rollback_impact");
          return M.cutoverApi.rollback({
            reason: state.cutover.rollbackReason,
            impact_revision: impact && impact.cutover_revision || null,
            impact_observation: impact && impact.observation_id || null
          });
        });
      },
      decommission: function () {
        if (value("[data-cutover-archive-confirm]").trim() !== "ARCHIVE") {
          M.status(M.t("migration-cutover-decommission-confirm-mismatch",
            "Type ARCHIVE to confirm the decommission."), "error");
          return Promise.resolve(false);
        }
        return run("decommission", function () {
          return M.cutoverApi.decommission({ confirm: "ARCHIVE" });
        });
      },
      "verify-report": function () {
        if (!C.engine()) {
          M.status(C.whyDisabled("verify-report"), "error");
          return Promise.resolve(false);
        }
        window.GBOpen.external(M.cutoverApi.reportUrl("verification"));
        M.status(M.t("migration-cutover-verify-downloading",
          "The verification report is opening in a new tab."), "ok");
        return Promise.resolve(true);
      },
      "manifest-json": function () {
        window.GBOpen.external(M.api.manifestUrl("json"));
        M.status(M.t("migration-cutover-manifest-downloading",
          "The decommission manifest is opening in a new tab."), "ok");
        return Promise.resolve(true);
      },
      "manifest-csv": function () {
        window.GBOpen.external(M.api.manifestUrl("csv"));
        M.status(M.t("migration-cutover-manifest-downloading",
          "The decommission manifest is opening in a new tab."), "ok");
        return Promise.resolve(true);
      },
      "copy-job": function () {
        var text = String(state.jobId || "");
        if (!text) {
          M.status(M.t("migration-cutover-coexist-no-job",
            "No job is selected, so the handoff carries no context."), "error");
          return Promise.resolve(false);
        }
        if (!navigator.clipboard || !navigator.clipboard.writeText) {
          M.status(M.t("migration-cutover-coexist-copy-failed",
            "The browser refused the clipboard."), "error");
          return Promise.resolve(false);
        }
        return navigator.clipboard.writeText(text).then(function () {
          M.status(M.t("migration-cutover-coexist-copied", "Job id copied."), "ok");
          return true;
        }).catch(function () {
          M.status(M.t("migration-cutover-coexist-copy-failed",
            "The browser refused the clipboard."), "error");
          return false;
        });
      }
    };
  }

  M.cutoverActions = { load: load, run: run, actions: actions, ingestResponse: ingestResponse };
})(window.GBMigration = window.GBMigration || {});
