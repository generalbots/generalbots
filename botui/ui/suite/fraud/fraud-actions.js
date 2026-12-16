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
      document.getElementById("ruleModal").classList.remove("active");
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
      document.getElementById("blocklistModal").classList.remove("active");
      document.getElementById("blocklistValue").value = "";
      document.getElementById("blocklistReason").value = "";
      ctx.loadBlocklist();
    } catch (err) {
      toast(t("fraud-error-add-item", "Error adding item") + ": " + err.message, "error");
    }
  }

  async function gerarRelatorio() {
    var button = document.getElementById("btnGerarRelatorio");
    if (button && (button.disabled || button.getAttribute("aria-busy") === "true")) return;
    try {
      if (button) button.setAttribute("aria-busy", "true");
      var resp = await fetch(ctx.apiBase + "/reports", { method: "POST" });
      if (!resp.ok) {
        var message = "HTTP " + resp.status;
        try {
          var body = await resp.json();
          if (body && (body.error === "report_generation_unavailable" || body.available === false)) {
            message = t("fraud-reports-unavailable", "Report generation is unavailable in this build");
          }
        } catch (_) {}
        throw new Error(message);
      }
      var payload = await resp.json().catch(function () { return null; });
      if (!payload || payload.success === false || payload.available === false || !Array.isArray(payload.items) || payload.items.length === 0) {
        throw new Error(t("fraud-reports-unavailable", "Report generation is unavailable in this build"));
      }
      toast(t("fraud-report-generated", "Report generated successfully"));
      ctx.loadAll();
    } catch (err) {
      toast(t("fraud-error-generate-report", "Error generating report") + ": " + err.message, "error");
    } finally {
      if (button) button.removeAttribute("aria-busy");
    }
  }

  async function downloadReport(reportId) {
    if (!ctx) return;
    try {
      // Only the report catalogue route is registered; render the CSV from
      // its rows instead of calling a non-existent /download path.
      var rows = await ctx.requestData("reports");
      var report = rows.find(function (row) { return String(row.id) === String(reportId); }) || rows[0];
      if (!report) {
        toast(t("fraud-no-report-data", "No report data available"), "error");
        return;
      }
      var headers = Object.keys(report);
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
    }
  }

  function openModal(id) {
    var modal = document.getElementById(id);
    if (modal) modal.classList.add("active");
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
    var reportBtn = document.getElementById("btnGerarRelatorio");
    if (reportBtn) reportBtn.addEventListener("click", gerarRelatorio);
  }

  window.GBFraudActions = { init: init, downloadReport: downloadReport };
})(window);
