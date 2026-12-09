"use strict";

/* Migration console — the only module that talks to the backend.
 *
 * Endpoint contract (issue #3131, "API and data contract (app-facing)") is the
 * source of truth for the paths below. Verified against the working tree on
 * 2026-12-08 with
 *   grep -rn "api/migrations" botserver --include=*.rs
 * which returns nothing: the migration engine (#3124) has not landed yet, so
 * every call here resolves to `engine_unavailable` and the console reports
 * that state instead of rendering invented counts.
 *
 * Nearest endpoints that DO exist today and are NOT a migration engine:
 *   POST /api/admin/migrate/office365   api_setup.rs:420 (Graph user/group sync)
 *   GET  /api/organizations/current/export   api_setup.rs:414 (JSON counts only)
 *   GET  /api/maintenance/preview             botmaintenance/create_cleanup_tables_migration.rs:64
 */

(function (namespace) {
  var M = namespace;
  var state = M.state;

  var BASE = "/api/migrations";

  function authHeaders() {
    if (window.GBShared && window.GBShared.auth && window.GBShared.auth.headers) {
      return window.GBShared.auth.headers(null, { management: true });
    }
    var token =
      (typeof window.getGBAccessToken === "function" && window.getGBAccessToken()) ||
      localStorage.getItem("gb-access-token") ||
      localStorage.getItem("management_token") ||
      sessionStorage.getItem("gb-access-token") ||
      "";
    return token ? { Authorization: "Bearer " + token } : {};
  }

  function request(path, options) {
    var settings = options || {};
    var headers = { Accept: "application/json" };
    if (settings.body !== undefined) headers["Content-Type"] = "application/json";
    var auth = authHeaders();
    Object.keys(auth).forEach(function (key) {
      headers[key] = auth[key];
    });

    return fetch(path, {
      method: settings.method || "GET",
      headers: headers,
      body: settings.body === undefined ? undefined : JSON.stringify(settings.body)
    }).then(function (response) {
      return response.text().then(function (text) {
        var payload = {};
        if (text) {
          try {
            payload = JSON.parse(text);
          } catch (err) {
            payload = { raw: text };
          }
        }
        if (response.status === 404 || response.status === 405) {
          var missing = new Error("engine_unavailable");
          missing.code = "engine_unavailable";
          missing.status = response.status;
          missing.path = path;
          throw missing;
        }
        if (!response.ok) {
          var failure = new Error("request_failed");
          failure.code = "request_failed";
          failure.status = response.status;
          failure.path = path;
          failure.detail = payload.error || payload.message || "";
          throw failure;
        }
        return payload;
      });
    });
  }

  function jobPath(suffix) {
    return BASE + "/" + encodeURIComponent(state.jobId) + (suffix || "");
  }

  function requireJob() {
    if (!state.jobId) {
      var missing = new Error("no_job");
      missing.code = "no_job";
      throw missing;
    }
  }

  var live = {
    listJobs: function () {
      return request(BASE);
    },
    getJob: function () {
      requireJob();
      return request(jobPath(""));
    },
    getInventory: function (snapshotId) {
      requireJob();
      var query = snapshotId ? "?snapshot=" + encodeURIComponent(snapshotId) : "";
      return request(jobPath("/inventory") + query);
    },
    rescan: function () {
      requireJob();
      return request(jobPath("/inventory"), { method: "POST", body: {} });
    },
    saveMap: function (body) {
      requireJob();
      return request(jobPath("/map"), { method: "PUT", body: body });
    },
    dryRun: function (body) {
      requireJob();
      return request(jobPath("/dry-run"), { method: "POST", body: body });
    },
    reportUrl: function (kind) {
      requireJob();
      return jobPath("/report") + "?kind=" + encodeURIComponent(kind || "dry-run") + "&format=json";
    }
  };

  /* Preview source (rig only): 00_preview.js builds a deterministic dataset so
   * the console can be reviewed and screenshotted while #3124 is unbuilt. It is
   * never selected unless window.GB_MIGRATION_PREVIEW === true. */
  function preview() {
    return window.GBMigrationPreview || null;
  }

  function call(liveName) {
    var args = Array.prototype.slice.call(arguments, 1);
    if (state.source === "preview") {
      var fixture = preview();
      if (fixture && typeof fixture[liveName] === "function") {
        return fixture[liveName].apply(fixture, args);
      }
      return Promise.reject(new Error("preview_unavailable"));
    }
    return live[liveName].apply(live, args);
  }

  /* Describe a failed call for the banner/live region. Never leaks a stack or
   * a hostname: the operator sees the endpoint and the HTTP status only. */
  function describe(error) {
    if (!error) return M.t("migration-engine-unknown", "The migration engine did not answer.");
    if (error.code === "engine_unavailable") {
      return M.t(
        "migration-engine-missing",
        "The migration engine is not available on this server (HTTP " +
          (error.status || 404) + " from " + (error.path || BASE) + ")."
      );
    }
    if (error.code === "no_job") {
      return M.t(
        "migration-no-job",
        "No migration job selected. Open this console from a job or add ?job=<id> to the address."
      );
    }
    if (error.code === "request_failed") {
      return M.t("migration-request-failed", "The request failed: HTTP {status} from {path}.", {
        status: error.status || 0,
        path: error.path || BASE
      });
    }
    return M.t("migration-engine-unknown", "The migration engine did not answer.");
  }

  function reportUrl() {
    return live.reportUrl("dry-run");
  }

  M.api = {
    BASE: BASE,
    request: request,
    listJobs: function () { return call("listJobs"); },
    getJob: function () { return call("getJob"); },
    getInventory: function (snapshotId) { return call("getInventory", snapshotId); },
    rescan: function () { return call("rescan"); },
    saveMap: function (body) { return call("saveMap", body); },
    dryRun: function (body) { return call("dryRun", body); },
    reportUrl: reportUrl,
    describe: describe
  };
})(window.GBMigration = window.GBMigration || {});
