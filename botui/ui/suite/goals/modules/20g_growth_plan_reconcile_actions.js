// #4300 — reconciliation form submission, scenario runs and proposal decisions.
(function (app) {
  "use strict";

  const { t } = app;
  const G = window.__gbGoalsGrowthPlan = window.__gbGoalsGrowthPlan || {};

  function byId(id) { return document.getElementById(id); }
  function value(id) {
    const node = byId(id);
    return node ? String(node.value || "").trim() : "";
  }
  function checked(id) {
    const node = byId(id);
    return !!(node && node.checked);
  }

  G.collectReconcileForm = function () {
    const req = {};
    const actual = value("reconcile-actual");
    if (actual) req.actual = actual;
    const prior = value("reconcile-prior");
    if (prior) req.previous_actual = prior;
    const target = value("reconcile-target");
    if (target) req.target = target;
    const baseline = value("reconcile-baseline");
    if (baseline) req.baseline = baseline;
    const source = value("reconcile-source-as-of");
    if (source) req.source_as_of = source;
    const stale = value("reconcile-stale-hours");
    if (stale) req.stale_after_hours = Number(stale);
    const elapsed = value("reconcile-elapsed");
    if (elapsed) req.elapsed_fraction = elapsed;
    req.partial_period = checked("reconcile-partial");
    const scenario = value("reconcile-scenario");
    if (scenario) req.scenario = scenario;
    const published = value("reconcile-published-target");
    if (published) req.published_target = published;
    const revised = value("reconcile-revised-target");
    if (revised) req.revised_target = revised;
    const label = value("reconcile-phase-label");
    const phaseTarget = value("reconcile-phase-target");
    if (label && phaseTarget) {
      req.phased_plan = [{
        label: label,
        expected_target: phaseTarget,
        elapsed_fraction: value("reconcile-phase-fraction") || null,
      }];
    }
    req.events = Array.isArray(G.reconcileEvents) ? G.reconcileEvents.slice() : [];
    G.reconcileRequest = req;
    return req;
  };

  function reportRequest(draft, report) {
    const req = G.reconcileRequest ? Object.assign({}, G.reconcileRequest) : {};
    if (req.actual == null && report.actual_revenue != null) req.actual = report.actual_revenue;
    if (req.previous_actual == null && report.comparable_prior_period != null) {
      req.previous_actual = report.comparable_prior_period;
    }
    if (req.target == null && report.annual_target != null) req.target = report.annual_target;
    if (req.baseline == null && draft.revenue && draft.revenue.baseline) {
      req.baseline = draft.revenue.baseline.amount;
    }
    if (!req.events) req.events = [];
    if (report.scenario_comparison) {
      req.scenario = report.scenario_comparison.scenario || req.scenario || "without_new_hires";
      req.published_target = req.published_target || report.scenario_comparison.published_target;
      req.revised_target = req.revised_target || report.scenario_comparison.revised_target;
    }
    return req;
  }

  function setStatus(message) {
    const node = byId("growth-plan-reconcile-status");
    if (node) node.textContent = message || "";
    if (G.status) G.status(message || "");
  }

  G.runReconcile = async function (override) {
    if (!G.currentDraft || !G.currentDraft.draft_id) return null;
    if (!override && value("reconcile-actual") !== "") G.collectReconcileForm();
    const payload = Object.assign({}, G.collectReconcileForm(), override || {});
    if (override && override.scenario === "without_new_hires") {
      payload.published_target = payload.published_target || value("reconcile-published-target");
      payload.revised_target = payload.revised_target || value("reconcile-revised-target");
    }
    G.reconcileRequest = payload;
    setStatus(t("goals-plan-reconciling", "Reconciling revenue…"));
    try {
      const response = await fetch(
        "/api/goals/growth-plan/" + encodeURIComponent(G.currentDraft.draft_id) + "/reconcile",
        {
          method: "POST",
          headers: G.headers(),
          credentials: "same-origin",
          body: JSON.stringify(payload),
        }
      );
      if (!response.ok) {
        setStatus(G.errorMessage(await G.readError(response)));
        return null;
      }
      const report = await response.json();
      G.currentDraft.reconcile = report;
      if (G.activeTab) G.activeTab = "reconcile";
      G.renderDraft(G.currentDraft);
      setStatus(t("goals-plan-reconciled", "Reconciliation updated."));
      return report;
    } catch (error) {
      setStatus(G.errorMessage(null));
      return null;
    }
  };

  G.decideReconcileProposal = async function (proposalId, decision) {
    const draft = G.currentDraft;
    const report = draft && draft.reconcile;
    if (!report) return;
    const req = reportRequest(draft, report);
    req.corrective_proposals = (report.corrective_proposals || []).map(function (proposal) {
      const next = Object.assign({}, proposal);
      if (String(proposal.id) === String(proposalId)) next.status = decision;
      return next;
    });
    G.reconcileRequest = req;
    const response = await fetch(
      "/api/goals/growth-plan/" + encodeURIComponent(draft.draft_id) + "/reconcile",
      {
        method: "POST",
        headers: G.headers(),
        credentials: "same-origin",
        body: JSON.stringify(req),
      }
    );
    if (!response.ok) {
      setStatus(G.errorMessage(await G.readError(response)));
      return;
    }
    G.currentDraft.reconcile = await response.json();
    if (G.activeTab) G.activeTab = "reconcile";
    G.renderDraft(G.currentDraft);
    setStatus(t("goals-plan-proposal-updated", "Corrective proposal decision recorded."));
  };

  G.addReconcileEvent = function () {
    const id = value("reconcile-event-id");
    const amount = value("reconcile-event-amount");
    if (!id || !amount) {
      setStatus(t("goals-plan-event-required", "Enter an event ID and amount."));
      return;
    }
    if (!Array.isArray(G.reconcileEvents)) G.reconcileEvents = [];
    G.reconcileEvents.push({
      id: id,
      kind: value("reconcile-event-kind") || "credit_note",
      amount: amount,
    });
    if (value("reconcile-actual")) G.collectReconcileForm();
    G.reconcileRequest = Object.assign({}, G.reconcileRequest || {}, { events: G.reconcileEvents.slice() });
    const eventId = byId("reconcile-event-id");
    const eventAmount = byId("reconcile-event-amount");
    if (eventId) eventId.value = "";
    if (eventAmount) eventAmount.value = "";
    G.renderDraft(G.currentDraft);
    setStatus(t("goals-plan-event-added", "Revenue event added to the next reconciliation."));
  };

  G.bindReconcileEvents = function (root) {
    if (!root) return;
    const run = root.querySelector("[data-reconcile-run]");
    if (run) run.addEventListener("click", function () {
      G.reconcileEvents = Array.isArray(G.reconcileEvents) ? G.reconcileEvents : [];
      G.runReconcile();
    });
    const add = root.querySelector("[data-reconcile-add-event]");
    if (add) add.addEventListener("click", G.addReconcileEvent);
    const noHires = root.querySelector("[data-reconcile-scenario-no-hires]");
    if (noHires) noHires.addEventListener("click", function () {
      const select = byId("reconcile-scenario");
      if (select) select.value = "without_new_hires";
      G.reconcileEvents = Array.isArray(G.reconcileEvents) ? G.reconcileEvents : [];
      const req = G.collectReconcileForm();
      req.scenario = "without_new_hires";
      G.runReconcile(req);
    });
    root.querySelectorAll("[data-reconcile-accept-proposal]").forEach(function (button) {
      button.addEventListener("click", function () {
        G.decideReconcileProposal(button.getAttribute("data-reconcile-accept-proposal"), "accepted");
      });
    });
    root.querySelectorAll("[data-reconcile-reject-proposal]").forEach(function (button) {
      button.addEventListener("click", function () {
        G.decideReconcileProposal(button.getAttribute("data-reconcile-reject-proposal"), "rejected");
      });
    });
  };
})(window.__gbGoals = window.__gbGoals || {});
