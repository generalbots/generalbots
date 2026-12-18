// #4222 — HTML builders of the review-detail and follow-up modal.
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
  function num(value, unit) {
    if (value === null || value === undefined || value === "") return "—";
    const numeric = Number(value);
    const text = Number.isFinite(numeric) ? String(Math.round(numeric * 100) / 100) : String(value);
    return unit ? text + " " + unit : text;
  }
  function fact(label, value) {
    return "<div><dt>" + escapeHtml(label) + "</dt><dd>" + value + "</dd></div>";
  }

  function evidenceHtml(context) {
    const entries = context.evidence || [];
    if (!entries.length) {
      return '<p class="empty-message">' + escapeHtml(tr("goals-outcome-no-evidence", "This run has not recorded a checkpoint yet.")) + "</p>";
    }
    return '<ul class="goals-outcome-evidence" role="list">' + entries.map((entry) =>
      '<li class="outcome-evidence-item" data-evidence-id="' + escapeHtml(entry.id || "") + '">' +
      '<span class="outcome-evidence-when">' + escapeHtml(when(entry.created_at)) + "</span> " +
      '<span class="outcome-evidence-value">' + escapeHtml(num(entry.value)) + "</span> " +
      '<span class="outcome-evidence-outcome">' + escapeHtml(entry.source || "") + "</span></li>").join("") + "</ul>";
  }

  function approvalsHtml(context) {
    const approvals = context.approvals || [];
    if (!approvals.length) return "";
    return "<h4>" + escapeHtml(tr("goals-followup-approvals", "Actual approvals waiting")) + "</h4>" +
      '<ul class="goals-followup-list" role="list">' + approvals.map((entry) =>
        '<li class="goals-followup-row" data-approval-run="' + escapeHtml(entry.run_id || "") + '">' +
        '<span>' + escapeHtml(tr("goals-outcome-proposal", "Waiting for review")) + ": " +
        escapeHtml(num(entry.value)) + " · " + escapeHtml(when(entry.measured_at)) + "</span> " +
        (entry.run_id ? '<button class="btn-run" type="button" data-followup-run="' +
          escapeHtml(entry.run_id) + '" data-followup-key="' + escapeHtml(context.key_result.id) + '">' +
          escapeHtml(tr("goals-review-open-run", "Open run")) + "</button>" : "") + "</li>").join("") + "</ul>";
  }

  function tasksHtml(context) {
    const open = context.work_in_progress || context.existing_tasks || [];
    const all = open.concat(Array.isArray(context.followups) ? context.followups : []);
    const seen = {};
    const tasks = all.filter((task) => {
      const id = task && task.id;
      if (!id) return true;
      if (seen[id]) return false;
      seen[id] = true;
      return true;
    });
    if (!tasks.length) {
      return '<p class="empty-message">' + escapeHtml(tr("goals-followup-no-tasks", "No existing tasks for this result.")) + "</p>";
    }
    return '<ul class="goals-followup-list" role="list">' + tasks.map((task) => {
      const flags = [];
      if (task.overdue) flags.push(tr("goals-followup-overdue", "Overdue"));
      if (task.blocked) flags.push(tr("goals-followup-blocked", "Blocked"));
      if (task.is_followup) flags.push(tr("goals-followup-tag", "Recovery follow-up"));
      const verification = task.verification || null;
      const openTask = !["done", "completed", "cancelled"].includes(String(task.status || "").toLowerCase());
      return '<li class="goals-followup-row" data-followup-task="' + escapeHtml(task.id || "") +
        '" data-followup-status="' + escapeHtml(task.status || "") + '">' +
        '<a class="goals-outcome-task" href="/tasks?task_id=' + encodeURIComponent(task.id || "") +
        '" data-task-id="' + escapeHtml(task.id || "") + '">' + escapeHtml(task.title || "") + "</a> " +
        '<span class="outcome-chip">' + escapeHtml(task.status || "") + "</span> " +
        '<span class="goals-briefing-meta">' + escapeHtml(task.assignee_name || tr("goals-unassigned", "Unassigned")) +
        ((task.due_date_only || task.due_date)
          ? " · " + escapeHtml(when(task.due_date_only || task.due_date)) : "") + "</span> " +
        flags.map((flag) => '<span class="review-chip" data-followup-flag="' + escapeHtml(flag) + '">' +
          escapeHtml(flag) + "</span>").join(" ") +
        (verification ? '<p class="goals-followup-verification" data-verification-status="' +
          escapeHtml(verification.status || "") + '">' +
          escapeHtml(app.followupVerificationLabel
            ? app.followupVerificationLabel(verification) : (verification.status || "")) + "</p>" : "") +
        (task.is_followup && context.can_manage && openTask
          ? '<button class="btn-run" type="button" data-followup-reassign="' + escapeHtml(task.id || "") + '">' +
            escapeHtml(tr("goals-followup-reassign", "Reassign")) + "</button>" : "") +
        "</li>";
    }).join("") + "</ul>";
  }

  function assigneesOptions(context, selectedId) {
    return (context.assignees || []).map((entry) =>
      '<option value="' + escapeHtml(entry.id) + '"' +
      (String(entry.id) === String(selectedId) ? " selected" : "") + ">" +
      escapeHtml(entry.name || entry.id) + "</option>").join("");
  }

  function assignFormHtml(context, proposal) {
    if (!context.can_manage) {
      return '<p class="empty-message">' + escapeHtml(tr(
        "goals-followup-readonly",
        "Read-only — only an owner, unit lead or admin can assign or reassign a recovery task.",
      )) + "</p>";
    }
    const kr = context.key_result || {};
    const defaultAction = (proposal && (proposal.action || proposal.title)) ||
      tr("goals-followup-propose-action", "Recover {title}", { title: kr.title || "" });
    const expected = proposal && proposal.expected_value !== undefined
      ? proposal.expected_value : kr.target;
    const defaultChange = proposal && proposal.expected_change
      ? proposal.expected_change : "";
    const assignee = (context.assignees || [])[0] || {};
    return '<div class="goals-followup-assign" data-followup-form="assign">' +
      '<h4>' + escapeHtml(tr("goals-followup-assign-title", "Assign follow-up")) + "</h4>" +
      '<label class="outcome-field">' + escapeHtml(tr("goals-followup-proposed-action", "Proposed action")) +
      '<input type="text" name="followup_action" maxlength="200" value="' + escapeHtml(defaultAction) + '" /></label>' +
      '<label class="outcome-field">' + escapeHtml(tr("goals-followup-assignee", "Assignee")) +
      '<select name="followup_assignee">' + assigneesOptions(context, assignee.id) + "</select></label>" +
      '<label class="outcome-field">' + escapeHtml(tr("goals-followup-due-date", "Due date")) +
      '<input type="date" name="followup_due_date" value="" /></label>' +
      '<label class="outcome-field">' + escapeHtml(tr("goals-followup-expected-value", "Expected measurable value")) +
      '<input type="number" step="any" name="followup_expected" value="' + escapeHtml(String(expected == null ? "" : expected)) + '" /></label>' +
      '<label class="outcome-field">' + escapeHtml(tr("goals-followup-expected-change", "Expected measurable change")) +
      '<input type="text" name="followup_change" maxlength="200" value="' + escapeHtml(defaultChange) + '" /></label>' +
      '<label class="outcome-field">' + escapeHtml(tr("goals-followup-evidence-note", "Supporting evidence")) +
      '<textarea name="followup_evidence" rows="2" maxlength="600"></textarea></label>' +
      '<p class="goals-briefing-meta">' + escapeHtml(tr(
        "goals-followup-preview-hint",
        "Preview the assignment first. Nothing is created until you confirm.",
      )) + "</p>" +
      '<div class="review-item-actions">' +
      '<button class="btn-runs" type="button" data-followup-preview="1">' +
      escapeHtml(tr("goals-followup-preview", "Preview assignment")) + "</button>" +
      '<button class="btn-run" type="button" data-followup-checkin="' + escapeHtml(kr.id || "") + '">' +
      escapeHtml(tr("goals-review-action-check-in", "Check in")) + "</button>" +
      '<button class="btn-run" type="button" data-followup-close="1">' +
      escapeHtml(tr("action-close", "Close")) + "</button></div></div>";
  }

  function previewHtml(previewData) {
    const summary = previewData.summary;
    const payload = previewData.payload;
    const assigneeName = summary.assignee ? summary.assignee.name : (payload.assignee_id || "");
    return '<div class="goals-outcome-proposal goals-followup-preview" data-followup-preview-panel="1" ' +
      'data-followup-idempotency="' + escapeHtml(payload.idempotency_key) + '">' +
      '<p class="outcome-proposal-title">' + escapeHtml(tr("goals-followup-preview-title", "Preview before assigning")) + "</p>" +
      '<dl class="review-facts">' +
      fact(tr("goals-followup-proposed-action", "Proposed action"), escapeHtml(summary.title)) +
      fact(tr("goals-followup-assignee", "Assignee"), escapeHtml(assigneeName)) +
      fact(tr("goals-followup-due-date", "Due date"), escapeHtml(summary.due_date ? when(summary.due_date) : "—")) +
      fact(tr("goals-followup-expected-value", "Expected measurable value"), escapeHtml(num(summary.expected_value))) +
      fact(tr("goals-followup-expected-change", "Expected measurable change"), escapeHtml(summary.expected_change)) +
      fact(tr("goals-followup-supporting-evidence", "Supporting evidence"),
        escapeHtml(when(summary.supporting_evidence.last_evidence_at) + " · " +
          num(summary.supporting_evidence.current) + " → " + num(summary.expected_value))) +
      "</dl>" +
      '<p class="goals-briefing-meta">' + escapeHtml(tr(
        "goals-followup-confirm-hint",
        "Confirm to create exactly one task. A retry reuses the same idempotency key.",
      )) + "</p>" +
      '<div class="review-item-actions">' +
      '<button class="btn-runs" type="button" data-followup-confirm="1">' +
      escapeHtml(tr("goals-followup-confirm", "Confirm assignment")) + "</button>" +
      '<button class="btn-run" type="button" data-followup-edit="1">' +
      escapeHtml(tr("goals-followup-edit", "Edit")) + "</button></div></div>";
  }

  function reassignFormHtml(context, taskId) {
    const kr = context.key_result || {};
    return '<div class="goals-outcome-proposal" data-followup-form="reassign" data-followup-task="' +
      escapeHtml(taskId) + '">' +
      '<p class="outcome-proposal-title">' + escapeHtml(tr("goals-followup-reassign-title", "Reassign follow-up")) + "</p>" +
      '<label class="outcome-field">' + escapeHtml(tr("goals-followup-assignee", "Assignee")) +
      '<select name="reassign_assignee">' + assigneesOptions(context, "") + "</select></label>" +
      '<label class="outcome-field">' + escapeHtml(tr("goals-followup-reassign-reason", "Reason for reassignment")) +
      '<input type="text" name="reassign_reason" maxlength="300" /></label>' +
      '<p class="goals-briefing-meta">' + escapeHtml(tr("goals-followup-reassign-hint",
        "The reassignment is recorded in the audit trail for {title}.", { title: kr.title || "" })) + "</p>" +
      '<div class="review-item-actions">' +
      '<button class="btn-runs" type="button" data-followup-reassign-confirm="1">' +
      escapeHtml(tr("goals-followup-confirm-reassign", "Confirm reassignment")) + "</button>" +
      '<button class="btn-run" type="button" data-followup-back="1">' +
      escapeHtml(tr("action-cancel", "Cancel")) + "</button></div></div>";
  }

  Object.assign(app, {
    followupView: {
      fact, evidenceHtml, approvalsHtml, tasksHtml, assigneesOptions,
      assignFormHtml, previewHtml, reassignFormHtml,
    },
  });
})(window.__gbGoals = window.__gbGoals || {});
