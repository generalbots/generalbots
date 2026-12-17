// #4270 — weekly review section for missed or blocked milestone gates.
(function (app) {
  "use strict";

  function tr(key, fallback, params) {
    let value = "";
    try {
      value = typeof app.t === "function" ? app.t(key, fallback, params) : "";
    } catch (error) {
      value = "";
    }
    const text = value == null ? "" : String(value).trim();
    const base = text && text !== key ? text : (fallback == null ? "" : String(fallback));
    return base.replace(/\{(\w+)\}/g, function (match, name) {
      return params && params[name] != null ? String(params[name]) : match;
    });
  }

  function esc(value) {
    return typeof app.escapeHtml === "function"
      ? app.escapeHtml(value == null ? "" : value)
      : String(value == null ? "" : value);
  }

  function stateLabel(state) {
    return {
      scheduled: tr("goals-milestone-state-scheduled", "Scheduled"),
      work_complete: tr("goals-milestone-state-work-complete", "Work complete"),
      awaiting_acceptance: tr("goals-milestone-state-awaiting-acceptance", "Awaiting acceptance"),
      accepted: tr("goals-milestone-state-accepted", "Accepted"),
      rejected: tr("goals-milestone-state-rejected", "Rejected"),
      reopened: tr("goals-milestone-state-reopened", "Reopened"),
      blocked: tr("goals-milestone-state-blocked", "Blocked"),
      milestone_deleted: tr("goals-milestone-state-deleted", "Milestone deleted"),
      project_inaccessible: tr("goals-milestone-state-inaccessible", "Project inaccessible"),
      missing_evidence: tr("goals-milestone-state-missing-evidence", "Evidence missing"),
      stale_evidence: tr("goals-milestone-state-stale-evidence", "Evidence stale")
    }[state] || String(state || "");
  }

  function reasonLabel(reason) {
    return {
      missed_gate: tr("goals-milestone-reason-missed", "Missed gate"),
      blocked_gate: tr("goals-milestone-reason-blocked", "Blocked gate"),
      project_inaccessible: tr("goals-milestone-reason-project-inaccessible", "Project inaccessible"),
      milestone_deleted: tr("goals-milestone-reason-milestone-deleted", "Milestone deleted"),
      missing_evidence: tr("goals-milestone-reason-missing-evidence", "Evidence missing"),
      stale_evidence: tr("goals-milestone-reason-stale-evidence", "Evidence stale")
    }[reason] || String(reason || "");
  }

  function gateHtml(gate) {
    const reasons = (gate.review_reasons || []).map(function (reason) {
      return '<span class="review-chip" data-milestone-reason="' + esc(reason) + '">' +
        esc(reasonLabel(reason)) + "</span>";
    }).join("");
    const predecessor = gate.driving_predecessor
      ? '<p>' + esc(tr("goals-milestone-driving-predecessor", "Driving predecessor")) + ": " +
        esc(gate.driving_predecessor.name || gate.driving_predecessor.id) +
        (gate.driving_predecessor.reason ? " · " + esc(gate.driving_predecessor.reason) : "") + "</p>"
      : "";
    const evidence = gate.review_state
      ? '<p>' + esc(tr("goals-milestone-signoff", "Sign-off evidence")) + ": " +
        esc(gate.evidence_ref || "—") + " · " + esc(stateLabel(gate.review_state)) + "</p>"
      : (gate.evidence_ref
        ? '<p>' + esc(tr("goals-milestone-signoff", "Sign-off evidence")) + ": " +
          esc(gate.evidence_ref) + "</p>"
        : "");
    return '<article class="milestone-review-gate" data-milestone-gate="' + esc(gate.key_result_id) + '">' +
      '<h4>' + esc(gate.key_result_title) + " · " +
      esc(gate.milestone_name || tr("goals-milestone-title", "Acceptance milestones")) + "</h4>" +
      '<div class="review-chips">' + reasons + "</div>" +
      "<p>" + esc(gate.objective_title) + " · " + esc(gate.project_name || "") +
      " · " + esc(tr("goals-milestone-project-revision", "Project revision {revision}", { revision: gate.project_revision == null ? "—" : gate.project_revision })) +
      " · " + esc(stateLabel(gate.state)) + "</p>" +
      "<p>" + esc(tr("goals-milestone-numerator", "Accepted")) + " " + esc(gate.numerator) + " / " + esc(gate.denominator) + "</p>" +
      predecessor + evidence +
      '<button type="button" class="btn-run" data-milestone-review-open="' + esc(gate.key_result_id) +
      '" data-milestone-objective="' + esc(gate.objective_id) + '">' +
      esc(tr("goals-review-action-open-result", "Open result")) + "</button></article>";
  }

  function renderGates() {
    const host = document.getElementById("goals-review-list");
    if (!host || !host.parentNode) return;
    let section = document.getElementById("goals-review-milestone-gates");
    if (!section) {
      section = document.createElement("section");
      section.id = "goals-review-milestone-gates";
      section.className = "milestone-review-gates";
      section.hidden = true;
      section.setAttribute("role", "region");
      section.setAttribute("aria-labelledby", "goals-review-milestone-gates-title");
      host.parentNode.insertBefore(section, host);
    }
    const review = typeof app.reviewState === "function" ? app.reviewState() : null;
    const briefing = review && review.briefing ? review.briefing : {};
    const gates = Array.isArray(briefing.milestone_gates) ? briefing.milestone_gates : [];
    if (!gates.length) {
      section.hidden = true;
      section.innerHTML = "";
      return;
    }
    section.hidden = false;
    section.innerHTML = '<h3 id="goals-review-milestone-gates-title">' +
      esc(tr("goals-milestone-review-title", "Milestone gates needing review")) + "</h3>" +
      gates.map(gateHtml).join("");
  }

  document.addEventListener("click", function (event) {
    const trigger = event.target.closest && event.target.closest("[data-milestone-review-open]");
    if (!trigger) return;
    const keyResultId = trigger.getAttribute("data-milestone-review-open");
    const objectiveId = trigger.getAttribute("data-milestone-objective");
    if (objectiveId && app.state && Array.isArray(app.state.objectives)) {
      const objective = app.state.objectives.find(function (row) { return row.id === objectiveId; });
      if (objective && typeof app.selectObjective === "function") app.selectObjective(objective.id);
    }
    if (typeof app.openMilestoneLinks === "function") app.openMilestoneLinks(keyResultId);
  });

  function observeHost(host) {
    if (!host || host.__gbMilestoneObserved) return;
    host.__gbMilestoneObserved = true;
    const observer = new MutationObserver(renderGates);
    observer.observe(host, { childList: true, subtree: true });
  }

  function watch() {
    const host = document.getElementById("goals-review-list");
    if (!host) return;
    observeHost(host);
    renderGates();
  }

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", watch);
  } else {
    watch();
  }
  document.addEventListener("goals:autotask-updated", renderGates);
})(window.__gbGoals = window.__gbGoals || {});
