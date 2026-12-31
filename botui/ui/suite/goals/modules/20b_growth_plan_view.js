// #4294 — Goals growth-plan view shell, entry form and simple typed states.
(function (app) {
  "use strict";

  const { t, escapeHtml } = app;
  const G = window.__gbGoalsGrowthPlan = window.__gbGoalsGrowthPlan || {};

  var TAB_HTML = `                    <button class="view-btn" type="button" role="tab" id="goals-tab-growth-plan" data-view="growth-plan" aria-selected="false" aria-controls="growth-plan-view" onclick="window.switchGoalsView && window.switchGoalsView('growth-plan')">
                        <span data-i18n="goals-plan-tab">Growth plan</span>
                    </button>
`;
  var VIEW_HTML = `            <div id="growth-plan-view" class="view-container" role="tabpanel" aria-labelledby="goals-tab-growth-plan" tabindex="0">
                <div class="templates-toolbar">
                    <div>
                        <h2 data-i18n="goals-plan-title">Plan from a goal</h2>
                        <p class="templates-hint" data-i18n="goals-plan-hint">Turn a growth goal into an editable cross-department plan. Nothing is created until you approve and publish.</p>
                    </div>
                </div>
                <p id="growth-plan-status" class="goals-plan-status" role="status" aria-live="polite" aria-atomic="true"></p>
                <div id="growth-plan-body" class="growth-plan-body"></div>
            </div>
`;

  G.ensureShell = function () {
    if (!document.getElementById("goals-tab-growth-plan")) {
      const toggle = document.querySelector(".goals-app .view-toggle");
      if (toggle) toggle.insertAdjacentHTML("beforeend", TAB_HTML);
    }
    if (!document.getElementById("growth-plan-view")) {
      const main = document.querySelector(".goals-app .goals-views");
      const template = main && main.querySelector("#templates-view");
      if (main && template) template.insertAdjacentHTML("beforebegin", VIEW_HTML);
      else if (main) main.insertAdjacentHTML("beforeend", VIEW_HTML);
    }
  };

  G.showGrowthPlanView = function () {
    G.ensureShell();
    if (typeof app.switchGoalsView === "function") app.switchGoalsView("growth-plan");
  };

  G.rootBody = function () {
    return document.getElementById("growth-plan-body");
  };

  G.manualFallbackHtml = function () {
    return '<div class="growth-plan-degraded" role="note">' +
      '<h3>' + escapeHtml(t("goals-plan-manual-title", "Manual fallback")) + "</h3>" +
      '<p>' + escapeHtml(t("goals-plan-manual-hint",
        "You can keep working with the simple objective form or ask a read-only question.")) + "</p>" +
      '<button type="button" class="btn-secondary" data-growth-plan-manual>' +
        escapeHtml(t("goals-plan-manual-action", "Create objective manually")) +
      "</button>" +
      "</div>";
  };

  G.summaryRow = function (label, value) {
    return '<div class="growth-plan-meta"><dt>' + escapeHtml(label) + "</dt><dd>" +
      escapeHtml(value) + "</dd></div>";
  };

  G.unresolvedHtml = function (items) {
    const list = Array.isArray(items) ? items : [];
    if (!list.length) return "";
    let html = '<section class="growth-plan-unresolved"><h3>' +
      escapeHtml(t("goals-plan-unresolved", "Missing or unresolved inputs")) + "</h3><ul>";
    list.forEach(function (item) {
      const question = item && item.question ? String(item.question) : String((item && item.field) || "");
      html += "<li>" + escapeHtml(question) + "</li>";
    });
    return html + "</ul></section>";
  };

  G.openManualFallback = function () {
    G.saveSelection({ mode: "manual" });
    if (typeof app.showCreateObjectiveModal === "function") app.showCreateObjectiveModal();
    else {
      G.renderForm({ manual: true });
      G.status(t("goals-plan-manual-hint",
        "You can keep working with the simple objective form or ask a read-only question."));
    }
  };

  G.renderForm = function (options) {
    const opts = options || {};
    const root = G.rootBody();
    if (!root) return;
    const selection = G.readSelection();
    const period = selection.period || G.currentPeriod();
    const manual = opts.manual === true || selection.mode === "manual";
    root.innerHTML =
      (manual ? '<p class="growth-plan-notice">' +
        escapeHtml(G.degradedMessage("automation_disabled")) + "</p>" : "") +
      '<div class="growth-plan-form">' +
        '<div class="form-group">' +
          '<label for="growth-plan-intent">' + escapeHtml(t("goals-plan-intent", "Goal")) + "</label>" +
          '<textarea id="growth-plan-intent" rows="3" placeholder="' +
            escapeHtml(t("goals-plan-intent-placeholder",
              "Example: Increase revenue by 30% and break it down by department, projects and tasks")) +
          '"></textarea>' +
        "</div>" +
        '<div class="form-row">' +
          '<div class="form-group">' +
            '<label for="growth-plan-period">' + escapeHtml(t("goals-plan-period", "Period")) + "</label>" +
            '<input id="growth-plan-period" type="text" value="' + escapeHtml(period) + '" />' +
          "</div>" +
          '<div class="form-group">' +
            '<label for="growth-plan-currency">' + escapeHtml(t("goals-plan-currency", "Currency")) + "</label>" +
            '<input id="growth-plan-currency" type="text" value="' +
              escapeHtml(selection.currency || "BRL") + '" />' +
          "</div>" +
        "</div>" +
        '<div class="form-group">' +
          '<label for="growth-plan-baseline">' + escapeHtml(t("goals-plan-baseline", "Baseline")) + "</label>" +
          '<input id="growth-plan-baseline" type="text" inputmode="decimal" placeholder="' +
            escapeHtml(t("goals-plan-not-provided", "Not provided")) + '" />' +
          '<p class="form-help">' + escapeHtml(t("goals-plan-baseline-missing",
            "Baseline not provided; amounts stay provisional until you add an authorized source.")) + "</p>" +
        "</div>" +
        '<div class="form-actions">' +
          '<button type="button" class="btn-secondary" data-growth-plan-chat>' +
            escapeHtml(t("goals-plan-open-chat", "Plan in Chat")) +
          "</button>" +
          '<button type="button" class="btn-primary" id="growth-plan-create">' +
            escapeHtml(t("goals-plan-create", "Create editable plan")) +
          "</button>" +
        "</div>" +
      "</div>" +
      (manual ? G.manualFallbackHtml() : "");
    G.bindFormEvents(root);
  };

  G.bindFormEvents = function (root) {
    const create = root.querySelector("#growth-plan-create");
    if (create) create.addEventListener("click", function () {
      const input = root.querySelector("#growth-plan-intent");
      const intent = String((input && input.value) || "").trim();
      if (!intent) {
        G.status(t("goals-plan-error-intent", "Enter a goal to plan."));
        if (input && typeof input.focus === "function") input.focus();
        return;
      }
      const periodInput = root.querySelector("#growth-plan-period");
      const currencyInput = root.querySelector("#growth-plan-currency");
      const baselineInput = root.querySelector("#growth-plan-baseline");
      const period = String((periodInput && periodInput.value) || "").trim();
      const currency = String((currencyInput && currencyInput.value) || "").trim().toUpperCase();
      const baseline = String((baselineInput && baselineInput.value) || "").trim();
      if (G.isReadOnlyQuestion(intent)) {
        G.runRevenueQuery(intent, period, currency);
        return;
      }
      const payload = { intent: intent, source: "goals_ui" };
      if (period) payload.period = period;
      if (currency) payload.currency = currency;
      if (baseline) {
        payload.baseline = { amount: baseline, currency: currency || "BRL", source_kind: "manual" };
      }
      G.createGrowthPlanDraft(payload);
    });
    const chat = root.querySelector("[data-growth-plan-chat]");
    if (chat) chat.addEventListener("click", function () {
      const input = root.querySelector("#growth-plan-intent");
      const question = String((input && input.value) || "").trim() ||
        t("chat-plan-goal-prompt", "Help me break down a goal");
      if (window.GBEntityChat && typeof window.GBEntityChat.planGoal === "function") {
        window.GBEntityChat.planGoal(question);
      } else {
        G.status(t("chat-plan-goal-unavailable",
          "Goal planning is unavailable in Chat right now. Your draft was kept."));
      }
    });
  };

  G.renderReadOnly = function (result) {
    const root = G.rootBody();
    if (!root) return;
    G.currentDraft = null;
    G.currentReadOnly = result;
    let html = '<div class="growth-plan-draft growth-plan-readonly">' +
      '<h3>' + escapeHtml(t("goals-plan-read-only-title", "Read-only revenue query")) + "</h3>" +
      '<p class="growth-plan-notice">' + escapeHtml(t("goals-plan-read-only-hint",
        "This answer only reads revenue data and creates no records.")) + "</p>" +
      '<dl class="growth-plan-summary">' +
        G.summaryRow(t("goals-plan-metric", "Metric"), G.humanValue(result && result.metric)) +
        G.summaryRow(t("goals-plan-period", "Period"), G.humanValue(result && result.period)) +
        G.summaryRow(t("goals-plan-currency", "Currency"), G.humanValue(result && result.currency)) +
        G.summaryRow(t("goals-plan-baseline", "Baseline"), G.moneyText(result && result.baseline)) +
        G.summaryRow(t("goals-plan-target", "Target"), G.moneyText(result && result.actual)) +
      "</dl>";
    html += G.unresolvedHtml(result && result.unresolved);
    html += '<div class="form-actions"><button type="button" class="btn-secondary" data-growth-plan-new>' +
      escapeHtml(t("goals-plan-create", "Create editable plan")) + "</button></div></div>";
    root.innerHTML = html;
    G.status("");
    G.bindDraftEvents(root);
  };

  G.renderCancelled = function (draft) {
    const root = G.rootBody();
    if (!root) return;
    G.currentDraft = draft;
    const started = draft.publication && draft.publication.status &&
      draft.publication.status !== "not_started";
    const message = started
      ? t("goals-plan-publication-cancelled-note",
        "Publication cancelled. Existing live records are kept; nothing further will be sent or created.")
      : t("goals-plan-cancelled",
        "This plan draft was cancelled. Nothing was published.");
    root.innerHTML = '<div class="growth-plan-draft">' +
      '<h3>' + escapeHtml(message) + "</h3>" +
      '<div class="form-actions"><button type="button" class="btn-primary" data-growth-plan-new>' +
        escapeHtml(t("goals-plan-create", "Create editable plan")) + "</button></div>" +
      G.manualFallbackHtml() + "</div>";
    G.bindDraftEvents(root);
  };

  G.renderManualError = function (message) {
    const root = G.rootBody();
    if (!root) return;
    G.currentDraft = null;
    root.innerHTML = '<div class="growth-plan-draft">' +
      '<p class="growth-plan-notice" role="alert">' + escapeHtml(message) + "</p>" +
      G.manualFallbackHtml() + "</div>";
    G.bindDraftEvents(root);
    G.status(message);
  };
})(window.__gbGoals = window.__gbGoals || {});
