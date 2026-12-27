"use strict";

/* Export bundle direct import (#4757): upload -> dry run -> apply -> report and
 * audit, independent of the resumable ZIP job worker. The sample fixture uses
 * the same panel so a fresh workspace can review the whole flow without an
 * external archive. Every count comes from the server response. */

(function (namespace) {
  var M = namespace;

  var state = {
    importId: null,
    dryRun: null,
    verification: null,
    report: null,
    audit: null,
    resumable: false,
    busy: false,
    busyText: "",
    message: "",
    tone: "",
    generation: 0
  };

  function q(selector, root) {
    return (root || document).querySelector(selector);
  }

  function t(key, fallback, params) {
    return M.t(key, fallback, params);
  }

  function sourceScope() {
    return String(M.state.source || "");
  }

  function importPath(suffix) {
    return "/api/migration/import/" + encodeURIComponent(state.importId) + (suffix || "");
  }

  function render() {
    if (M.bundleImportRender && typeof M.bundleImportRender.render === "function") {
      M.bundleImportRender.render();
    }
  }

  function setStatus(message, tone) {
    state.message = message || "";
    state.tone = tone || "";
    M.status(state.message, state.tone === "error" ? "error" : state.tone === "ok" ? "ok" : "info");
    render();
  }

  function reset() {
    state.generation += 1;
    state.importId = null;
    state.dryRun = null;
    state.verification = null;
    state.report = null;
    state.audit = null;
    state.resumable = false;
    state.busy = false;
    state.busyText = "";
    state.message = "";
    state.tone = "";
    render();
  }

  function ingest(payload, resumable) {
    if (!payload || !payload.import_id) return false;
    state.importId = payload.import_id;
    state.dryRun = payload.dry_run || state.dryRun;
    state.verification = payload.verification || null;
    state.report = state.verification || null;
    state.audit = null;
    state.resumable = resumable === true || payload.resumable === true;
    return true;
  }

  function readFile(file) {
    return new Promise(function (resolve, reject) {
      var reader = new FileReader();
      reader.onerror = function () { reject(new Error("read_failed")); };
      reader.onabort = function () { reject(new Error("read_failed")); };
      reader.onload = function () {
        var result = String(reader.result || "");
        var comma = result.indexOf(",");
        resolve(comma >= 0 ? result.slice(comma + 1) : result);
      };
      reader.readAsDataURL(file);
    });
  }

  function failed(error, fallbackKey, fallback) {
    if (error && error.status && M.api && typeof M.api.describe === "function") {
      return M.api.describe(error);
    }
    return t(fallbackKey, fallback);
  }

  function uploadDryRun(file) {
    if (M.state.source === "preview" || state.busy) return Promise.resolve(null);
    if (!file) {
      setStatus(t("migration-bundle-choose", "Choose a ZIP file first."), "error");
      return Promise.resolve(null);
    }
    if (file.size === 0 || file.size > 25 * 1024 * 1024) {
      setStatus(t("migration-bundle-size", "Choose a ZIP file up to 25 MiB."), "error");
      return Promise.resolve(null);
    }
    var generation = ++state.generation;
    var scope = sourceScope();
    state.busy = true;
    state.busyText = t("migration-bundle-reading", "Reading the export bundle…");
    state.message = "";
    render();
    return readFile(file).then(function (encoded) {
      if (generation !== state.generation || scope !== sourceScope()) return null;
      return M.api.request("/api/migration/import", {
        method: "POST",
        body: { bundle_base64: encoded, filename: file.name, resumable: false }
      });
    }).then(function (payload) {
      if (generation !== state.generation || scope !== sourceScope()) return null;
      if (!ingest(payload, false)) throw new Error("missing import id");
      state.busy = false;
      state.busyText = "";
      setStatus(t("migration-bundle-dryrun-done",
        "Export bundle dry run finished. Nothing was imported."), "ok");
      return payload;
    }).catch(function (error) {
      if (generation !== state.generation) return null;
      state.busy = false;
      state.busyText = "";
      setStatus(failed(error, "migration-bundle-read-failed", "The ZIP could not be read."), "error");
      return null;
    });
  }

  function seedFixture(mode) {
    if (M.state.source === "preview" || state.busy) return Promise.resolve(null);
    var resumable = mode === "zip-job";
    var generation = ++state.generation;
    var scope = sourceScope();
    state.busy = true;
    state.busyText = t("migration-loading", "Reading the job from the server…");
    state.message = "";
    render();
    return M.api.request("/api/migration/fixture", {
      method: "POST",
      body: { resumable: resumable }
    }).then(function (payload) {
      if (generation !== state.generation || scope !== sourceScope()) return null;
      if (!payload || !payload.import_id) throw new Error("missing fixture import");
      state.busy = false;
      state.busyText = "";
      if (!ingest(payload, resumable)) throw new Error("missing fixture import");
      if (resumable) {
        if (payload.job_id) {
          if (M.resumeReview && typeof M.resumeReview.close === "function") {
            M.resumeReview.close(false);
          }
          M.state.jobId = payload.job_id;
          if (M.execStream && typeof M.execStream.connect === "function") {
            M.execStream.connect();
          }
        }
        setStatus(t("migration-fixture-job-ready",
          "Sample ZIP job ready. Review its dry-run counts and start it when ready."), "ok");
      } else {
        setStatus(t("migration-fixture-export-ready",
          "Sample export bundle loaded. Review the dry run, then apply it."), "ok");
      }
      return payload;
    }).catch(function (error) {
      if (generation !== state.generation) return null;
      state.busy = false;
      state.busyText = "";
      setStatus(failed(error, "migration-engine-unknown",
        "The migration engine did not answer."), "error");
      return null;
    });
  }

  function apply() {
    if (state.busy || !state.importId || state.resumable) return Promise.resolve(null);
    var generation = state.generation;
    var scope = sourceScope();
    state.busy = true;
    state.busyText = t("migration-bundle-applying", "Applying the import…");
    render();
    return M.api.request(importPath("/apply"), { method: "POST", body: {} }).then(function (payload) {
      if (generation !== state.generation || scope !== sourceScope()) return null;
      state.busy = false;
      state.busyText = "";
      state.verification = payload && payload.verification ? payload.verification : payload;
      state.report = state.verification;
      if (payload && payload.dry_run) state.dryRun = payload.dry_run;
      setStatus(t("migration-bundle-applied",
        "Import applied. Review the verification report and audit trail."), "ok");
      return payload;
    }).catch(function (error) {
      if (generation !== state.generation) return null;
      state.busy = false;
      state.busyText = "";
      setStatus(failed(error, "migration-engine-unknown",
        "The migration engine did not answer."), "error");
      return null;
    });
  }

  function loadReport() {
    if (state.busy || !state.importId || state.resumable) return Promise.resolve(null);
    var generation = state.generation;
    var scope = sourceScope();
    return M.api.request(importPath("/report")).then(function (payload) {
      if (generation !== state.generation || scope !== sourceScope()) return null;
      var report = payload && payload.verification ? payload.verification : payload;
      state.report = report;
      if (report && report.phase === "verification") state.verification = report;
      if (payload && payload.dry_run && !state.dryRun) state.dryRun = payload.dry_run;
      setStatus(t("migration-bundle-report-loaded", "Verification report loaded."), "ok");
      return payload;
    }).catch(function (error) {
      if (generation !== state.generation) return null;
      setStatus(failed(error, "migration-engine-unknown",
        "The migration engine did not answer."), "error");
      return null;
    });
  }

  function loadAudit() {
    if (state.busy || !state.importId || state.resumable) return Promise.resolve(null);
    var generation = state.generation;
    var scope = sourceScope();
    return M.api.request(importPath("/audit")).then(function (payload) {
      if (generation !== state.generation || scope !== sourceScope()) return null;
      state.audit = payload && Array.isArray(payload.events)
        ? payload.events
        : (Array.isArray(payload) ? payload : []);
      setStatus(t("migration-bundle-audit-loaded", "Audit events loaded."), "ok");
      return payload;
    }).catch(function (error) {
      if (generation !== state.generation) return null;
      setStatus(failed(error, "migration-engine-unknown",
        "The migration engine did not answer."), "error");
      return null;
    });
  }

  function wire(root) {
    if (!root || root.__gbBundleImportWired) return;
    root.__gbBundleImportWired = true;
    root.addEventListener("click", function (event) {
      var target = event.target;
      if (!target || typeof target.closest !== "function") return;
      var direct = target.closest("[data-exec-bundle-direct]");
      if (direct) {
        var input = q("[data-exec-bundle-file]", root);
        var file = input && input.files && input.files.length ? input.files[0] : null;
        uploadDryRun(file);
        return;
      }
      var fixture = target.closest("[data-exec-fixture]");
      if (fixture) {
        seedFixture(fixture.getAttribute("data-exec-fixture"));
        return;
      }
      var action = target.closest("[data-exec-import-action]");
      if (!action) return;
      var name = action.getAttribute("data-exec-import-action");
      if (name === "apply") apply();
      else if (name === "report") loadReport();
      else if (name === "audit") loadAudit();
    });
  }

  M.bundleImport = {
    state: state,
    open: ingest,
    reset: reset,
    wire: wire,
    render: render,
    uploadDryRun: uploadDryRun,
    seedFixture: seedFixture,
    apply: apply,
    loadReport: loadReport,
    loadAudit: loadAudit
  };
})(window.GBMigration = window.GBMigration || {});
