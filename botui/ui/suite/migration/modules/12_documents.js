"use strict";

/* Legacy document ingestion panel (#4543): Drive-prefix inventory, offline
 * .docx/.xlsx/.ods/.md dry run, redaction audit, structured FAQ routing and
 * idempotent apply/resume/report. Every count comes from the server response. */

(function (namespace) {
  var M = namespace;
  var state = {
    importId: null,
    report: null,
    busy: false
  };

  function nodes() {
    return {
      prefix: document.querySelector("[data-doc-prefix]"),
      files: document.querySelector("[data-doc-files]"),
      stats: document.querySelector("[data-doc-stats]"),
      audit: document.querySelector("[data-doc-audit]"),
      items: document.querySelector("[data-doc-items]"),
      banner: document.querySelector("[data-doc-banner]"),
      importId: document.querySelector("[data-doc-import-id]"),
      count: document.querySelector("[data-doc-count]")
    };
  }

  function setButtons() {
    Array.prototype.forEach.call(document.querySelectorAll("[data-doc-action]"), function (button) {
      var action = button.getAttribute("data-doc-action");
      var needsId = action === "apply" || action === "resume" || action === "report";
      button.disabled = state.busy || (needsId && !state.importId);
    });
  }

  function setBanner(message, tone) {
    var host = nodes().banner;
    if (!host) return;
    if (!message) {
      host.hidden = true;
      host.textContent = "";
      return;
    }
    host.hidden = false;
    host.textContent = message;
    host.setAttribute("data-tone", tone || "info");
  }

  function statCard(labelKey, fallback, value, tone) {
    var card = M.el("div", "gb-mig-stat");
    if (tone) card.setAttribute("data-tone", tone);
    card.appendChild(M.el("span", "gb-mig-stat-label", M.t(labelKey, fallback)));
    card.appendChild(M.el("span", "gb-mig-stat-value", String(value)));
    return card;
  }

  function renderStats(report) {
    var host = nodes().stats;
    if (!host) return;
    host.textContent = "";
    var counts = report.counts || {};
    var destinations = report.counts_by_destination || {};
    ["docs", "kb", "research", "app", "vault", "archive"].forEach(function (key) {
      host.appendChild(statCard(
        "migration-documents-destination", "Destination", key + ": " + (destinations[key] || 0)
      ));
    });
    host.appendChild(statCard("migration-documents-counts", "Files", counts.files || 0));
    host.appendChild(statCard("migration-documents-blocked", "Blocked", counts.blocked || 0,
      (counts.blocked || 0) > 0 ? "warn" : null));
    host.appendChild(statCard("migration-documents-pii", "PII flagged", counts.pii || 0,
      (counts.pii || 0) > 0 ? "warn" : null));
    host.appendChild(statCard("migration-documents-secrets", "Secrets flagged", counts.secrets || 0,
      (counts.secrets || 0) > 0 ? "warn" : null));
    host.appendChild(statCard("migration-documents-duplicates", "Duplicates", counts.duplicates || 0,
      (counts.duplicates || 0) > 0 ? "warn" : null));
    host.appendChild(statCard("migration-documents-qa", "FAQ entries", counts.qa_entries || 0));
  }

  function renderAudit(report) {
    var host = nodes().audit;
    if (!host) return;
    host.textContent = "";
    var entries = report.audit || [];
    if (!entries.length) {
      host.appendChild(M.el("div", "gb-mig-empty",
        M.t("migration-documents-audit-empty", "No secret or personal data finding.")));
      return;
    }
    entries.forEach(function (entry) {
      var row = M.el("div", "gb-mig-conflict");
      var pill = M.el("span", "gb-mig-pill", entry.category || "flag");
      pill.setAttribute("data-class", "warning");
      row.appendChild(pill);
      var body = M.el("div", null);
      body.appendChild(M.el("div", null, (entry.path || "") + " · " + (entry.rule || "")));
      body.appendChild(M.el("span", "gb-mig-sub gb-mig-mono",
        (entry.destination || "") + " · " + (entry.location || "") + " · " + (entry.count || 0)));
      row.appendChild(body);
      host.appendChild(row);
    });
  }

  function renderItems(report) {
    var host = nodes().items;
    if (!host) return;
    host.textContent = "";
    var items = report.items || [];
    var count = nodes().count;
    if (count) count.textContent = String(items.length);
    if (!items.length) {
      host.appendChild(M.el("div", "gb-mig-empty",
        M.t("migration-documents-no-items", "No legacy document found in this source.")));
      return;
    }
    items.forEach(function (item) {
      var row = M.el("div", "gb-mig-conflict");
      var pill = M.el("span", "gb-mig-pill", item.destination || "archive");
      pill.setAttribute("data-class", item.blocked_from_shared ? "warning" : "info");
      if (!item.blocked_from_shared) pill.setAttribute("data-state", "ready");
      row.appendChild(pill);
      var body = M.el("div", null);
      body.appendChild(M.el("div", null, item.metadata && item.metadata.source_path || ""));
      var meta = [
        item.kind || "",
        "v" + (item.version || 1),
        item.status || "",
        (item.qa || []).length + " FAQ"
      ].join(" · ");
      body.appendChild(M.el("span", "gb-mig-sub gb-mig-mono", meta));
      row.appendChild(body);
      host.appendChild(row);
    });
  }

  function ingestReport(payload) {
    var report = payload && payload.dry_run ? payload.dry_run : payload;
    if (!report) return;
    state.report = report;
    if (payload && (payload.phase === "dry-run" || payload.phase === "verification")) {
      state.importId = payload.import_id || report.import_id || state.importId;
    } else {
      state.importId = null;
    }
    var idNode = nodes().importId;
    if (idNode) {
      idNode.textContent = state.importId
        ? M.t("migration-documents-import-id", "Import {id}", { id: String(state.importId).slice(0, 8) })
        : M.t("migration-documents-idle", "No dry run yet");
    }
    renderStats(report);
    renderAudit(report);
    renderItems(report);
    setButtons();
  }

  function readFile(file) {
    return new Promise(function (resolve, reject) {
      var reader = new FileReader();
      reader.onerror = function () { reject(new Error("read_failed")); };
      reader.onload = function () {
        var result = String(reader.result || "");
        var comma = result.indexOf(",");
        resolve({ path: file.name, content_base64: comma >= 0 ? result.slice(comma + 1) : result });
      };
      reader.readAsDataURL(file);
    });
  }

  function selectedFiles() {
    var input = nodes().files;
    if (!input || !input.files || !input.files.length) return Promise.resolve([]);
    var files = Array.prototype.slice.call(input.files);
    return Promise.all(files.map(readFile));
  }

  function call(action) {
    if (state.busy) return Promise.resolve();
    state.busy = true;
    setButtons();
    setBanner(M.t("migration-documents-working", "Reading legacy documents…"), "info");
    var request;
    if (action === "inventory") {
      var prefixInput = nodes().prefix;
      var prefix = prefixInput ? encodeURIComponent(prefixInput.value.trim()) : "";
      request = M.api.request("/api/migration/documents/inventory?prefix=" + prefix);
    } else if (action === "dry-run") {
      request = selectedFiles().then(function (files) {
        var prefixInput = nodes().prefix;
        var prefix = prefixInput ? prefixInput.value.trim() : "";
        var body = files.length ? { files: files } : { source_prefix: prefix };
        return M.api.request("/api/migration/documents/dry-run", { method: "POST", body: body });
      });
    } else if (action === "apply" || action === "resume") {
      request = M.api.request(
        "/api/migration/documents/" + encodeURIComponent(state.importId) + "/" + action,
        { method: "POST", body: {} }
      ).then(function (payload) {
        var verification = payload && payload.verification || {};
        var counts = verification.counts || {};
        setBanner(M.t("migration-documents-applied",
          "Apply finished: {applied} new, {updated} updated, {skipped} unchanged.", {
            applied: counts.applied || 0,
            updated: counts.updated || 0,
            skipped: counts.skipped_unchanged || 0
          }), "ok");
        return payload;
      });
    } else {
      request = M.api.request(
        "/api/migration/documents/" + encodeURIComponent(state.importId) + "/report"
      ).then(function (payload) {
        if (payload && payload.dry_run) ingestReport(payload);
        setBanner(M.t("migration-documents-report-loaded", "Verification report loaded."), "ok");
        return payload;
      });
    }
    return request.then(function (payload) {
      if (action === "inventory") {
        ingestReport(payload);
        setBanner(M.t("migration-documents-inventory-done",
          "Drive prefix classified; nothing was written."), "ok");
      } else if (action === "dry-run") {
        ingestReport(payload);
        setBanner(M.t("migration-documents-dryrun-done",
          "Document dry run finished; nothing was written to shared indexes."), "ok");
      }
    }).catch(function (error) {
      var message = error && error.status
        ? M.t("migration-request-failed", "The request failed: HTTP {status} from {path}.", {
            status: error.status,
            path: error.path || "/api/migration/documents"
          })
        : M.t("migration-documents-error", "Could not process legacy documents.");
      setBanner(message, "danger");
      M.status(message, "error");
    }).then(function () {
      state.busy = false;
      setButtons();
    });
  }

  function wire() {
    if (!document.querySelector("[data-migration-app]")) return;
    Array.prototype.forEach.call(document.querySelectorAll("[data-doc-action]"), function (button) {
      button.addEventListener("click", function () {
        call(button.getAttribute("data-doc-action"));
      });
    });
    setButtons();
  }

  M.documents = {
    call: call,
    ingest: ingestReport,
    state: state,
    wire: wire
  };

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", wire);
  } else {
    wire();
  }
})(window.GBMigration = window.GBMigration || {});
