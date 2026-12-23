"use strict";

/*
 * #3674 — Fraud authoring actions split out of fraud.js so the app stays
 * readable while the tables and review queue use the shared state renderer.
 * The module is optional: fraud.js renders and reads data without it.
 */
(function (window) {
  var ctx = null;

  function t(key, fallback) {
    return ctx && ctx.t ? ctx.t(key, fallback) : fallback;
  }

  function toast(message, type) {
    if (ctx && typeof ctx.showToast === "function") ctx.showToast(message, type || "success");
  }

  function csvCell(value) {
    var text = value == null ? "" : String(value);
    if (/^\s*[=+@-]/.test(text)) text = "'" + text;
    return '"' + text.replace(/"/g, '""') + '"';
  }

  async function saveRule() {
    var payload = {
      name: document.getElementById("ruleName").value,
      condition: document.getElementById("ruleCondition").value,
      action: document.getElementById("ruleAction").value,
      priority: document.getElementById("rulePriority").value,
      enabled: true
    };

    if (!payload.name || !payload.condition) {
      toast(t("fraud-name-condition-required", "Name and condition are required"), "error");
      return;
    }

    try {
      var resp = await fetch(ctx.apiBase + "/rules", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify(payload)
      });
      if (!resp.ok) throw new Error("HTTP " + resp.status);
      toast(t("fraud-rule-saved", "Rule saved successfully"));
      ctx.root.querySelector("#ruleModal .modal-close").click();
      document.getElementById("ruleName").value = "";
      document.getElementById("ruleCondition").value = "";
      ctx.loadRules();
    } catch (err) {
      toast(t("fraud-error-save-rule", "Error saving rule") + ": " + err.message, "error");
    }
  }

  async function saveBlocklist() {
    var payload = {
      type: document.getElementById("blocklistType").value,
      value: document.getElementById("blocklistValue").value,
      reason: document.getElementById("blocklistReason").value
    };

    if (!payload.value) {
      toast(t("fraud-value-required", "Value is required"), "error");
      return;
    }

    try {
      var resp = await fetch(ctx.apiBase + "/blocklist", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify(payload)
      });
      if (!resp.ok) throw new Error("HTTP " + resp.status);
      toast(t("fraud-item-added-blocklist", "Item added to blocklist"));
      ctx.root.querySelector("#blocklistModal .modal-close").click();
      document.getElementById("blocklistValue").value = "";
      document.getElementById("blocklistReason").value = "";
      ctx.loadBlocklist();
    } catch (err) {
      toast(t("fraud-error-add-item", "Error adding item") + ": " + err.message, "error");
    }
  }

  function readableReport(row) {
    if (!row || !["string", "number"].includes(typeof row.id) || !String(row.id).trim()) return false;
    if (row.status && !["completed", "ready", "generated"].includes(row.status)) return false;
    var total = row.total_transactions ?? row.total;
    var period = row.period ?? row.periodo;
    return typeof period === "string" && !!period.trim() &&
      Number.isSafeInteger(total) && total >= 0;
  }

  async function gerarRelatorio(event) {
    var button = event.currentTarget;
    if (button.disabled || button.getAttribute("aria-busy") === "true") return;
    var revision = ctx.reportRevision();
    try {
      button.setAttribute("aria-busy", "true");
      var headers = window.GBSecurity && window.GBSecurity.buildAuthHeaders
        ? window.GBSecurity.buildAuthHeaders({ Accept: "application/json" }) : {};
      var resp = await fetch(ctx.apiBase + "/reports", { method: "POST", headers: headers });
      if (!button.isConnected || revision !== ctx.reportRevision()) return;
      if (!resp.ok) {
        var message = "HTTP " + resp.status;
        try {
          var body = await resp.json();
          if (body && (body.error === "report_generation_unavailable" || body.available === false)) {
            message = t("fraud-reports-unavailable", "Report generation is unavailable in this build");
            button.disabled = true;
            button.title = message;
            button.setAttribute("aria-disabled", "true");
          }
        } catch (_) {}
        throw new Error(message);
      }
      var payload = await resp.json().catch(function () { return null; });
      if (!button.isConnected || revision !== ctx.reportRevision()) return;
      var result = payload && Array.isArray(payload.items) && payload.items.length === 1 && payload.items[0];
      if (!result || payload.success !== true || payload.available === false || payload.error ||
          !readableReport(result) || (payload.branch_id && String(payload.branch_id) !== ctx.reportBranch())) {
        throw new Error(t("fraud-reports-unavailable", "Report generation is unavailable in this build"));
      }
      var refreshed = await ctx.loadReports();
      if (!button.isConnected || revision + 1 !== ctx.reportRevision()) return;
      if (!refreshed || !ctx.state.reports.some(function (row) {
        return String(row.id) === String(result.id);
      })) throw new Error(t("fraud-no-report-data", "No report data available"));
      toast(t("fraud-report-generated", "Report generated successfully"));
    } catch (err) {
      toast(t("fraud-error-generate-report", "Error generating report") + ": " + err.message, "error");
    } finally {
      if (button) button.removeAttribute("aria-busy");
    }
  }

  async function downloadReport(reportId, button) {
    if (!ctx) return;
    if (button && button.disabled) return;
    if (button) button.disabled = true;
    var revision = ctx.reportRevision();
    try {
      // Only the report catalogue route is registered; render the CSV from
      // its rows instead of calling a non-existent /download path.
      var catalog = await ctx.readReportCatalog();
      if (revision !== ctx.reportRevision() || (button && !button.isConnected)) return;
      var report = catalog.items.find(function (row) { return String(row.id) === String(reportId); });
      if (!report) {
        toast(t("fraud-no-report-data", "No report data available"), "error");
        return;
      }
      var headers = ["id", "period", "periodo", "total_transactions", "total", "blocked", "bloqueadas",
        "review", "revisao", "false_positive_rate", "falso_positivo"].filter(function (key) {
        return report[key] != null;
      });
      var lines = [headers.join(",")].concat(headers.map(function (key) { return csvCell(report[key]); }).join(","));
      var blob = new Blob([lines.join("\n")], { type: "text/csv;charset=utf-8" });
      var url = URL.createObjectURL(blob);
      var link = document.createElement("a");
      link.href = url;
      link.download = "fraud_report_" + reportId + ".csv";
      link.click();
      URL.revokeObjectURL(url);
    } catch (err) {
      toast(t("fraud-error-download-report", "Error downloading report"), "error");
    } finally {
      if (button) button.disabled = false;
    }
  }

  function openModal(id) {
    var modal = ctx.root.querySelector("#" + id);
    if (!modal) return;
    modal.returnFocus = document.activeElement;
    modal.classList.add("active");
    var dialog = modal.querySelector(".modal");
    if (dialog) dialog.scrollTop = 0;
    var close = modal.querySelector(".modal-close");
    if (close) close.focus();
  }

  function init(context) {
    ctx = context;
    var newRule = function () {
      var title = document.getElementById("ruleModalTitle");
      if (title) title.textContent = t("fraud-new-rule", "New Rule");
      openModal("ruleModal");
    };
    ["btnAddRule", "btnAddRule2"].forEach(function (id) {
      var button = document.getElementById(id);
      if (button) button.addEventListener("click", newRule);
    });
    var addBlock = document.getElementById("btnAddBlocklist");
    if (addBlock) addBlock.addEventListener("click", function () { openModal("blocklistModal"); });
    var saveRuleBtn = document.getElementById("btnSaveRule");
    if (saveRuleBtn) saveRuleBtn.addEventListener("click", saveRule);
    var saveBlockBtn = document.getElementById("btnSaveBlocklist");
    if (saveBlockBtn) saveBlockBtn.addEventListener("click", saveBlocklist);
    var reportBtn = ctx.root.querySelector("#btnGerarRelatorio");
    if (reportBtn) reportBtn.addEventListener("click", gerarRelatorio);
  }

  window.GBFraudActions = { init: init, downloadReport: downloadReport, readableReport: readableReport };
})(window);
