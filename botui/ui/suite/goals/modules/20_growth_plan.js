// #4294 — Goals growth-plan core state, selection persistence and typed
// request helpers. The view/actions modules load after this file.
(function (app) {
  "use strict";

  const G = window.__gbGoalsGrowthPlan = window.__gbGoalsGrowthPlan || {};
  const { t, escapeHtml } = app;
  const STORAGE_KEY = "gb-goals-growth-plan";

  G.STORAGE_KEY = STORAGE_KEY;
  G.loadSequence = 0;
  G.currentDraft = null;
  G.currentReadOnly = null;
  G.activeTab = "plan";
  G.reviewBusy = false;
  G.reconcileEvents = [];
  G.reconcileRequest = null;
  G.lastPublishPayload = null;
  G.lastPublishDraftId = null;
  G.initiativePreview = null;
  G.initiativePreviewBusy = false;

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
    const match = String(document.cookie || "").match(/(?:^|;\s*)csrf_token=([^;]+)/);
    if (match) out["X-CSRF-Token"] = decodeURIComponent(match[1]);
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
    if (!out.tab && window.location.hash === "#growth-plan") out.tab = "growth-plan";
    return out;
  };

  G.canEditDraft = function (draft) {
    return !!(draft && draft.review && draft.review.can_edit === true &&
      !draft.review.restricted_finance && !(draft.revenue && draft.revenue.finance_detail_restricted));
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

  G.isUuid = function (value) {
    return /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i
      .test(String(value || "").trim());
  };

  G.errorMessage = function (refusal) {
    const code = refusal && refusal.code;
    const reason = refusal && refusal.reason ? String(refusal.reason) : "";
    if (reason === "approval_required") {
      return t("goals-plan-approval-required",
        "Approve the current revision before publishing.");
    }
    if (reason === "publish_consent_required") {
      return t("goals-plan-publish-consent-required",
        "Check the explicit publish authorization before publishing.");
    }
    if (reason === "plan_not_publishable") {
      return t("goals-plan-error-not-publishable",
        "This plan cannot be published in its current state.");
    }
    if (reason === "stale_revision") {
      return t("goals-plan-error-conflict",
        "The plan changed in another window. Reload the draft and try again.");
    }
    if (reason &&
      (reason.indexOf("approval_") === 0 ||
       reason.indexOf("plan_revision_changed") === 0 ||
       reason.indexOf("plan_diff_changed") === 0 ||
       reason.indexOf("financial_source_revision_changed") === 0 ||
       reason === "role_or_permission_changed" ||
       reason === "unit_membership_changed" ||
       reason === "project_dates_changed" ||
       reason === "availability_changed" ||
       reason === "plan_edited_after_approval" ||
       reason === "branch_rejected" ||
       reason === "plan_cancelled" ||
       reason === "approver_cannot_publish")) {
      return t("goals-plan-revalidation-failed",
        "Approval revalidation failed ({reason}). Reapprove the current revision.",
        { reason: reason });
    }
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

  // Retained initiatives can carry an older WBS link after a departmental rerun.
  G.initiativeProjectLink = function (item, draft) {
    if (item.kind === "simple_task" || !item.project_deep_link) return "";
    if (item.existing_project_id) {
      const expected = "app://project?project_id=" + encodeURIComponent(item.existing_project_id);
      return item.project_deep_link === expected ? expected : "";
    }
    if (item.kind !== "new_project" || !G.initiativeLinks) return "";
    const preview = G.initiativeLinks(draft).project_preview_link;
    if (!preview) return "";
    const prefix = "app://project?growth_plan_id=" + encodeURIComponent(draft.draft_id) + "&revision=";
    const link = String(item.project_deep_link);
    if (!link.startsWith(prefix)) return "";
    const match = /^(\d+)&preview=wbs$/.exec(link.slice(prefix.length));
    return match && Number(match[1]) <= draft.revision ? preview : "";
  };

  G.initiativeCharterHtml = function (item, objectives, draft) {
    if (typeof G.initiativeCharterDetailsHtml === "function") {
      return G.initiativeCharterDetailsHtml(item, objectives, draft);
    }
    const title = escapeHtml(String(item.title || ""));
    const keys = Array.isArray(item.key_result_keys) ? item.key_result_keys : [];
    const titles = keys.slice();
    if (Array.isArray(objectives)) {
      objectives.forEach(function (objective) {
        (objective.key_results || []).forEach(function (kr) {
          if (keys.indexOf(kr.item_key) !== -1 && kr.title) titles[titles.indexOf(kr.item_key)] = kr.title;
        });
      });
    }
    const keyLine = '<p class="form-help"><strong>' +
      escapeHtml(t("goals-plan-key-results", "Key results")) + ":</strong> " +
      escapeHtml(titles.join(", ")) + "</p>";
    const cost = '<p class="form-help"><strong>' +
      escapeHtml(t("goals-plan-cost", "Cost to start")) + ":</strong> " +
      escapeHtml(item.budget == null || item.budget === ""
        ? t("goals-plan-not-provided", "Not provided") : String(item.budget)) + "</p>";
    const when = '<p class="form-help"><strong>' +
      escapeHtml(t("goals-plan-when", "When it contributes")) + ":</strong> " +
      escapeHtml([item.start_date, item.finish_date].filter(Boolean).map(String).join(" → ")) + "</p>";
    const infeasible = item.infeasible_reason ? '<p class="form-help">' +
      escapeHtml(t("goals-plan-infeasible", "Cannot be delivered as proposed")) + ": " +
      escapeHtml(String(item.infeasible_reason)) + "</p>" : "";
    const link = G.initiativeProjectLink(item, draft);
    const project = link
      ? '<p><a href="' + escapeHtml(link) + '">' +
        escapeHtml(t("goals-plan-open-project", "Open in Project")) + "</a></p>" : "";
    return "<div>" + title + keyLine + cost + when + infeasible + project + "</div>";
  };

  G.proposeInitiativesButtonHtml = function () {
    return '<button type="button" class="btn-secondary" data-growth-plan-propose-initiatives>' +
      escapeHtml(t("goals-plan-propose-initiatives",
        "Create the projects needed to reach these goals")) +
      "</button>";
  };

  G.readInitiativePreview = function (payload) {
    if (!payload || typeof payload !== "object") return null;
    let source = payload;
    if (!Array.isArray(source.initiatives)) {
      const nested = source.draft || source.preview;
      if (!nested || !Array.isArray(nested.initiatives)) return null;
      if (source.draft_id && nested.draft_id && source.draft_id !== nested.draft_id) return null;
      if (source.revision != null && nested.revision != null && source.revision !== nested.revision) return null;
      source = Object.assign({}, nested, {
        draft_id: source.draft_id || nested.draft_id || "",
        revision: source.revision != null ? source.revision : nested.revision,
        project_preview_link: nested.project_preview_link || source.project_preview_link || "",
        goals_return_link: nested.goals_return_link || source.goals_return_link || "",
        zero_live_records: nested.zero_live_records != null
          ? nested.zero_live_records : source.zero_live_records,
      });
    }
    return {
      draft_id: source.draft_id || "",
      revision: source.revision != null ? source.revision : null,
      initiatives: source.initiatives.slice(),
      work_items: Array.isArray(source.work_items) ? source.work_items.slice() : null,
      project_preview_link: String(source.project_preview_link || ""),
      goals_return_link: String(source.goals_return_link || ""),
      zero_live_records: source.zero_live_records !== false,
    };
  };

  G.applyInitiativePreview = function (draft, preview) {
    if (!draft || !preview) return null;
    draft.initiatives = preview.initiatives.slice();
    if (Array.isArray(preview.work_items)) draft.work_items = preview.work_items.slice();
    if (preview.revision != null) draft.revision = preview.revision;
    G.lastPublishPayload = null;
    G.lastPublishDraftId = null;
    draft.initiative_preview = {
      draft_id: draft.draft_id || preview.draft_id || "",
      revision: preview.revision,
      project_preview_link: preview.project_preview_link,
      goals_return_link: preview.goals_return_link,
      zero_live_records: preview.zero_live_records,
    };
    G.initiativePreview = draft.initiative_preview;
    return draft;
  };

  G.proposeInitiatives = async function () {
    if (!G.currentDraft || !G.currentDraft.draft_id) return null;
    if (G.initiativePreviewBusy) return null;
    G.initiativePreviewBusy = true;
    const draft = G.currentDraft;
    const draftId = draft.draft_id;
    const revision = draft.revision;
    const stillCurrent = () => G.currentDraft === draft && draft.draft_id === draftId && draft.revision === revision;
    const button = document.querySelector ? document.querySelector("[data-growth-plan-propose-initiatives]") : null;
    if (button) button.disabled = true;
    G.status(t("goals-plan-loading", "Loading the plan…"));
    try {
      const included = new Map();
      const root = G.rootBody();
      if (root) root.querySelectorAll("[data-initiative-key]").forEach(function (box) {
        included.set(box.getAttribute("data-initiative-key"), box.checked);
      });
      const policy = { pinned_item_keys: [], excluded_item_keys: [], existing_projects: [] };
      (draft.initiatives || []).forEach(function (item) {
        const key = item.item_key;
        if (item.pinned) policy.pinned_item_keys.push(key);
        if ((included.get(key) ?? item.included) === false) policy.excluded_item_keys.push(key);
      });
      const response = await fetch(
        "/api/goals/growth-plan/" + encodeURIComponent(draftId) + "/initiatives/preview",
        {
          method: "POST",
          headers: G.headers(),
          credentials: "same-origin",
          body: JSON.stringify(policy),
        }
      );
      if (!response.ok) {
        const error = await G.readError(response);
        if (stillCurrent()) G.status(G.errorMessage(error));
        return null;
      }
      const preview = G.readInitiativePreview(await response.json());
      if (!stillCurrent()) return null;
      if (!preview || preview.draft_id !== draftId || !Number.isSafeInteger(preview.revision) ||
          preview.revision <= revision) {
        G.status(G.errorMessage({ status: response.status, code: "growth_plan_invalid" }));
        return null;
      }
      G.applyInitiativePreview(draft, preview);
      G.activeTab = "plan";
      G.renderDraft(G.currentDraft);
      G.status(preview.initiatives.length
        ? t("goals-plan-initiatives-ready",
          "Proposed initiatives are ready. Nothing has been created yet.")
        : t("goals-plan-initiatives-none",
          "No initiatives were proposed for the authorized departments yet. Nothing has been created."));
      return preview;
    } catch (error) {
      if (stillCurrent()) G.status(G.errorMessage(null));
      return null;
    } finally {
      G.initiativePreviewBusy = false;
      if (button) button.disabled = false;
    }
  };

  Object.assign(app, {
    growthPlanSelection: G.readSelection,
  });
})(window.__gbGoals = window.__gbGoals || {});
