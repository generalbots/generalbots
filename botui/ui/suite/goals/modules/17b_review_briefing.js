// #4221 — executive weekly briefing rendered from the factual API payload.
// No AI call is needed: changes, stale evidence, decisions due and the
// deterministic recovery proposal are all readable before any action.
(function (app) {
  "use strict";
  const { t, escapeHtml } = app;

  function tr(key, fallback, params) {
    let value = "";
    try { value = typeof t === "function" ? t(key, fallback, params) : ""; } catch (error) { value = ""; }
    const text = value == null ? "" : String(value).trim();
    return text && text !== key ? text : (fallback == null ? "" : String(fallback));
  }

  function when(value) {
    if (!value) return tr("goals-review-no-data", "No data");
    if (typeof app.formatDate === "function") {
      const formatted = app.formatDate(value);
      if (formatted) return formatted;
    }
    return String(value);
  }

  function number(value, unit) {
    if (value === null || value === undefined || value === "") return "—";
    const numeric = Number(value);
    const text = Number.isFinite(numeric) ? String(Math.round(numeric * 100) / 100) : String(value);
    return unit ? text + " " + unit : text;
  }

  function briefingCounts(briefing) {
    const counts = (briefing && briefing.counts) || {};
    return {
      new: Number(counts.new || 0),
      worsened: Number(counts.worsened || 0),
      unresolved: Number(counts.unresolved || 0),
      recovered: Number(counts.recovered || 0),
    };
  }

  function expectation(proposal, item) {
    if (!proposal || !item) return "";
    const unit = item.unit ? " " + item.unit : "";
    const delta = Number(proposal.expected_delta || 0);
    const sign = delta > 0 ? "+" : "";
    return tr("goals-briefing-expectation", "Expected: {current} → {target}{unit} ({sign}{delta})", {
      current: number(item.current),
      target: number(proposal.expected_value),
      unit: unit,
      sign: sign,
      delta: number(delta),
    });
  }

  function changeLabel(change) {
    return {
      new: tr("goals-briefing-change-new", "New"),
      worsened: tr("goals-briefing-change-worsened", "Worsened"),
      unresolved: tr("goals-briefing-change-unresolved", "Unresolved"),
      recovered: tr("goals-briefing-change-recovered", "Recovered"),
    }[change] || tr("goals-briefing-change-unresolved", "Unresolved");
  }

  function actionLabel(action) {
    return {
      review_outcome: tr("goals-review-action-review", "Review outcome"),
      fix_run: tr("goals-review-action-fix", "Fix run"),
      open_task: tr("goals-review-action-task", "Open task"),
      check_in: tr("goals-review-action-check-in", "Check in"),
      review: tr("goals-review-action-open", "Open result"),
    }[action] || action;
  }

  function decisionRows(briefing) {
    const decisions = Array.isArray(briefing.decisions) ? briefing.decisions : [];
    const complete = briefing && briefing.complete !== false && briefing.truncated !== true;
    if (!decisions.length) {
      if (!complete) return "";
      return '<p class="empty-message">' +
        escapeHtml(tr("goals-briefing-no-decisions", "No decisions are due in this review.")) + "</p>";
    }
    return '<ul class="goals-briefing-list" role="list">' + decisions.map((decision) => {
      const id = escapeHtml(decision.key_result_id || "");
      const carried = decision.carried
        ? '<span class="review-chip" data-briefing-carried="true">' +
          escapeHtml(tr("goals-briefing-carried", "Carried from last review")) + "</span>"
        : "";
      const proposal = decision.recovery_proposal || {};
      const proposalText = proposal && proposal.expected_value !== undefined
        ? '<p class="goals-briefing-proposal-text">' + escapeHtml(
          tr("goals-briefing-proposed-action", "Proposed recovery: move {title} toward {target}", {
            title: decision.key_result_title || "",
            target: number(proposal.expected_value, decision.unit),
          })) + "</p>"
        : "";
      return '<li class="goals-briefing-item" data-briefing-decision="' + id + '">' +
        '<strong>' + escapeHtml(decision.key_result_title || "") + "</strong> " +
        '<span class="goals-briefing-meta">' + escapeHtml(decision.objective_title || "") +
        (decision.owner_name ? " · " + escapeHtml(decision.owner_name) : "") + "</span> " +
        carried +
        '<p class="goals-briefing-meta">' + escapeHtml(
          tr("goals-briefing-decision-due", "Decision due: {action}", {
            action: actionLabel(decision.next_action),
          })) + (decision.last_evidence_at
          ? " · " + escapeHtml(tr("goals-briefing-evidence-at", "Evidence {when}", {
            when: when(decision.last_evidence_at),
          })) : "") + "</p>" + proposalText +
        '<div class="review-item-actions">' +
        '<button class="btn-runs" type="button" data-briefing-open="' + id + '">' +
        escapeHtml(tr("goals-review-action-open-result", "Open result")) + "</button>" +
        (decision.run_id ? '<button class="btn-run" type="button" data-briefing-run="' +
          escapeHtml(decision.run_id) + '" data-briefing-key="' + id + '">' +
          escapeHtml(tr("goals-review-open-run", "Open run")) + "</button>" : "") +
        '<button class="btn-run" type="button" data-briefing-propose="' + id + '">' +
        escapeHtml(tr("goals-briefing-propose", "Preview recovery action")) + "</button></div></li>";
    }).join("") + "</ul>";
  }

  function staleRows(briefing) {
    const stale = Array.isArray(briefing.stale_evidence) ? briefing.stale_evidence : [];
    const complete = briefing && briefing.complete !== false && briefing.truncated !== true;
    if (!stale.length) {
      if (!complete) return "";
      return '<p class="empty-message">' +
        escapeHtml(tr("goals-briefing-no-stale", "No stale evidence in this review.")) + "</p>";
    }
    return '<ul class="goals-briefing-list" role="list">' + stale.map((entry) => {
      const id = escapeHtml(entry.key_result_id || "");
      const run = entry.run_id
        ? '<button class="btn-run" type="button" data-briefing-run="' + escapeHtml(entry.run_id) +
          '" data-briefing-key="' + id + '">' + escapeHtml(tr("goals-review-open-run", "Open run")) + "</button>"
        : "";
      return '<li class="goals-briefing-item" data-briefing-stale="' + id + '">' +
        '<strong>' + escapeHtml(entry.key_result_title || "") + "</strong> " +
        '<span class="goals-briefing-meta">' + escapeHtml(entry.owner_name || "") + " · " +
        escapeHtml(tr("goals-briefing-evidence-age", "{days} days since evidence", {
          days: String(entry.evidence_age_days === undefined ? "—" : entry.evidence_age_days),
        })) + " · " + escapeHtml(when(entry.last_evidence_at)) + "</span>" +
        '<div class="review-item-actions">' +
        '<button class="btn-run" type="button" data-briefing-open="' + id + '">' +
        escapeHtml(tr("goals-review-action-open-result", "Open result")) + "</button>" + run + "</div></li>";
    }).join("") + "</ul>";
  }

  function recoveredRows(briefing) {
    const recovered = Array.isArray(briefing.recovered) ? briefing.recovered : [];
    if (!recovered.length) return "";
    return '<h4>' + escapeHtml(tr("goals-briefing-recovered-title", "Recovered since the previous review")) + "</h4>" +
      '<ul class="goals-briefing-list" role="list">' + recovered.map((entry) =>
        '<li class="goals-briefing-item" data-briefing-recovered="' + escapeHtml(entry.key_result_id || "") + '">' +
        "<strong>" + escapeHtml(entry.key_result_title || "") + "</strong> " +
        '<span class="goals-briefing-meta">' + escapeHtml(entry.objective_title || "") +
        (entry.owner_name ? " · " + escapeHtml(entry.owner_name) : "") + " · " +
        escapeHtml(when(entry.resolved_at)) + "</span></li>").join("") + "</ul>";
  }

  function renderReviewBriefing(review) {
    const box = document.getElementById("goals-review-briefing");
    if (!box) return;
    const briefing = review && review.briefing;
    if (!briefing) {
      box.innerHTML = "";
      box.hidden = true;
      return;
    }
    box.hidden = false;
    const counts = briefingCounts(briefing);
    const first = !!briefing.first_review;
    const complete = briefing.complete !== false && briefing.truncated !== true;
    const zeroChange = complete && !first && counts.new === 0 && counts.worsened === 0 &&
      counts.unresolved === 0 && counts.recovered === 0;
    const summary = [
      ["new", tr("goals-briefing-count-new", "New"), counts.new],
      ["worsened", tr("goals-briefing-count-worsened", "Worsened"), counts.worsened],
      ["unresolved", tr("goals-briefing-count-unresolved", "Unresolved"), counts.unresolved],
      ["recovered", tr("goals-briefing-count-recovered", "Recovered"), counts.recovered],
    ].map((row) => '<span class="goals-briefing-count" data-briefing-count="' + row[0] + '">' +
      escapeHtml(row[1]) + ": <strong>" + escapeHtml(String(row[2])) + "</strong></span>").join("");
    const context = [briefing.period, briefing.team].filter(Boolean).join(" · ");
    const note = first
      ? tr("goals-briefing-first", "First review — there is no previous review to compare.")
      : (zeroChange
        ? tr("goals-briefing-no-change", "No change since the previous review.")
        : tr("goals-briefing-summary", "Changes since the previous review and decisions due."));
    box.innerHTML = '<div class="goals-briefing-head"><div>' +
      '<h3 id="goals-review-briefing-title">' + escapeHtml(tr("goals-briefing-title", "Weekly briefing")) + "</h3>" +
      (context ? '<p class="goals-briefing-context">' + escapeHtml(context) + "</p>" : "") +
      "</div></div>" +
      (complete ? "" : '<p class="review-incomplete-message" role="status">' +
        escapeHtml(tr("goals-briefing-partial", "This briefing is partial because the scan limit was reached.")) + "</p>") +
      '<p class="goals-briefing-note" data-briefing-first="' + (first ? "true" : "false") + '">' +
      escapeHtml(note) + "</p>" +
      '<div class="goals-briefing-counts">' + summary + "</div>" +
      "<h4>" + escapeHtml(tr("goals-briefing-decisions-title", "Decisions due")) + "</h4>" +
      decisionRows(briefing) +
      "<h4>" + escapeHtml(tr("goals-briefing-stale-title", "Stale evidence")) + "</h4>" +
      staleRows(briefing) +
      recoveredRows(briefing);
  }

  function findDecision(briefing, keyResultId) {
    const decisions = (briefing && briefing.decisions) || [];
    return decisions.find((entry) => String(entry.key_result_id) === String(keyResultId)) || null;
  }

  function findBriefingItem(briefing, keyResultId) {
    const items = (briefing && (briefing.items || briefing.changes)) || [];
    return items.find((entry) => {
      const item = entry && entry.item ? entry.item : entry;
      return item && String(item.key_result_id) === String(keyResultId);
    }) || null;
  }

  document.addEventListener("click", (event) => {
    const target = event.target;
    if (!target || !target.closest) return;
    const open = target.closest("[data-briefing-open]");
    if (open) {
      event.preventDefault();
      const id = open.getAttribute("data-briefing-open");
      if (typeof app.openReviewResult === "function") app.openReviewResult(id, null);
      return;
    }
    const run = target.closest("[data-briefing-run]");
    if (run) {
      event.preventDefault();
      const keyId = run.getAttribute("data-briefing-key");
      const review = app.reviewState ? app.reviewState() : null;
      const item = review && (review.items || []).find((entry) => entry.key_result_id === keyId);
      if (typeof app.openRunsForKeyResult === "function") {
        app.openRunsForKeyResult(keyId, item ? item.key_result_title : "");
      }
      return;
    }
    const propose = target.closest("[data-briefing-propose]");
    if (propose) {
      event.preventDefault();
      const id = propose.getAttribute("data-briefing-propose");
      const review = app.reviewState ? app.reviewState() : null;
      const briefing = review && review.briefing;
      const decision = findDecision(briefing, id);
      const entry = findBriefingItem(briefing, id);
      const proposal = entry && entry.recovery_proposal ? entry.recovery_proposal : {};
      if (typeof app.requestRecovery === "function") {
        app.requestRecovery(id, proposal, decision, entry);
      } else if (typeof app.openReviewResult === "function") {
        app.openReviewResult(id, null);
      }
    }
  });

  Object.assign(app, {
    renderReviewBriefing,
    briefingCounts,
    briefingExpectation: expectation,
    briefingFindDecision: findDecision,
  });
})(window.__gbGoals = window.__gbGoals || {});
