// #4294 — Goals growth-plan core state, selection persistence and typed
// request helpers. The view/actions modules load after this file.
(function (app) {
  "use strict";

  const G = window.__gbGoalsGrowthPlan = window.__gbGoalsGrowthPlan || {};
  const { t } = app;
  const STORAGE_KEY = "gb-goals-growth-plan";

  G.STORAGE_KEY = STORAGE_KEY;
  G.loadSequence = 0;
  G.currentDraft = null;
  G.currentReadOnly = null;

  G.storage = function () {
    try { return window.sessionStorage; } catch (error) { return null; }
  };

  G.readSelection = function () {
    const store = G.storage();
    if (!store) return {};
    try {
      const parsed = JSON.parse(store.getItem(STORAGE_KEY) || "{}");
      return parsed && typeof parsed === "object" ? parsed : {};
    } catch (error) {
      return {};
    }
  };

  G.saveSelection = function (patch) {
    const next = Object.assign({}, G.readSelection(), patch || {});
    Object.keys(next).forEach(function (key) {
      if (next[key] == null || next[key] === "") delete next[key];
    });
    const store = G.storage();
    if (store) {
      try { store.setItem(STORAGE_KEY, JSON.stringify(next)); } catch (error) { /* memory only */ }
    }
    try { window.__gbGoalsGrowthPlanSelection = next; } catch (error) { /* optional */ }
    return next;
  };

  G.clearSelection = function () {
    const store = G.storage();
    if (store) {
      try { store.removeItem(STORAGE_KEY); } catch (error) { /* ignore */ }
    }
    try { window.__gbGoalsGrowthPlanSelection = {}; } catch (error) { /* optional */ }
  };

  G.status = function (text) {
    const node = document.getElementById("growth-plan-status");
    if (node) node.textContent = text || "";
    if (typeof app.announce === "function" && text) app.announce(text);
  };

  G.headers = function () {
    const out = { "Content-Type": "application/json", Accept: "application/json" };
    if (window.GBSecurity && typeof window.GBSecurity.buildAuthHeaders === "function") {
      return window.GBSecurity.buildAuthHeaders(out);
    }
    const token = window.GBSession && typeof window.GBSession.token === "string"
      ? window.GBSession.token
      : "";
    if (token) out.Authorization = "Bearer " + token;
    return out;
  };

  G.currentPeriod = function () {
    if (typeof app.currentPeriod === "function") return app.currentPeriod();
    const select = document.getElementById("period-select");
    return (select && select.value && select.value !== "all") ? select.value : "";
  };

  G.deepLinkParams = function () {
    const params = window.__gbAppParams__ || {};
    const out = {};
    ["tab", "plan_id", "revision", "period", "branch_id", "detail_unit", "mode"]
      .forEach(function (key) {
        out[key] = params[key] ? String(params[key]) : "";
      });
    try {
      const query = new URLSearchParams(window.location.search);
      Object.keys(out).forEach(function (key) {
        if (!out[key] && query.get(key)) out[key] = query.get(key);
      });
    } catch (error) { /* fragment shell */ }
    return out;
  };

  G.isReadOnlyQuestion = function (text) {
    const value = String(text || "").trim().toLowerCase();
    return value.indexOf("quanto faturamos") === 0 ||
      value.indexOf("quanto faturou") === 0 ||
      value.indexOf("qual o faturamento") === 0 ||
      value.indexOf("quanto de faturamento") === 0 ||
      value.indexOf("how much did we bill") === 0 ||
      value.indexOf("how much revenue did we") === 0 ||
      value.indexOf("what was our revenue") === 0 ||
      value.indexOf("what is our revenue") === 0;
  };

  G.readError = async function (response) {
    try {
      const body = await response.json();
      return {
        status: response.status,
        code: body && (body.code || body.error),
        reason: body && body.reason,
      };
    } catch (error) {
      return { status: response.status, code: "", reason: "" };
    }
  };

  G.errorMessage = function (refusal) {
    const code = refusal && refusal.code;
    if (code === "growth_plan_forbidden") {
      return t("goals-plan-error-forbidden",
        "You do not have permission to edit this plan. Use the manual fallback.");
    }
    if (code === "growth_plan_not_found") {
      return t("goals-plan-error-not-found",
        "This plan draft is no longer available. Start a new plan or use the manual fallback.");
    }
    if (code === "growth_plan_conflict") {
      return t("goals-plan-error-conflict",
        "The plan changed in another window. Reload the draft and try again.");
    }
    if (code === "growth_plan_invalid") {
      return t("goals-plan-error-invalid",
        "The goal could not be interpreted. Check the fields and try again.");
    }
    if (!refusal || !refusal.status) {
      return t("goals-plan-error-unavailable",
        "The service is unavailable. Use the manual fallback and try again.");
    }
    return t("goals-plan-error-generic",
      "The plan could not be created or updated. Use the manual fallback and try again.");
  };

  G.degradedMessage = function (reason) {
    if (reason === "automation_disabled") {
      return t("goals-plan-automation-disabled",
        "Automation is disabled. The plan stays editable and you can continue manually.");
    }
    if (reason === "insufficient_permissions") {
      return t("goals-plan-insufficient-permissions",
        "Your role can view this plan but not edit or publish it. Ask an owner or use the manual fallback.");
    }
    return t("goals-plan-ai-unavailable",
      "AI suggestions are unavailable. The plan stays editable and you can continue manually.");
  };

  G.humanValue = function (value) {
    const text = value == null ? "" : String(value).trim();
    return text || t("goals-plan-not-provided", "Not provided");
  };

  G.moneyText = function (value) {
    if (!value || !value.amount) return t("goals-plan-not-provided", "Not provided");
    return (value.currency ? String(value.currency) + " " : "") + String(value.amount);
  };

  Object.assign(app, {
    growthPlanSelection: G.readSelection,
  });
})(window.__gbGoals = window.__gbGoals || {});
