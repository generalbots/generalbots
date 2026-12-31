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
        G.manualFields() +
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

  function measures() {
    return {
      net_invoiced_revenue: t("goals-base-net", "Net invoiced revenue"),
      recognized_revenue: t("goals-base-recognized", "Recognized revenue"),
      collected_cash: t("goals-base-cash", "Collected cash"),
    };
  }

  G.manualFields = function (revenue) {
    const field = (name, label, type) => '<div class="form-group"><label for="base-' + name +
      '">' + escapeHtml(label) + '</label><input id="base-' + name + '" type="' + type + '"></div>';
    const check = (name, label) => '<label class="growth-plan-check"><input type="checkbox" id="base-' +
      name + '">' + escapeHtml(label) + '</label>';
    return '<details class="growth-plan-manual"><summary>' +
      escapeHtml(t("goals-base-manual", "Manual baseline")) + '</summary>' +
      field("sync", t("goals-base-sync", "Synced key result ID (leave the amount blank)"), "text") +
      (revenue ? field("amount", t("goals-plan-baseline", "Baseline"), "text") : "") +
      '<div class="form-row">' +
      '<div class="form-group"><label for="base-metric">' + escapeHtml(t("goals-plan-metric", "Metric")) +
      '</label><select id="base-metric"><option value="">—</option>' +
      Object.entries(measures()).map(([key, label]) => '<option value="' + key + '">' +
        escapeHtml(label) + '</option>').join("") + '</select></div>' +
      field("report", t("goals-base-report", "Confirmed by and source report"), "text") +
      '</div><div class="form-row">' +
      field("revision", t("goals-plan-financial-revision", "Financial source revision"), "text") +
      field("asof", t("goals-plan-source-as-of", "Source verified at (ISO time)"), "datetime-local") +
      '</div><div class="form-row">' +
      field("forecast", t("goals-plan-forecast", "Forecast"), "text") +
      field("season", t("goals-plan-forecast-assumptions", "Forecast assumptions"), "text") +
      '</div>' + check("prior", t("goals-base-prior", "Compare the same period last year")) +
      check("confirm", t("goals-base-confirm", "I confirm the amount and source")) + '</details>';
  };

  G.addManualBaseline = function (root, payload, amount) {
    const input = name => root.querySelector("#base-" + name);
    const value = name => String(input(name)?.value || "").trim();
    const period = /^(annual|q[1-4]|h[12])-(\d{4})$|^(\d{4})$/i.exec(payload.period || "");
    const revenue = {};
    if (value("metric")) revenue.metric = value("metric");
    if (input("prior")?.checked && period) {
      revenue.comparison_period = (period[1] ? period[1] + "-" : "") + (Number(period[2] || period[3]) - 1);
    }
    if (value("forecast")) revenue.annual_forecast = value("forecast");
    if (value("season")) revenue.seasonality_assumption = value("season");
    if (value("sync")) {
      if (amount || !revenue.comparison_period) {
        const field = amount ? input("sync") : input("prior");
        root.querySelector(".growth-plan-manual").open = true;
        field.focus();
        G.status(field.labels[0].textContent);
        return false;
      }
      payload.revenue = { ...revenue, source_kind: "key_result", source_ref: value("sync") };
      return true;
    }
    if (Object.keys(revenue).length) payload.revenue = revenue;
    const verified = !!input("confirm")?.checked;
    const asOf = new Date(value("asof"));
    if (verified) {
      for (const name of ["metric", "report", "revision", "asof", "prior"]) {
        const valid = name === "prior" ? revenue.comparison_period :
          name === "asof" ? Number.isFinite(asOf.getTime()) && asOf <= new Date() : value(name);
        if (!valid || !amount) {
          const field = !amount ? (input("amount") || root.querySelector("#growth-plan-baseline")) :
            name === "prior" && !period && root.querySelector("#growth-plan-period") ? root.querySelector("#growth-plan-period") : input(name);
          root.querySelector(".growth-plan-manual").open = true;
          field.focus();
          G.status(field.labels[0].textContent);
          return false;
        }
      }
    }
    if (amount && !payload.currency) {
      const field = root.querySelector("#growth-plan-currency");
      if (field) field.focus();
      G.status(t("goals-plan-currency", "Currency"));
      return false;
    }
    if (amount) payload.baseline = {
      amount, currency: payload.currency, source_kind: "manual", verified,
      manual_provenance: value("report") || undefined,
      source_revision: value("revision") || undefined,
      as_of: Number.isFinite(asOf.getTime()) ? asOf.toISOString() : undefined,
    };
    return true;
  };

  G.confirmRevenueEdit = function (root, draft, payload) {
    if (!draft.review?.can_edit_revenue || !G.canEditDraft(draft) ||
        !root.querySelector("#base-confirm")?.checked) return true;
    const patch = { period: draft.period, currency: draft.currency };
    const amount = root.querySelector("#base-amount").value.trim();
    if (!G.addManualBaseline(root, patch, amount)) return false;
    payload.revenue = patch.revenue;
    if (patch.baseline) {
      const previous = draft.revenue;
      // A confirmation edits provenance and amount, not the scope of the report.
      // Never carry a connected source into a manual entry.
      if (previous?.source_kind === "manual") {
        patch.baseline.entity_scope = previous.entity_scope;
        patch.baseline.branch_filter = previous.branch_filter;
        if (previous.metric === patch.revenue.metric) {
          patch.baseline.gross_or_net = previous.gross_or_net;
          patch.baseline.includes_cancellations = previous.includes_cancellations;
          patch.baseline.includes_returns = previous.includes_returns;
          patch.baseline.includes_taxes = previous.includes_taxes;
        }
        if (previous.comparison_period && previous.comparison_period === patch.revenue.comparison_period) {
          patch.baseline.as_of_period_start = previous.baseline_window_start;
          patch.baseline.as_of_period_end = previous.baseline_window_end;
        }
      }
      payload.revenue.baseline = patch.baseline;
    }
    return true;
  };

  G.revenueSummary = function (draft) {
    const r = draft.revenue || {};
    if (r.finance_detail_restricted || draft.review?.restricted_finance) {
      return G.summaryRow(t("goals-plan-restricted-finance", "Restricted financial detail"),
        t("goals-plan-restricted-finance-note", "Restricted financial detail is hidden for your role."));
    }
    const intent = draft.intent || {};
    const row = (label, value) => G.summaryRow(label, G.humanValue(value));
    const flag = value => value === true ? t("goals-plan-yes", "Yes") :
      value === false ? t("goals-plan-no", "No") : "";
    const windowText = (start, end, fallback) => start && end ? start + " – " + end : fallback;
    const change = r.requested_relative_change ?? intent.relative_change_percent;
    const percent = change != null && change !== "" && Number.isFinite(Number(change))
      ? new Intl.NumberFormat(document.documentElement?.lang || undefined,
          { minimumFractionDigits: 1, maximumFractionDigits: 18 }).format(Number(change)) + "%" : change;
    const metric = r.metric || intent.metric;
    return row(t("goals-plan-metric", "Metric"), measures()[metric] || r.metric_label || metric) +
      row(t("goals-plan-change", "Relative change"), percent) +
      row(t("goals-plan-comparison-period", "Comparison period"),
        windowText(r.baseline_window_start, r.baseline_window_end, r.comparison_period || intent.comparison_period)) +
      row(t("goals-plan-target-period", "Target period"),
        windowText(r.target_window_start, r.target_window_end, intent.target_period || draft.period)) +
      row(t("goals-plan-scope", "Organizational scope"), r.entity_scope || intent.organizational_scope) +
      row(t("goals-base-filter", "Branch filter"), r.branch_filter) +
      row(t("goals-plan-currency", "Currency"), r.currency || draft.currency) +
      row(t("goals-plan-baseline", "Baseline"), G.moneyText(r.baseline)) +
      row(t("goals-plan-target", "Target"), G.moneyText(r.absolute_target)) +
      row(t("goals-plan-incremental-ambition", "Incremental ambition"), G.moneyText(r.incremental_delta)) +
      row(t("goals-plan-financial-calculation", "Financial calculation"), r.calculation) +
      row(t("goals-base-source", "Authoritative source"), r.authoritative_source || r.source_kind) +
      (r.source_ref ? row(t("goals-base-report", "Confirmed by and source report"), r.source_ref) : "") +
      row(t("goals-plan-financial-revision", "Financial source revision"), r.source_revision) +
      row(t("goals-plan-source-as-of", "Source verified at (ISO time)"), r.as_of) +
      row(t("goals-base-treatment", "Gross or net"), r.gross_or_net) +
      row(t("goals-base-cancelled", "Includes cancellations"), flag(r.includes_cancellations)) +
      row(t("goals-base-returns", "Includes returns"), flag(r.includes_returns)) +
      row(t("goals-base-tax", "Includes taxes"), flag(r.includes_taxes)) +
      (r.partial_period ? row(t("goals-plan-same-elapsed", "Same elapsed window"), r.equivalent_prior_year_window) +
        row(t("goals-plan-forecast", "Forecast"), r.annual_forecast) +
        row(t("goals-plan-forecast-assumptions", "Forecast assumptions"), r.seasonality_assumption) : "") +
      (r.historical_change_note ? row(t("goals-plan-baseline", "Baseline"), r.historical_change_note) : "") +
      (r.source_warnings?.length ? row(t("goals-plan-source-freshness", "Source freshness"), r.source_warnings.join(" · ")) : "");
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
      if (!G.addManualBaseline(root, payload, baseline)) return;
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
