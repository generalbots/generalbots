"use strict";

/* Export bundle direct import panel rendering (#4757). Reads the state owned
 * by 07i_bundle_import.js and paints only the server answers; it never writes. */

(function (namespace) {
  var M = namespace;
  var state = M.bundleImport ? M.bundleImport.state : null;

  function q(selector) {
    return document.querySelector(selector);
  }

  function t(key, fallback, params) {
    return M.t(key, fallback, params);
  }

  function count(value) {
    return Number.isFinite(Number(value)) ? M.fmtInt(Number(value)) : "0";
  }

  function totalsOf(payload) {
    if (!payload) return null;
    if (payload.totals) return payload.totals;
    if (payload.dry_run && payload.dry_run.totals) return payload.dry_run.totals;
    if (payload.verification && payload.verification.totals) {
      return payload.verification.totals;
    }
    return null;
  }

  function itemsOf() {
    if (state.verification && Array.isArray(state.verification.items)) {
      return state.verification.items;
    }
    if (state.dryRun && Array.isArray(state.dryRun.items)) return state.dryRun.items;
    return [];
  }

  function paintedState() {
    if (state.verification) {
      return {
        key: "migration-bundle-state-verified",
        fallback: "Applied and verified",
        tone: "ready"
      };
    }
    if (state.dryRun) {
      return {
        key: "migration-bundle-state-dryrun",
        fallback: "Dry run ready",
        tone: "stale"
      };
    }
    return { key: "migration-bundle-idle", fallback: "No bundle selected", tone: "pending" };
  }

  function renderSummary() {
    var host = q("[data-exec-import-summary]");
    if (!host) return;
    if (state.busy && state.busyText) {
      host.textContent = state.busyText;
      host.setAttribute("data-tone", "info");
      return;
    }
    if (state.message) {
      host.textContent = state.message;
      host.setAttribute("data-tone", state.tone === "error" ? "danger" : "ok");
      return;
    }
    var totals = totalsOf(state.verification || state.dryRun);
    if (!totals) {
      host.textContent = "";
      return;
    }
    if (state.verification) {
      host.textContent = t("migration-bundle-summary-verified",
        "{imported} imported, {skipped} skipped, {failed} failed of {total} item(s).", {
          imported: count(totals.imported),
          skipped: count(totals.skipped),
          failed: count(totals.failed),
          total: count(totals.total)
        });
      host.setAttribute("data-tone", "ok");
      return;
    }
    host.textContent = t("migration-bundle-summary-dryrun",
      "{total} item(s): {new} new, {duplicate} already present, {rejected} rejected.", {
        total: count(totals.total),
        new: count(totals.new),
        duplicate: count(totals.duplicate),
        rejected: count(totals.rejected)
      });
    host.setAttribute("data-tone", "info");
  }

  function renderStats() {
    var host = q("[data-exec-import-stats]");
    if (!host) return;
    host.textContent = "";
    var totals = totalsOf(state.verification || state.dryRun);
    if (!totals) return;
    var cards = [
      ["migration-bundle-stat-total", "Total items", totals.total],
      ["migration-bundle-stat-new", "New", totals.new],
      ["migration-bundle-stat-duplicate", "Already present", totals.duplicate],
      ["migration-bundle-stat-imported", "Imported", totals.imported],
      ["migration-exec-report-skips", "Skips", totals.skipped],
      ["migration-bundle-stat-failed", "Failed", totals.failed]
    ];
    cards.forEach(function (card) {
      var node = M.el("div", "gb-mig-stat");
      if (String(card[0]).indexOf("failed") !== -1 && Number(card[2]) > 0) {
        node.setAttribute("data-tone", "warn");
      }
      node.appendChild(M.el("span", "gb-mig-stat-label", t(card[0], card[1])));
      node.appendChild(M.el("span", "gb-mig-stat-value", count(card[2])));
      host.appendChild(node);
    });
  }

  function statusTone(status) {
    if (status === "imported") return "done";
    if (status === "failed" || status === "rejected") return "failed";
    if (status === "duplicate" || status === "skipped") return "stale";
    return "pending";
  }

  function renderItems() {
    var host = q("[data-exec-import-items]");
    if (!host) return;
    host.textContent = "";
    var items = itemsOf();
    if (!items.length) {
      host.appendChild(M.el("div", "gb-mig-empty",
        t("migration-bundle-items-empty", "No item in this plan.")));
      return;
    }
    var limit = 50;
    items.slice(0, limit).forEach(function (item) {
      var row = M.el("div", "gb-mig-conflict");
      var kind = M.el("span", "gb-mig-pill", M.surfaceLabel(item.kind || "file"));
      row.appendChild(kind);
      var body = M.el("div", null);
      body.appendChild(M.el("div", null, item.label || item.source_key || ""));
      body.appendChild(M.el("span", "gb-mig-sub gb-mig-mono",
        [item.source_key || "", item.reason || ""].filter(Boolean).join(" · ")));
      row.appendChild(body);
      var statePill = M.el("span", "gb-mig-pill", String(item.status || "new"));
      statePill.setAttribute("data-state", statusTone(String(item.status || "")));
      row.appendChild(statePill);
      host.appendChild(row);
    });
    if (items.length > limit) {
      host.appendChild(M.el("p", "gb-mig-note", t("migration-inventory-shown",
        "{shown} of {total}", {
          shown: M.fmtInt(limit),
          total: M.fmtInt(items.length)
        })));
    }
  }

  function renderReport() {
    var host = q("[data-exec-import-report]");
    if (!host) return;
    host.textContent = "";
    var report = state.report || state.verification;
    if (!report) {
      host.appendChild(M.el("p", "gb-mig-note", t("migration-bundle-report-empty",
        "Apply the import to generate the verification report.")));
      return;
    }
    var meta = M.el("div", "gb-mig-stats");
    var pairs = [
      ["migration-exec-report-source", "Source", report.source || "—"],
      ["migration-exec-report-start", "Started", report.started_at || "—"],
      ["migration-exec-report-end", "Finished", report.finished_at || "—"]
    ];
    pairs.forEach(function (pair) {
      var card = M.el("div", "gb-mig-stat");
      card.appendChild(M.el("span", "gb-mig-stat-label", t(pair[0], pair[1])));
      card.appendChild(M.el("span", "gb-mig-stat-value gb-mig-mono", String(pair[2])));
      meta.appendChild(card);
    });
    host.appendChild(meta);
    var checks = Array.isArray(report.spot_checks) ? report.spot_checks : [];
    if (checks.length) {
      var matched = checks.filter(function (check) { return check.matches === true; }).length;
      host.appendChild(M.el("p", "gb-mig-note", t("migration-bundle-report-spot",
        "Spot checks: {matched} matched of {total}.", {
          matched: M.fmtInt(matched),
          total: M.fmtInt(checks.length)
        })));
    }
    if (report.isolation) {
      host.appendChild(M.el("p", "gb-mig-note", t("migration-bundle-report-isolation",
        "Tenant isolation: {clean}.", {
          clean: report.isolation.clean === true
            ? t("migration-bundle-report-isolation-clean", "clean")
            : t("migration-bundle-report-isolation-leak", "review required")
        })));
    }
  }

  function renderAudit() {
    var host = q("[data-exec-import-audit]");
    if (!host) return;
    host.textContent = "";
    if (!Array.isArray(state.audit) || !state.audit.length) {
      host.appendChild(M.el("p", "gb-mig-note", t("migration-bundle-audit-empty",
        "No audit event loaded yet.")));
      return;
    }
    state.audit.forEach(function (event) {
      var row = M.el("div", "gb-mig-conflict");
      var pill = M.el("span", "gb-mig-pill", String(event.event || "event"));
      pill.setAttribute("data-state", "pending");
      row.appendChild(pill);
      var body = M.el("div", null);
      body.appendChild(M.el("div", null, t("migration-bundle-audit-event", "Event") +
        " · " + String(event.event || "")));
      body.appendChild(M.el("span", "gb-mig-sub gb-mig-mono",
        t("migration-bundle-audit-when", "Recorded") + " " +
        String(event.recorded_at || "—") + " · " +
        t("migration-exec-report-source", "Source") + " " + String(event.source || "—")));
      row.appendChild(body);
      var total = event.totals ? event.totals.total : 0;
      row.appendChild(M.el("span", "gb-mig-pill", count(total)));
      host.appendChild(row);
    });
  }

  function render() {
    if (!state) return;
    var card = q("[data-exec-import]");
    var form = q("[data-exec-bundle-form]");
    if (form) form.hidden = M.state.source === "preview";
    if (!card) return;
    var hasImport = !!(state.importId || state.dryRun || state.verification ||
      state.audit || state.busy);
    card.hidden = M.state.source === "preview" || !hasImport;
    var pillState = paintedState();
    var pills = [q("[data-exec-import-state]"), q("[data-exec-import-pill]")];
    pills.forEach(function (pill) {
      if (!pill) return;
      pill.textContent = state.busy
        ? t("migration-loading", "Reading the job from the server…")
        : t(pillState.key, pillState.fallback);
      pill.setAttribute("data-state", pillState.tone);
    });
    var applyButton = q('[data-exec-import-action="apply"]');
    if (applyButton) {
      applyButton.disabled = state.busy || !state.importId || !state.dryRun ||
        !!state.verification || state.resumable;
    }
    ["report", "audit"].forEach(function (action) {
      var button = q('[data-exec-import-action="' + action + '"]');
      if (button) button.disabled = state.busy || !state.importId || state.resumable;
    });
    renderSummary();
    renderStats();
    renderItems();
    renderReport();
    renderAudit();
  }

  M.bundleImportRender = { render: render, itemsOf: itemsOf };
})(window.GBMigration = window.GBMigration || {});
