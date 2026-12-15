"use strict";

/* Migration console — the only module that talks to the backend.
 *
 * #3325 wires the job-scoped surface under `/api/migrations/:id`:
 * inventory/rescan, map, dry-run, report, the cutover document and its
 * freeze/final-delta/approve/switch/verify/rollback/decommission actions, and
 * the decommission manifest. Calls are cookie-authenticated, carry the CSRF
 * token for writes, and only send a bearer when the page already has one.
 *
 * A 404/405 still resolves to `engine_unavailable`, so an older server renders
 * the console's "engine missing" state instead of invented counts.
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

  /* The console is cookie-authenticated: the session cookie and the CSRF cookie
   * travel with every call. A readable bearer is optional, never required. */
  function csrfToken() {
    try {
      if (window.GBSecurity && typeof window.GBSecurity.getCsrfToken === "function") {
        var live = window.GBSecurity.getCsrfToken();
        if (live) return live;
      }
    } catch (ignore) {   }
    var cookies = String(document.cookie || "").split(";");
    for (var index = 0; index < cookies.length; index += 1) {
      var cookie = cookies[index].trim();
      if (cookie.indexOf("csrf_token=") === 0) {
        return decodeURIComponent(cookie.substring("csrf_token=".length));
      }
    }
    var meta = document.querySelector('meta[name="csrf-token"]');
    return meta && meta.content ? String(meta.content) : "";
  }

  function realJobId(value) {
    return !!value && String(value) !== "job-preview";
  }

  function request(path, options) {
    var settings = options || {};
    var method = String(settings.method || "GET").toUpperCase();
    var headers = { Accept: "application/json" };
    if (settings.body !== undefined) headers["Content-Type"] = "application/json";
    var auth = authHeaders();
    Object.keys(auth).forEach(function (key) {
      headers[key] = auth[key];
    });
    if (["POST", "PUT", "PATCH", "DELETE"].indexOf(method) !== -1) {
      var csrf = csrfToken();
      if (csrf) headers["X-CSRF-Token"] = csrf;
    }

    return fetch(path, {
      method: method,
      credentials: "same-origin",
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
        if (response.status === 404 || response.status === 405 || response.status === 410) {
          const jobScoped = path.indexOf(BASE + "/") === 0 && path.length > BASE.length + 1;
          const serverPayload = payload && typeof payload === "object" && !payload.raw && Object.keys(payload).length > 0;
          const jobMissing = realJobId(state.jobId) && jobScoped &&
            (response.status === 410 || (response.status === 404 && serverPayload));
          const missing = new Error(jobMissing ? "job_missing" : "engine_unavailable");
          missing.code = jobMissing ? "job_missing" : "engine_unavailable";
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
        failure.detailCode = typeof payload.code === "string" ? payload.code : "";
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
    getMap: function () {
      requireJob();
      return request(jobPath("/map"));
    },
    dryRun: function (body) {
      requireJob();
      return request(jobPath("/dry-run"), { method: "POST", body: body });
    },
    cutover: function () {
      requireJob();
      return request(jobPath("/cutover"));
    },
    freeze: function (body) {
      requireJob();
      return request(jobPath("/cutover/freeze"), { method: "POST", body: body });
    },
    finalDelta: function () {
      requireJob();
      return request(jobPath("/cutover/final-delta"), { method: "POST", body: {} });
    },
    approve: function (body) {
      requireJob();
      return request(jobPath("/cutover/approve"), { method: "POST", body: body });
    },
    switchSurfaces: function (body) {
      requireJob();
      return request(jobPath("/cutover/switch"), { method: "POST", body: body });
    },
    verify: function (body) {
      requireJob();
      return request(jobPath("/cutover/verify"), { method: "POST", body: body });
    },
    rollback: function (body) {
      requireJob();
      return request(jobPath("/cutover/rollback"), { method: "POST", body: body });
    },
    decommission: function (body) {
      requireJob();
      return request(jobPath("/cutover/decommission"), { method: "POST", body: body });
    },
    manifestUrl: function (format) {
      requireJob();
      return jobPath("/decommission/manifest") + "?format=" + encodeURIComponent(format || "json");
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
    if (error.code === "job_missing") {
      return M.t(
        "migration-job-missing",
        "This migration job no longer exists on the server. Its data may have been deleted; pick another job."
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
    getMap: function () { return call("getMap"); },
    saveMap: function (body) { return call("saveMap", body); },
    dryRun: function (body) { return call("dryRun", body); },
    cutover: function () { return call("cutover"); },
    freeze: function (body) { return call("freeze", body); },
    finalDelta: function () { return call("finalDelta"); },
    approve: function (body) { return call("approve", body); },
    switchSurfaces: function (body) { return call("switchSurfaces", body); },
    verify: function (body) { return call("verify", body); },
    rollback: function (body) { return call("rollback", body); },
    decommission: function (body) { return call("decommission", body); },
    manifestUrl: function (format) { return live.manifestUrl(format); },
    reportUrl: reportUrl,
    csrfToken: csrfToken,
    describe: describe
  };
})(window.GBMigration = window.GBMigration || {});
