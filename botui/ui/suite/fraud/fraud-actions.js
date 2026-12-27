"use strict";

/*
 * #3674 — Fraud authoring actions split out of fraud.js so the app stays
 * readable while the tables and review queue use the shared state renderer.
 * #4743 — rule/blocklist contracts match botfraud and transactions are scored
 * through POST /api/fraud/transactions.
 */
(function (window) {
  var ctx = null;

  var FAILURES = {
    invalid_rule_name: ["fraud-error-invalid-rule", "Check the rule name, condition, action and priority."],
    invalid_rule_type: ["fraud-error-invalid-rule", "Check the rule name, condition, action and priority."],
    invalid_rule_action: ["fraud-error-invalid-rule", "Check the rule name, condition, action and priority."],
    invalid_rule_severity: ["fraud-error-invalid-rule", "Check the rule name, condition, action and priority."],
    invalid_condition: ["fraud-error-invalid-condition", "Check the rule condition fields."],
    invalid_condition_field: ["fraud-error-invalid-condition", "Check the rule condition fields."],
    invalid_condition_operator: ["fraud-error-invalid-condition", "Check the rule condition fields."],
    invalid_condition_value: ["fraud-error-invalid-condition", "Check the rule condition fields."],
    invalid_block_type: ["fraud-error-invalid-blocklist", "Check the blocklist type and value."],
    invalid_block_value: ["fraud-error-invalid-blocklist", "Check the blocklist type and value."],
    duplicate_blocklist: ["fraud-error-duplicate-blocklist", "This value is already on the blocklist."],
    permission_denied: ["fraud-error-permission", "You do not have permission to change fraud data."],
    unauthorized: ["fraud-error-unauthorized", "Sign in again to continue."],
    not_found: ["fraud-error-not-found", "This record is no longer available."],
    review_conflict: ["fraud-conflict", "Another reviewer changed this decision. Reload before acting again."]
  };

  function t(key, fallback, params) {
    return ctx && ctx.t ? ctx.t(key, fallback, params) : fallback;
  }

  function toast(message, type) {
    if (ctx && typeof ctx.showToast === "function") ctx.showToast(message, type || "success");
  }

  function csvCell(value) {
    var text = value == null ? "" : String(value);
    if (/^\s*[=+@-]/.test(text)) text = "'" + text;
    return '"' + text.replace(/"/g, '""') + '"';
  }

  async function failureMessage(resp, fallbackKey, fallback) {
    var code = "";
    try {
      var body = await resp.json();
      if (body && typeof body.error === "string") code = body.error;
    } catch (error) { /* non-JSON error body */ }
    if (resp.status === 401) return t("fraud-error-unauthorized", "Sign in again to continue.");
    if (resp.status === 403 || code === "permission_denied") {
      return t("fraud-error-permission", "You do not have permission to change fraud data.");
    }
    if (FAILURES[code]) return t(FAILURES[code][0], FAILURES[code][1]);
    if (resp.status === 404) return t("fraud-error-not-found", "This record is no longer available.");
    if (resp.status === 409) {
      return t("fraud-conflict", "Another reviewer changed this decision. Reload before acting again.");
    }
    return t(fallbackKey, fallback) + " (" + resp.status + ")";
  }

  function ruleCondition(op, raw) {
    var text = String(raw == null ? "" : raw).trim();
    if (!text) return { error: "fraud-invalid-condition" };
    if (op === ">" || op === "<") {
      var number = Number(text);
      if (!Number.isFinite(number)) return { error: "fraud-invalid-condition" };
      return { value: number };
    }
    if (op === "in") {
      var list = text.split(",").map(function (item) { return item.trim(); }).filter(Boolean);
      if (!list.length) return { error: "fraud-invalid-condition" };
      return { value: list };
    }
    return { value: text };
  }

  async function saveRule() {
    var name = document.getElementById("ruleName").value.trim();
    var field = document.getElementById("ruleField").value.trim();
    var op = document.getElementById("ruleOp").value;
    var rawValue = document.getElementById("ruleValue").value;
    var action = document.getElementById("ruleAction").value;
    var priority = document.getElementById("rulePriority").value;

    if (!name) {
      toast(t("fraud-name-condition-required", "Name and condition are required"), "error");
      return;
    }
    if (!field) {
      toast(t("fraud-invalid-condition", "Enter a valid condition for the selected operator."), "error");
      return;
    }
    var parsed = ruleCondition(op, rawValue);
    if (parsed.error) {
      toast(t(parsed.error, "Enter a valid condition for the selected operator."), "error");
      return;
    }
    var payload = {
      name: name,
      description: null,
      rule_type: op === ">" || op === "<" ? "threshold" : "custom",
      condition: { field: field, op: op, value: parsed.value },
      action: action,
      severity: priority
    };

    try {
      var resp = await ctx.apiFetch(ctx.apiBase + "/rules", {
        method: "POST",
        headers: { "Content-Type": "application/json", "Accept": "application/json" },
        body: JSON.stringify(payload)
      });
      if (!resp.ok) {
        throw new Error(await failureMessage(resp, "fraud-error-save-rule", "Error saving rule"));
      }
      toast(t("fraud-rule-saved", "Rule saved successfully"));
      ctx.root.querySelector("#ruleModal .modal-close").click();
      ["ruleName", "ruleField", "ruleValue"].forEach(function (id) {
        var node = document.getElementById(id);
        if (node) node.value = "";
      });
      ctx.loadRules();
    } catch (err) {
      toast(t("fraud-error-save-rule", "Error saving rule") + ": " + err.message, "error");
    }
  }

  async function saveBlocklist() {
    var type = document.getElementById("blocklistType").value;
    var value = document.getElementById("blocklistValue").value.trim();
    var reason = document.getElementById("blocklistReason").value.trim();
    if (!value) {
      toast(t("fraud-value-required", "Value is required"), "error");
      return;
    }
    var payload = { block_type: type, block_value: value, reason: reason || null };
    try {
      var resp = await ctx.apiFetch(ctx.apiBase + "/blocklist", {
        method: "POST",
        headers: { "Content-Type": "application/json", "Accept": "application/json" },
        body: JSON.stringify(payload)
      });
      if (!resp.ok) {
        throw new Error(await failureMessage(resp, "fraud-error-add-item", "Error adding item"));
      }
      toast(t("fraud-item-added-blocklist", "Item added to blocklist"));
      ctx.root.querySelector("#blocklistModal .modal-close").click();
      document.getElementById("blocklistValue").value = "";
      document.getElementById("blocklistReason").value = "";
      ctx.loadBlocklist();
    } catch (err) {
      toast(t("fraud-error-add-item", "Error adding item") + ": " + err.message, "error");
    }
  }

  function openTransactionModal() {
    var modal = ctx.root.querySelector("#transactionModal");
    var result = document.getElementById("transactionResult");
    if (result) result.textContent = "";
    openModal("transactionModal");
    var amount = document.getElementById("transactionAmount");
    if (amount) amount.focus();
    return modal;
  }

  async function analyzeTransaction() {
    var button = document.getElementById("btnSubmitTransaction");
    var resultNode = document.getElementById("transactionResult");
    var amount = Number(document.getElementById("transactionAmount").value);
    if (!Number.isFinite(amount) || amount <= 0) {
      var required = t("fraud-analyze-required", "Enter a positive amount.");
      if (resultNode) resultNode.textContent = required;
      toast(required, "error");
      return;
    }
    if (button && (button.disabled || button.getAttribute("aria-busy") === "true")) return;
    var payload = {
      amount: amount,
      currency: document.getElementById("transactionCurrency").value,
      event_type: "transaction",
      entity_type: "transaction"
    };
    [["email", "transactionEmail", false], ["ip", "transactionIp", false],
      ["country", "transactionCountry", true]].forEach(function (entry) {
      var node = document.getElementById(entry[1]);
      var value = node ? node.value.trim() : "";
      if (value) payload[entry[0]] = entry[2] ? value.toUpperCase() : value;
    });
    if (button) {
      button.disabled = true;
      button.setAttribute("aria-busy", "true");
    }
    if (resultNode) resultNode.textContent = t("status-loading", "Loading...");
    try {
      var resp = await ctx.apiFetch(ctx.apiBase + "/transactions", {
        method: "POST",
        headers: { "Content-Type": "application/json", "Accept": "application/json" },
        body: JSON.stringify(payload)
      });
      if (!resp.ok) {
        throw new Error(await failureMessage(resp, "fraud-error-generic", "The request could not be completed."));
      }
      var result = await resp.json();
      var actionKey = {
        allow: "fraud-action-allow", flag: "fraud-action-flag",
        review: "fraud-action-review", block: "fraud-action-block"
      }[result.action_taken] || "fraud-action-flag";
      var actionLabel = t(actionKey, result.action_taken || "");
      var summary = t("fraud-analyze-success", "Risk score {score} — action: {action}", {
        score: String(result.risk_score == null ? 0 : result.risk_score),
        action: actionLabel
      });
      if (resultNode) resultNode.textContent = summary;
      toast(t("fraud-transaction-analyzed", "Transaction analyzed"));
      await ctx.loadAll();
    } catch (err) {
      var message = err && err.message ? err.message
        : t("fraud-error-generic", "The request could not be completed.");
      if (resultNode) resultNode.textContent = message;
      toast(t("fraud-error-generic", "The request could not be completed.") + ": " + message, "error");
    } finally {
      if (button) {
        button.disabled = false;
        button.removeAttribute("aria-busy");
      }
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
    var analyze = document.getElementById("btnAnalyzeTransaction");
    if (analyze) analyze.addEventListener("click", openTransactionModal);
    var saveRuleBtn = document.getElementById("btnSaveRule");
    if (saveRuleBtn) saveRuleBtn.addEventListener("click", saveRule);
    var saveBlockBtn = document.getElementById("btnSaveBlocklist");
    if (saveBlockBtn) saveBlockBtn.addEventListener("click", saveBlocklist);
    var submitTx = document.getElementById("btnSubmitTransaction");
    if (submitTx) submitTx.addEventListener("click", analyzeTransaction);
    var reportBtn = ctx.root.querySelector("#btnGerarRelatorio");
    if (reportBtn) reportBtn.addEventListener("click", gerarRelatorio);
  }

  window.GBFraudActions = {
    init: init,
    downloadReport: downloadReport,
    readableReport: readableReport,
    ruleCondition: ruleCondition
  };
})(window);
