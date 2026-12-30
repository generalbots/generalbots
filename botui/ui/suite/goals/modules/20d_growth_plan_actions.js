// #4294 — Goals growth-plan typed API actions, deep-link routing and boot.
(function (app) {
  "use strict";

  const { t } = app;
  const G = window.__gbGoalsGrowthPlan = window.__gbGoalsGrowthPlan || {};
  let booted = false;

  G.createGrowthPlanDraft = async function (payload) {
    G.status(t("goals-plan-loading", "Loading the plan…"));
    try {
      const response = await fetch("/api/goals/growth-plan/draft", {
        method: "POST",
        headers: G.headers(),
        credentials: "same-origin",
        body: JSON.stringify(payload),
      });
      if (!response.ok) {
        const refusal = await G.readError(response);
        if (refusal.code === "growth_plan_forbidden") {
          G.renderManualError(G.errorMessage(refusal));
        } else {
          G.status(G.errorMessage(refusal));
        }
        return;
      }
      const draft = await response.json();
      G.renderDraft(draft);
      if (G.canEditDraft(draft)) G.status(t("goals-plan-created", "Editable draft ready. Nothing has been published."));
    } catch (error) {
      G.status(G.errorMessage(null));
    }
  };

  G.rerunAssignmentDepartment = async function (departmentId, button) {
    const draft = G.currentDraft;
    if (!draft || !draft.draft_id || !G.canEditDraft(draft)) return;
    const unit = (draft.org_units || []).find(function (entry) {
      return entry && String(entry.id) === String(departmentId) &&
        entry.included !== false && !entry.restricted &&
        (entry.kind === "department" || entry.kind === "team");
    });
    if (!unit) return;
    const revision = draft.revision;
    const previousDisabled = button && button.disabled;
    if (button) button.disabled = true;
    G.status(t("goals-plan-redistributing", "Redistributing department work…"));
    try {
      const response = await fetch("/api/goals/growth-plan/" +
        encodeURIComponent(draft.draft_id) + "/assignments/preview", {
          method: "POST",
          headers: G.headers(),
          credentials: "same-origin",
          body: JSON.stringify({ rerun_department_id: unit.id }),
        });
      if (G.currentDraft !== draft || draft.revision !== revision) return;
      if (!response.ok) {
        G.status(G.errorMessage(await G.readError(response)));
        return;
      }
      await G.reloadDraft();
      if (!G.currentDraft || G.currentDraft.draft_id !== draft.draft_id) return;
      if (G.currentDraft.revision === revision) {
        G.status(G.errorMessage(null));
        return;
      }
      G.status(t("goals-plan-redistributed", "Department assignments updated for review."));
    } catch (error) {
      if (G.currentDraft === draft) G.status(G.errorMessage(null));
    } finally {
      if (button) button.disabled = !!previousDisabled;
    }
  };

  G.loadGrowthPlanDraft = async function (planId, detailUnit) {
    const id = String(planId || "").trim();
    if (!id) {
      G.renderForm();
      return;
    }
    const sequence = ++G.loadSequence;
    G.status(t("goals-plan-loading", "Loading the plan…"));
    let url = "/api/goals/growth-plan/" + encodeURIComponent(id);
    if (detailUnit) url += "?detail_unit=" + encodeURIComponent(detailUnit);
    try {
      const response = await fetch(url, {
        headers: G.headers(),
        credentials: "same-origin",
      });
      if (sequence !== G.loadSequence) return;
      if (!response.ok) {
        const refusal = await G.readError(response);
        if (refusal.code === "growth_plan_forbidden") {
          G.renderManualError(G.errorMessage(refusal));
        } else if (refusal.code === "growth_plan_not_found") {
          G.clearSelection();
          G.renderForm();
          G.status(G.errorMessage(refusal));
        } else {
          G.status(G.errorMessage(refusal));
        }
        return;
      }
      const draft = await response.json();
      if (sequence !== G.loadSequence) return;
      G.renderDraft(draft);
    } catch (error) {
      if (sequence !== G.loadSequence) return;
      G.status(G.errorMessage(null));
    }
  };

  G.runRevenueQuery = async function (question, period, currency) {
    G.status(t("goals-plan-loading", "Loading the plan…"));
    try {
      const response = await fetch("/api/goals/growth-plan/revenue/query", {
        method: "POST",
        body: JSON.stringify({ question, period, currency }),
        headers: G.headers(),
        credentials: "same-origin",
      });
      if (!response.ok) {
        G.status(G.errorMessage(await G.readError(response)));
        return;
      }
      const result = await response.json();
      G.renderReadOnly(result);
    } catch (error) {
      G.status(G.errorMessage(null));
    }
  };

  G.saveDraftEdits = async function () {
    const draft = G.currentDraft;
    if (!G.canEditDraft(draft) || !draft.draft_id) return;
    const payload = {
      expected_revision: G.currentDraft.revision,
      contributions: G.collectContributions(),
      work_items: G.collectWorkItems(),
      included_initiative_keys: G.collectIncludedInitiatives(),
      note: "edited in Goals preview",
    };
    if (!G.confirmRevenueEdit(document, draft, payload)) return;
    G.status(t("goals-plan-loading", "Loading the plan…"));
    try {
      const response = await fetch(
        "/api/goals/growth-plan/" + encodeURIComponent(G.currentDraft.draft_id),
        {
          method: "PUT",
          headers: G.headers(),
          credentials: "same-origin",
          body: JSON.stringify(payload),
        }
      );
      if (!response.ok) {
        const refusal = await G.readError(response);
        if (G.currentDraft !== draft) return;
        if (response.status === 403 && ["read_only_observer", "editor_without_department_scope"]
          .includes(refusal.reason)) {
          G.renderDraft(Object.assign({}, draft, {
            review: Object.assign({}, draft.review, { can_edit: false }),
          }));
        } else if (refusal.code === "growth_plan_conflict") {
          G.loadGrowthPlanDraft(draft.draft_id, G.readSelection().detail_unit || "");
        }
        G.status(G.errorMessage(refusal));
        return;
      }
      const updated = await response.json();
      if (G.currentDraft !== draft) return;
      G.lastPublishPayload = null;
      G.lastPublishDraftId = null;
      G.renderDraft(updated);
      G.status(t("goals-plan-saved", "Draft saved."));
    } catch (error) {
      G.status(G.errorMessage(null));
    }
  };

  G.refineDraft = async function () {
    if (!G.currentDraft || !G.currentDraft.draft_id) return;
    const input = document.getElementById("growth-plan-refine-input");
    const intent = String((input && input.value) || "").trim();
    if (!intent) {
      G.status(t("goals-plan-error-intent", "Enter a goal to plan."));
      if (input && typeof input.focus === "function") input.focus();
      return;
    }
    const selection = G.readSelection();
    if (G.isReadOnlyQuestion(intent)) {
      G.runRevenueQuery(
        intent,
        selection.period || G.currentDraft.period || "",
        selection.currency || G.currentDraft.currency || ""
      );
      return;
    }
    const payload = {
      intent: intent,
      plan_id: G.currentDraft.draft_id,
      expected_revision: G.currentDraft.revision,
      period: selection.period || G.currentDraft.period || undefined,
      currency: selection.currency || G.currentDraft.currency || undefined,
    };
    // Carry only a user-entered baseline. Never turn a connected or redacted
    // source into a manual amount when asking for another preview.
    const revenue = G.currentDraft.revenue || {};
    if (G.canEditDraft(G.currentDraft) && revenue.source_kind === "manual" &&
        revenue.baseline && /^\d+(\.\d+)?$/.test(revenue.baseline.amount) &&
        payload.currency === revenue.baseline.currency && payload.period === G.currentDraft.period) {
      payload.baseline = {
        amount: revenue.baseline.amount,
        currency: revenue.baseline.currency,
        source_kind: "manual",
        source_ref: revenue.source_ref,
        source_revision: revenue.source_revision,
        manual_provenance: revenue.baseline_provenance,
        verified: !!revenue.baseline_provenance && revenue.provisional === false,
        entity_scope: revenue.entity_scope,
        branch_filter: revenue.branch_filter,
        gross_or_net: revenue.gross_or_net,
        includes_cancellations: revenue.includes_cancellations,
        includes_returns: revenue.includes_returns,
        includes_taxes: revenue.includes_taxes,
        as_of: revenue.as_of,
        as_of_period_start: revenue.baseline_window_start,
        as_of_period_end: revenue.baseline_window_end,
      };
      if (revenue.comparison_period) {
        payload.revenue = { comparison_period: revenue.comparison_period, metric: revenue.metric };
      }
    }
    return G.createGrowthPlanDraft(payload);
  };

  G.cancelDraft = async function () {
    if (!G.currentDraft || !G.currentDraft.draft_id) return;
    const previous = G.currentDraft;
    const revision = previous.revision;
    const stillCurrent = () => G.currentDraft === previous && previous.revision === revision;
    G.status(t("goals-plan-loading", "Loading the plan…"));
    try {
      const response = await fetch(
        "/api/goals/growth-plan/" + encodeURIComponent(previous.draft_id) + "/cancel",
        {
          method: "POST",
          headers: G.headers(),
          credentials: "same-origin",
          body: JSON.stringify({
            expected_revision: previous.revision,
            reason: "cancelled in Goals UI",
          }),
        }
      );
      if (!response.ok) {
        const refusal = await G.readError(response);
        if (!stillCurrent()) return;
        if (refusal.code === "growth_plan_conflict") {
          G.loadGrowthPlanDraft(previous.draft_id, G.readSelection().detail_unit || "");
        }
        G.status(G.errorMessage(refusal));
        return;
      }
      const cancelled = await response.json();
      if (!stillCurrent()) return;
      G.lastPublishPayload = null;
      G.lastPublishDraftId = null;
      G.renderDraft(cancelled);
      const started = cancelled.publication && cancelled.publication.status &&
        cancelled.publication.status !== "not_started";
      G.status(started
        ? t("goals-plan-publication-cancelled-note",
          "Publication cancelled. Existing live records are kept; nothing further will be sent or created.")
        : t("goals-plan-cancelled",
          "This plan draft was cancelled. Nothing was published."));
    } catch (error) {
      if (stillCurrent()) G.status(G.errorMessage(null));
    }
  };

  G.applyDeepLink = function (params) {
    const source = params || {};
    if (!source.tab && !source.plan_id && !source.mode && !source.detail_unit) return false;
    const patch = { view: "growth-plan" };
    ["plan_id", "revision", "period", "branch_id", "detail_unit", "mode"]
      .forEach(function (key) {
        if (source[key]) patch[key] = String(source[key]);
      });
    if (source.mode === "manual") patch.mode = "manual";
    G.saveSelection(patch);
    G.showGrowthPlanView();
    if (source.plan_id) {
      G.loadGrowthPlanDraft(source.plan_id, source.detail_unit || "");
      return true;
    }
    if (source.mode === "manual") {
      G.renderForm({ manual: true });
      return true;
    }
    if (source.mode === "read-only") {
      G.runRevenueQuery("quanto faturamos?", source.period || "", "");
      return true;
    }
    if (source.tab === "growth-plan" && G.currentDraft && G.currentDraft.draft_id) {
      G.renderDraft(G.currentDraft);
      return true;
    }
    G.renderForm();
    return true;
  };

  G.openPlanFromGoal = function () {
    G.showGrowthPlanView();
    const selection = G.readSelection();
    if (selection.plan_id) {
      G.loadGrowthPlanDraft(selection.plan_id, selection.detail_unit || "");
    } else {
      G.renderForm({ manual: selection.mode === "manual" });
    }
  };

  document.addEventListener("gb:deep-link", function (event) {
    const detail = event && event.detail ? event.detail : {};
    if (detail.appId && String(detail.appId).indexOf("goals") !== 0) return;
    G.applyDeepLink(detail.params || {});
  });

  document.addEventListener("click", function (event) {
    const button = event.target && event.target.closest
      ? event.target.closest("#goals-plan-from-goal-btn")
      : null;
    if (!button) return;
    event.preventDefault();
    G.openPlanFromGoal();
  });

  G.boot = function () {
    if (booted) return;
    booted = true;
    G.ensureShell();
    const params = G.deepLinkParams();
    const saved = G.readSelection();
    if (params.tab === "growth-plan" && !params.plan_id && !params.mode && saved.plan_id) {
      params.plan_id = saved.plan_id;
      params.detail_unit = params.detail_unit || saved.detail_unit;
    }
    if (G.applyDeepLink(params)) return;
    if (saved && saved.view === "growth-plan" && (saved.plan_id || saved.mode)) {
      G.showGrowthPlanView();
      if (saved.plan_id) G.loadGrowthPlanDraft(saved.plan_id, saved.detail_unit || "");
      else G.renderForm({ manual: saved.mode === "manual" });
    }
  };

  Object.assign(app, {
    openGrowthPlan: G.openPlanFromGoal,
    loadGrowthPlanDraft: function () {
      const selection = G.readSelection();
      if (selection.plan_id) {
        return G.loadGrowthPlanDraft(selection.plan_id, selection.detail_unit || "");
      }
      G.renderForm({ manual: selection.mode === "manual" });
    },
    createGrowthPlanDraft: G.createGrowthPlanDraft,
    renderGrowthPlanDraft: G.renderDraft,
  });

  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", G.boot);
  else window.setTimeout(G.boot, 0);
})(window.__gbGoals = window.__gbGoals || {});
