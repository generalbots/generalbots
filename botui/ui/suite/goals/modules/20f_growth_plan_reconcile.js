// #4300 — revenue reconciliation report, evidence drill-downs and proposals.
(function (app) {
  "use strict";

  const { t, escapeHtml } = app;
  const G = window.__gbGoalsGrowthPlan = window.__gbGoalsGrowthPlan || {};

  function input(label, id, value, type) {
    return '<label for="' + id + '">' + escapeHtml(label) +
      '<input id="' + id + '" type="' + (type || "text") + '" value="' +
      escapeHtml(value == null ? "" : String(value)) + '" /></label>';
  }

  function proposalStatus(proposal) {
    return String((proposal && proposal.status) || "proposed").toLowerCase();
  }

  function drillLink(row, draft) {
    const text = escapeHtml(String(row.title || row.item_key || ""));
    let href = String(row.drill_down || "");
    if (href.indexOf("tasks:") === 0) {
      const key = href.slice(6);
      const work = (draft.work_items || []).find(function (item) {
        return String(item.item_key) === key;
      });
      const taskId = (work && (work.linked_task_id || work.stable_task_id)) || row.linked_id;
      href = taskId ? "app://tasks?task_id=" + taskId : "app://tasks";
    } else if (href.indexOf("project:") === 0) {
      const key = href.slice(8);
      const initiative = (draft.initiatives || []).find(function (item) {
        return String(item.item_key) === key;
      });
      href = initiative && initiative.project_deep_link ? initiative.project_deep_link
        : (row.linked_id ? "app://project?project_id=" + row.linked_id : "app://project");
    } else if (href.indexOf("goals:") === 0) {
      href = row.linked_id ? "app://goals?okr_id=" + row.linked_id : "app://goals?tab=growth-plan";
    }
    if (!/^(app:\/\/|\/|#)/.test(href)) href = "app://goals?tab=growth-plan";
    return '<a href="' + escapeHtml(href) + '" data-reconcile-drill="' +
      escapeHtml(String(row.drill_down || "")) + '">' + text + "</a>";
  }

  function eventsHtml() {
    const events = Array.isArray(G.reconcileEvents) ? G.reconcileEvents : [];
    let html = '<div class="growth-plan-events" data-reconcile-events><h4>' +
      escapeHtml(t("goals-plan-events", "Revenue events")) + "</h4>" +
      '<div class="form-row">' +
      '<label>' + escapeHtml(t("goals-plan-event-id", "Event ID")) +
      '<input id="reconcile-event-id" type="text" /></label>' +
      '<label>' + escapeHtml(t("goals-plan-event-kind", "Event kind")) +
      '<select id="reconcile-event-kind">' +
      ["credit_note", "refund", "reversal", "adjustment", "invoice"].map(function (kind) {
        return '<option value="' + kind + '">' + escapeHtml(kind) + "</option>";
      }).join("") + "</select></label>" +
      '<label>' + escapeHtml(t("goals-plan-event-amount", "Event amount")) +
      '<input id="reconcile-event-amount" type="text" inputmode="decimal" /></label>' +
      '<button type="button" class="btn-secondary" data-reconcile-add-event>' +
      escapeHtml(t("goals-plan-add-event", "Add event")) + "</button></div>";
    if (events.length) {
      html += '<ul class="growth-plan-detail-list" data-reconcile-event-list>';
      events.forEach(function (event) {
        html += "<li>" + escapeHtml(String(event.id)) + " · " +
          escapeHtml(String(event.kind)) + " · " + escapeHtml(String(event.amount)) + "</li>";
      });
      html += "</ul>";
    }
    return html + "</div>";
  }

  function formHtml(draft, report) {
    const req = G.reconcileRequest || {};
    const phase = (req.phased_plan || [])[0] || {};
    const value = function (key, fallback) {
      return req[key] != null ? req[key] : fallback;
    };
    const currency = draft.currency || "BRL";
    const rev = draft.revenue || {};
    return '<form class="growth-plan-reconcile-form" data-reconcile-form>' +
      '<h4>' + escapeHtml(t("goals-plan-reconcile-inputs", "Reconciliation inputs")) + "</h4>" +
      '<div class="form-row">' +
      input(t("goals-plan-actual-revenue", "Actual revenue"), "reconcile-actual",
        value("actual", report && report.actual_revenue != null ? report.actual_revenue : rev.actual)) +
      input(t("goals-plan-comparable-prior", "Comparable prior period"), "reconcile-prior",
        value("previous_actual", report && report.comparable_prior_period != null
          ? report.comparable_prior_period : "")) +
      input(t("goals-plan-annual-target", "Annual target"), "reconcile-target",
        value("target", report && report.annual_target != null
          ? report.annual_target : rev.absolute_target && rev.absolute_target.amount)) +
      input(t("goals-plan-baseline", "Baseline"), "reconcile-baseline",
        value("baseline", rev.baseline && rev.baseline.amount)) +
      "</div>" +
      '<div class="form-row">' +
      input(t("goals-plan-source-as-of", "Source verified at (ISO time)"), "reconcile-source-as-of",
        value("source_as_of", report && report.last_verified_at ? report.last_verified_at : "")) +
      input(t("goals-plan-stale-hours", "Stale after (hours)"), "reconcile-stale-hours",
        value("stale_after_hours", 24), "number") +
      input(t("goals-plan-elapsed-fraction", "Elapsed fraction (partial period)"), "reconcile-elapsed",
        value("elapsed_fraction", "")) +
      '<label class="growth-plan-check"><input id="reconcile-partial" type="checkbox"' +
      (value("partial_period", report ? report.partial_period : rev.partial_period) ? " checked" : "") + " /> " +
      escapeHtml(t("goals-plan-partial-period", "Partial period — compare same elapsed window")) +
      "</label></div>" +
      '<div class="form-row">' +
      '<label for="reconcile-scenario">' + escapeHtml(t("goals-plan-scenario", "Scenario")) +
      '<select id="reconcile-scenario">' +
      '<option value="">' + escapeHtml(t("goals-plan-no-scenario", "No scenario")) + "</option>" +
      '<option value="without_new_hires"' +
      (value("scenario", "") === "without_new_hires" ? " selected" : "") + ">" +
      escapeHtml(t("goals-plan-scenario-no-hires", "Refaça o plano sem novas contratações")) +
      "</option></select></label>" +
      input(t("goals-plan-published-target", "Published target"), "reconcile-published-target",
        value("published_target", report && report.scenario_comparison
          ? report.scenario_comparison.published_target : "")) +
      input(t("goals-plan-revised-target", "Revised target"), "reconcile-revised-target",
        value("revised_target", report && report.scenario_comparison
          ? report.scenario_comparison.revised_target : "")) +
      "</div>" +
      '<div class="form-row">' +
      input(t("goals-plan-phase-label", "Phase label"), "reconcile-phase-label",
        phase.label) +
      input(t("goals-plan-phase-target", "Phase expected target"), "reconcile-phase-target",
        phase.expected_target) +
      input(t("goals-plan-phase-fraction", "Phase elapsed fraction"), "reconcile-phase-fraction",
        phase.elapsed_fraction) +
      "</div>" + eventsHtml() +
      '<div class="form-actions">' +
      '<button type="button" class="btn-primary" data-reconcile-run>' +
      escapeHtml(t("goals-plan-run-reconcile", "Run reconciliation")) + "</button>" +
      '<button type="button" class="btn-secondary" data-reconcile-scenario-no-hires>' +
      escapeHtml(t("goals-plan-run-no-hires", "Run refaça o plano sem novas contratações")) +
      "</button>" +
      '<span class="form-help">' + escapeHtml(t("goals-plan-currency", "Currency")) +
      ": " + escapeHtml(currency) + "</span></div></form>";
  }

  function moneyFormatter(currency) {
    let formatter;
    if (/^[A-Z]{3}$/.test(currency)) {
      try {
        formatter = new Intl.NumberFormat(document.documentElement.lang || undefined,
          { style: "currency", currency: currency });
      } catch (_) {
        // Keep the exact amount when the page locale is unsupported.
      }
    }
    return function (value) {
      if (value == null || value === "") return t("goals-plan-not-provided", "Not provided");
      const text = String(value);
      if (!/^-?\d+(?:\.\d+)?$/.test(text)) return text;
      return formatter ? formatter.format(text) : (text + " " + currency).trim();
    };
  }

  function summaryHtml(draft, report) {
    const money = moneyFormatter(report.currency || draft.currency || "");
    const freshness = report.source_fresh
      ? t("goals-plan-source-fresh", "Source fresh")
      : t("goals-plan-source-stale", "Stale source warning");
    return '<section class="growth-plan-section" data-reconcile-report><h3>' +
      escapeHtml(t("goals-plan-reconciliation-report", "Revenue reconciliation report")) + "</h3>" +
      '<p class="growth-plan-notice">' + escapeHtml(t("goals-plan-actual-vs-forecast",
        "Actual revenue is received revenue; forecast and future targets are projections and are never labeled as received.")) +
      "</p><dl class=\"growth-plan-summary\">" +
      G.summaryRow(t("goals-plan-actual-revenue", "Actual revenue"), money(report.actual_revenue)) +
      G.summaryRow(t("goals-plan-comparable-prior", "Comparable prior period"),
        money(report.comparable_prior_period)) +
      G.summaryRow(t("goals-plan-growth-rate", "Growth rate"), String(report.growth_rate_percent) + "%") +
      G.summaryRow(t("goals-plan-annual-target", "Annual target"), money(report.annual_target)) +
      G.summaryRow(t("goals-plan-incremental-ambition", "Incremental ambition"),
        money(report.incremental_ambition)) +
      G.summaryRow(t("goals-plan-incremental-reached", "Incremental reached"),
        money(report.incremental_reached) + " (" + String(report.incremental_reached_percent) + "%)") +
      G.summaryRow(t("goals-plan-remaining-gap", "Remaining gap"), money(report.remaining_gap)) +
      G.summaryRow(t("goals-plan-progress-phased", "Progress vs phased plan"),
        G.humanValue(report.progress_vs_phased_plan)) +
      G.summaryRow(t("goals-plan-phase-expected", "Phase expected"), G.humanValue(report.phase_expected)) +
      G.summaryRow(t("goals-plan-partial-comparison", "Partial-period comparison"),
        report.partial_period && report.elapsed_window_comparison
          ? t("goals-plan-same-elapsed", "Same elapsed window") : t("goals-plan-full-period", "Full period")) +
      G.summaryRow(t("goals-plan-source-freshness", "Source freshness"), freshness) +
      G.summaryRow(t("goals-plan-last-verified", "Last verified"),
        G.humanValue(report.last_verified_at)) +
      G.summaryRow(t("goals-plan-forecast", "Forecast"), G.humanValue(report.forecast)) +
      G.summaryRow(t("goals-plan-forecast-assumptions", "Forecast assumptions"),
        escapeHtml((report.forecast_assumptions || []).join("; ") ||
          t("goals-plan-none", "None"))) +
      G.summaryRow(t("goals-plan-tasks-no-credit", "Tasks completed do not credit revenue"),
        report.tasks_completed_do_not_credit_revenue ? t("goals-plan-yes", "Yes") : t("goals-plan-no", "No")) +
      G.summaryRow(t("goals-plan-restricted-finance", "Restricted financial detail"),
        report.restricted_finance_hidden ? t("goals-plan-restricted-shown", "Hidden / restricted")
          : t("goals-plan-visible", "Visible")) +
      "</dl>" +
      (report.stale_warning ? '<p class="growth-plan-warning" data-stale-warning>' +
        escapeHtml(String(report.stale_warning)) + "</p>" : "") + "</section>";
  }

  function componentsHtml(report, draft) {
    const money = moneyFormatter(report.currency || draft.currency || "");
    const comp = report.component_reconciliation || {};
    let html = '<section class="growth-plan-section" data-component-reconciliation><h3>' +
      escapeHtml(t("goals-plan-component-reconciliation", "Component reconciliation")) + "</h3>" +
      '<div class="growth-plan-table-wrap"><table class="growth-plan-table" data-component-table>' +
      "<thead><tr><th>" + escapeHtml(t("goals-plan-component", "Component")) + "</th><th>" +
      escapeHtml(t("goals-plan-kind", "Contribution kind")) + "</th><th>" +
      escapeHtml(t("goals-plan-amount", "Amount")) + "</th><th>" +
      escapeHtml(t("goals-plan-evidence", "Evidence")) + "</th></tr></thead><tbody>";
    (comp.components || []).forEach(function (row) {
      html += "<tr><td>" + escapeHtml(String(row.unit_name || row.component_key || "")) + "</td><td>" +
        escapeHtml(G.contributionKindLabel(row.kind)) + "</td><td>" +
        escapeHtml(money(row.amount)) + "</td><td>" +
        escapeHtml((row.evidence_ids || []).join(", ") || t("goals-plan-none", "None")) +
        "</td></tr>";
    });
    html += "</tbody></table></div><dl class=\"growth-plan-summary\">" +
      G.summaryRow(t("goals-plan-component-total", "Component total"), money(comp.component_total)) +
      G.summaryRow(t("goals-plan-finance-total", "Finance total"), money(comp.finance_total)) +
      G.summaryRow(t("goals-plan-unattributed", "Unattributed difference"),
        money(comp.unattributed_difference) +
        (comp.unattributed_explanation ? " — " + escapeHtml(String(comp.unattributed_explanation)) : "")) +
      G.summaryRow(t("goals-plan-refunds", "Refunds"), money(comp.refunds)) +
      G.summaryRow(t("goals-plan-reversals", "Reversals"), money(comp.reversals)) +
      G.summaryRow(t("goals-plan-duplicate-events", "Duplicate events ignored"),
        escapeHtml(String(comp.duplicate_events_count || 0)) + " (" +
        escapeHtml((comp.duplicate_events_ignored || []).join(", ") || t("goals-plan-none", "None")) + ")") +
      G.summaryRow(t("goals-plan-mutually-exclusive", "Mutually exclusive components"),
        comp.mutually_exclusive ? t("goals-plan-yes", "Yes") : t("goals-plan-no", "No")) +
      "</dl>";
    if ((comp.event_explanations || []).length) {
      html += '<ul class="growth-plan-detail-list" data-event-explanations>';
      comp.event_explanations.forEach(function (line) {
        html += "<li>" + escapeHtml(String(line)) + "</li>";
      });
      html += "</ul>";
    }
    html += '<h4>' + escapeHtml(t("goals-plan-supporting-indicators", "Supporting indicators")) + "</h4>";
    if (!(comp.supporting_indicators || []).length) {
      html += '<p class="form-help">' + escapeHtml(t("goals-plan-none", "None")) + "</p>";
    } else {
      html += '<div class="growth-plan-table-wrap"><table class="growth-plan-table" data-supporting-table>' +
        "<thead><tr><th>" + escapeHtml(t("goals-plan-indicator", "Indicator")) + "</th><th>" +
        escapeHtml(t("goals-plan-value", "Value")) + "</th><th>" +
        escapeHtml(t("goals-plan-counts-revenue", "Counts toward revenue")) + "</th></tr></thead><tbody>";
      comp.supporting_indicators.forEach(function (row) {
        html += "<tr><td>" + escapeHtml(String(row.label || row.key)) + "</td><td>" +
          escapeHtml(String(row.value || "")) + "</td><td>" +
          (row.counts_toward_revenue ? t("goals-plan-yes", "Yes") : t("goals-plan-no", "No")) +
          "</td></tr>";
      });
      html += "</tbody></table></div>";
    }
    return html + "</section>";
  }

  function blockersHtml(draft, report) {
    const rows = report.blockers || [];
    let html = '<section class="growth-plan-section" data-blockers><h3>' +
      escapeHtml(t("goals-plan-blockers", "Likely blockers (hypotheses)")) + "</h3>";
    if (!rows.length) {
      return html + '<p class="form-help">' + escapeHtml(t("goals-plan-none", "None")) + "</p></section>";
    }
    html += '<div class="growth-plan-list">';
    rows.forEach(function (row) {
      html += '<div class="growth-plan-row" data-blocker-id="' + escapeHtml(String(row.id || "")) + '">' +
        '<strong>' + escapeHtml(String(row.label || "hypothesis")) + "</strong>" +
        "<p>" + escapeHtml(String(row.description || "")) + "</p>" +
        '<p class="form-help">' + escapeHtml(t("goals-plan-evidence", "Evidence")) + ": " +
        escapeHtml((row.evidence || []).join(", ") || t("goals-plan-none", "None")) + "</p>";
      (row.evidence || []).forEach(function (evidence) {
        html += drillLink({ title: evidence, drill_down: evidence, item_key: evidence }, draft);
      });
      html += "</div>";
    });
    return html + "</div></section>";
  }

  function proposalsHtml(report, draft) {
    const rows = report.corrective_proposals || [];
    const canEdit = !(report && report.restricted_finance_hidden) &&
      (!draft.review || (draft.review.can_edit !== false && !draft.review.restricted_finance));
    const accepted = report.accepted_changes || [];
    let html = '<section class="growth-plan-section" data-corrective-proposals><h3>' +
      escapeHtml(t("goals-plan-corrective-proposals", "Corrective proposals")) + "</h3>" +
      '<p class="form-help">' + escapeHtml(t("goals-plan-proposals-no-auto",
        "Proposals need approval; they never send reminders or rewrite targets automatically.")) + "</p>";
    if (!rows.length) {
      html += '<p class="form-help">' + escapeHtml(t("goals-plan-none", "None")) + "</p>";
    } else {
      rows.forEach(function (row) {
        const status = proposalStatus(row);
        html += '<div class="growth-plan-row" data-proposal-id="' + escapeHtml(String(row.id)) +
          '" data-proposal-status="' + escapeHtml(status) + '">' +
          '<strong>' + escapeHtml(String(row.title || "")) + "</strong>" +
          '<span class="growth-plan-badge">' + escapeHtml(status) + "</span>" +
          "<p>" + escapeHtml(String(row.action || "")) + "</p>" +
          "<dl class=\"growth-plan-summary\">" +
          G.summaryRow(t("goals-plan-start", "Start"), G.humanValue(row.start_date)) +
          G.summaryRow(t("goals-plan-deadline", "Deadline"), G.humanValue(row.deadline)) +
          G.summaryRow(t("goals-plan-projected-benefit", "Projected benefit"),
            G.humanValue(row.projected_benefit)) +
          G.summaryRow(t("goals-plan-cost", "Cost"), G.humanValue(row.cost)) +
          G.summaryRow(t("goals-plan-deadline-risk", "Deadline risk"), G.humanValue(row.deadline_risk)) +
          G.summaryRow(t("goals-plan-new-workload", "New workload (hours)"),
            String(row.new_workload_hours == null ? "" : row.new_workload_hours)) +
          G.summaryRow(t("goals-plan-assumptions", "Assumptions"),
            escapeHtml((row.assumptions || []).join("; ") || t("goals-plan-none", "None"))) +
          G.summaryRow(t("goals-plan-requires-approval", "Requires approval"),
            row.requires_approval ? t("goals-plan-yes", "Yes") : t("goals-plan-no", "No")) +
          "</dl>";
        if (status === "proposed" && canEdit) {
          html += '<div class="form-actions">' +
            '<button type="button" class="btn-primary" data-reconcile-accept-proposal="' +
            escapeHtml(String(row.id)) + '">' +
            escapeHtml(t("goals-plan-accept-proposal", "Accept proposal")) + "</button>" +
            '<button type="button" class="btn-secondary" data-reconcile-reject-proposal="' +
            escapeHtml(String(row.id)) + '">' +
            escapeHtml(t("goals-plan-reject-proposal", "Reject proposal")) + "</button></div>";
        }
        html += "</div>";
      });
    }
    html += '<h4>' + escapeHtml(t("goals-plan-accepted-changes", "Accepted changes")) + "</h4>";
    if (!accepted.length) {
      html += '<p class="form-help" data-no-accepted-changes>' +
        escapeHtml(t("goals-plan-no-accepted", "No accepted changes yet.")) + "</p>";
    } else {
      html += '<ul class="growth-plan-detail-list" data-accepted-changes>';
      accepted.forEach(function (row) {
        html += "<li>" + escapeHtml(String(row.title || row.id)) + " — " +
          escapeHtml(String(row.status || "accepted")) + "</li>";
      });
      html += "</ul>";
    }
    return html + "</section>";
  }

  function scenarioHtml(draft, report) {
    const scenario = report.scenario_comparison;
    if (!scenario) return "";
    let html = '<section class="growth-plan-section" data-scenario-comparison><h3>' +
      escapeHtml(t("goals-plan-scenario-comparison", "Scenario comparison")) + "</h3>" +
      '<dl class="growth-plan-summary">' +
      G.summaryRow(t("goals-plan-scenario", "Scenario"), escapeHtml(String(scenario.scenario || ""))) +
      G.summaryRow(t("goals-plan-published-target", "Published target"),
        escapeHtml(String(scenario.published_target || ""))) +
      G.summaryRow(t("goals-plan-revised-target", "Revised target"),
        escapeHtml(String(scenario.revised_target || ""))) +
      G.summaryRow(t("goals-plan-published-delta", "Published delta"),
        escapeHtml(String(scenario.published_delta || ""))) +
      G.summaryRow(t("goals-plan-revised-delta", "Revised delta"),
        escapeHtml(String(scenario.revised_delta || ""))) +
      G.summaryRow(t("goals-plan-scenario-gap", "Gap"), escapeHtml(String(scenario.gap || ""))) +
      G.summaryRow(t("goals-plan-preserved-commitments", "Preserved commitments"),
        escapeHtml((scenario.preserved_commitment_ids || []).join(", ") || t("goals-plan-none", "None"))) +
      G.summaryRow(t("goals-plan-preserved-actuals", "Preserved actuals"),
        escapeHtml(String(scenario.preserved_actuals || ""))) +
      G.summaryRow(t("goals-plan-preserved-work", "Preserved ongoing work"),
        escapeHtml((scenario.preserved_ongoing_work_keys || []).join(", ") || t("goals-plan-none", "None"))) +
      G.summaryRow(t("goals-plan-infeasible", "Infeasible"),
        scenario.infeasible ? t("goals-plan-yes", "Yes") : t("goals-plan-no", "No")) +
      G.summaryRow(t("goals-plan-linked-review", "Linked to next review"),
        escapeHtml(String(scenario.linked_review_key || ""))) +
      "</dl>";
    if ((scenario.unresolved_gaps || []).length) {
      html += html_unresolved(scenario.unresolved_gaps);
    }
    return html + "</section>";
  }

  function html_unresolved(gaps) {
    return '<ul class="growth-plan-detail-list" data-scenario-gaps>' + gaps.map(function (gap) {
      return "<li>" + escapeHtml(String(gap.question || gap.reason || "")) +
        (gap.amount ? " — " + escapeHtml(String(gap.amount)) : "") + "</li>";
    }).join("") + "</ul>";
  }

  function drillDownsHtml(draft, report) {
    const rows = report.drill_downs || [];
    if (!rows.length) return "";
    let html = '<section class="growth-plan-section" data-reconcile-drilldowns><h3>' +
      escapeHtml(t("goals-plan-evidence-drilldowns", "Evidence drill-downs")) + "</h3>" +
      '<div class="growth-plan-list">';
    rows.forEach(function (row) {
      html += '<div class="growth-plan-row">' +
        '<span class="growth-plan-badge">' + escapeHtml(String(row.app || "")) + "</span>" +
        drillLink(row, draft) +
        '<p class="form-help">' + escapeHtml(String(row.detail || "")) + "</p></div>";
    });
    return html + "</div></section>";
  }

  G.reconcileHtml = function (draft) {
    if (G.reconcileDraftId !== draft.draft_id) {
      G.reconcileDraftId = draft.draft_id;
      G.reconcileRequest = null;
      G.reconcileEvents = [];
    }
    const report = draft.reconcile || null;
    const canEdit = !(report && report.restricted_finance_hidden) &&
      (!draft.review || (draft.review.can_edit !== false && !draft.review.restricted_finance));
    let html = '<div class="growth-plan-reconcile" data-reconcile-panel>';
    if (canEdit) html += formHtml(draft, report);
    else html += '<p class="growth-plan-notice">' +
      escapeHtml(t("goals-plan-readonly-reconcile",
        "Read-only role: reconciliation inputs are disabled; report remains visible.")) + "</p>";
    html += '<div id="growth-plan-reconcile-status" class="status-text" role="status" aria-live="polite"></div>';
    if (!report) {
      html += '<p class="form-help" data-no-reconcile-report>' +
        escapeHtml(t("goals-plan-no-reconcile",
          "No reconciliation report yet. Run reconciliation to compare actual revenue with the plan.")) +
        "</p></div>";
      return html;
    }
    html += summaryHtml(draft, report) + componentsHtml(report, draft) +
      blockersHtml(draft, report) + proposalsHtml(report, draft) +
      scenarioHtml(draft, report) + drillDownsHtml(draft, report);
    return html + "</div>";
  };
})(window.__gbGoals = window.__gbGoals || {});
