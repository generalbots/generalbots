"use strict";
/* #4291 — render helpers for the Project planning review screen. */
(function (window) {
  function t(key, fallback, params) {
    var text = typeof window.gbT === "function" ? window.gbT(key, fallback, params) : fallback;
    if (text == null || text === "") text = fallback;
    return String(text).replace(/\{(\w+)\}/g, function (match, name) {
      return params && params[name] != null ? String(params[name]) : match;
    });
  }

  function esc(value) {
    return String(value == null ? "" : value)
      .replace(/&/g, "&amp;")
      .replace(/</g, "&lt;")
      .replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;")
      .replace(/'/g, "&#39;");
  }

  function date(value) {
    return value ? String(value).slice(0, 10) : "—";
  }

  function hours(value) {
    var number = Number(value);
    return isFinite(number) ? String(Math.round(number * 100) / 100) : "—";
  }

  function money(value, currency) {
    var number = Number(value);
    if (!isFinite(number)) return "—";
    return (currency ? currency + " " : "") + number.toFixed(2);
  }

  function scheduleEntry(draft, taskId) {
    var entries = draft && draft.schedule && Array.isArray(draft.schedule.tasks)
      ? draft.schedule.tasks : [];
    for (var i = 0; i < entries.length; i += 1) {
      if (String(entries[i].task_id) === String(taskId)) return entries[i];
    }
    return null;
  }

  function memberName(draft, resourceId) {
    var members = draft && draft.roster && Array.isArray(draft.roster.members)
      ? draft.roster.members : [];
    for (var i = 0; i < members.length; i += 1) {
      if (String(members[i].id) === String(resourceId)) return members[i].name || String(resourceId);
    }
    return String(resourceId || "");
  }

  function taskErrors(draft, task) {
    var errors = draft && draft.validation && Array.isArray(draft.validation.errors)
      ? draft.validation.errors : [];
    return errors.filter(function (error) {
      return error.task_id != null ? String(error.task_id) === String(task.id) : false;
    });
  }

  function rowNumber(draft, index) {
    return index + 1;
  }

  function renderHeader(draft, state) {
    var meta = draft
      ? '<span class="planning-meta">' + esc(t("project-planning-draft-meta", "Draft revision {revision} · {status}", {
          revision: draft.revision,
          status: draft.status
        })) + "</span>"
      : "";
    return '<header class="planning-review-head">' +
      '<div><h2>' + esc(t("project-planning-title", "Plan review")) + "</h2>" + meta + "</div>" +
      '<div class="planning-review-actions">' +
      (draft ? '<button type="button" class="btn-secondary" data-planning-cancel>' + esc(t("project-planning-cancel", "Cancel draft")) + "</button>" : "") +
      '<button type="button" class="btn-secondary" data-planning-close>' + esc(t("action-close", "Close")) + "</button>" +
      "</div></header>" +
      '<p class="planning-status" role="status" aria-live="polite" data-tone="' + esc(state.tone || "info") + '">' +
      esc(state.statusMessage || "") + "</p>";
  }

  function renderScope(draft) {
    var assumptions = Array.isArray(draft.assumptions) ? draft.assumptions : [];
    var schedule = draft.schedule || {};
    var cost = schedule.cost || {};
    var efforts = Array.isArray(schedule.effort_by_discipline) ? schedule.effort_by_discipline : [];
    var effortText = efforts.length
      ? efforts.map(function (row) { return esc(row.discipline) + ": " + hours(row.hours) + "h"; }).join(" · ")
      : "—";
    var missing = Array.isArray(draft.missing_questions) ? draft.missing_questions : [];
    var errors = draft.validation && Array.isArray(draft.validation.errors) ? draft.validation.errors : [];
    var missingHtml = missing.map(function (question) {
      return "<li>" + esc(question.question || "") + "</li>";
    }).join("") + errors.map(function (error) {
      return '<li data-planning-conflict-row="' + esc(error.task_id || "draft") + '">' + esc(error.code) + ": " + esc(error.message) + "</li>";
    }).join("");
    return '<section class="planning-section"><h3>' + esc(t("project-planning-scope", "Scope")) + "</h3>" +
      '<p class="planning-scope">' + esc(draft.brief || draft.name || "") + "</p>" +
      '<h4>' + esc(t("project-planning-assumptions", "Assumptions")) + "</h4>" +
      (assumptions.length
        ? '<ul class="planning-list">' + assumptions.map(function (item) { return "<li>" + esc(item) + "</li>"; }).join("") + "</ul>"
        : '<p class="planning-empty">' + esc(t("project-planning-no-assumptions", "No assumptions recorded.")) + "</p>") +
      '<div class="planning-grid">' +
      '<div><h4>' + esc(t("project-planning-estimate-work", "Estimated work")) + "</h4><p>" + effortText + "</p></div>" +
      '<div><h4>' + esc(t("project-planning-estimate-cost", "Estimated cost")) + "</h4><p>" +
      esc(money(cost.known_cost, cost.currency || draft.inputs && draft.inputs.currency)) + "</p>" +
      (cost.partial ? '<p class="planning-warning">' + esc(t("project-planning-cost-detail",
        "Partial: {unrated}h unrated, {unstaffed}h unstaffed", {
          unrated: hours(cost.unrated_hours), unstaffed: hours(cost.unstaffed_hours)
        })) + "</p>" : "") + "</div>" +
      '<div><h4>' + esc(t("project-planning-dates", "Dates")) + "</h4><p>" +
      esc(t("project-planning-dates-value", "{start} → {finish} (target {target})", {
        start: date(schedule.project_start), finish: date(schedule.project_finish),
        target: date(schedule.target_finish)
      })) + "</p>" +
      (schedule.target_finish ? '<p class="planning-warning">' + esc(t("project-planning-shortfall",
        "Shortfall: {days} working day(s)", { days: schedule.shortfall_working_days })) + "</p>" : "") + "</div>" +
      '<div><h4>' + esc(t("project-planning-critical-path", "Critical path")) + "</h4><p>" +
      esc((Array.isArray(schedule.critical_path) ? schedule.critical_path : []).map(function (id) {
        var task = (draft.tasks || []).filter(function (item) { return String(item.id) === String(id); })[0];
        return task ? task.name : String(id);
      }).join(" → ") || "—") + "</p></div>" +
      '<div><h4>' + esc(t("project-planning-milestones", "Dated milestones")) + "</h4><ul class=\"planning-list\">" +
      (draft.tasks || []).filter(function (task) {
        return task.kind === "milestone" || task.is_approval_gate;
      }).map(function (task) {
        var entry = scheduleEntry(draft, task.id);
        return "<li>" + esc(task.name) + " — " + esc(date(entry ? entry.early_finish : task.start_constraint)) + "</li>";
      }).join("") + "</ul></div>" +
      '<div><h4>' + esc(t("project-planning-unfilled", "Unfilled roles")) + "</h4><ul class=\"planning-list\">" +
      ((draft.allocations && draft.allocations.unfilled) || []).map(function (item) {
        return "<li>" + esc(item.role_or_skill) + " — " + hours(item.hours) + "h (" + esc(item.reason) + ")</li>";
      }).join("") + "</ul></div>" +
      '<div><h4>' + esc(t("project-planning-overloads", "Overloads")) + "</h4>" +
      (Number(schedule.resource_overload_hours || 0) > 0.001
        ? '<p class="planning-warning">' + hours(schedule.resource_overload_hours) + "h</p>"
        : '<p class="planning-empty">' + esc(t("project-planning-no-overloads", "No capacity overloads.")) + "</p>") + "</div>" +
      "</div>" +
      '<h4>' + esc(t("project-planning-missing", "Missing evidence and invalid inputs")) + "</h4>" +
      (missingHtml ? '<ul class="planning-list planning-errors">' + missingHtml + "</ul>" : '<p class="planning-empty">—</p>') +
      '<div class="planning-export"><h4>' + esc(t("project-planning-export", "Export capabilities")) + "</h4>" +
      '<p>' + esc(t("project-planning-xml-label", "Project XML (.xml): {state}", {
        state: draft.export_capabilities && draft.export_capabilities.xml
          ? t("project-planning-supported", "supported") : t("project-planning-unsupported", "unsupported")
      })) + "</p>" +
      '<p>' + esc(t("project-planning-mpp-label", "Native MPP: {state}", {
        state: draft.export_capabilities && draft.export_capabilities.mpp
          ? t("project-planning-supported", "supported") : t("project-planning-unsupported", "unsupported")
      })) + "</p>" +
      '<p class="planning-hint">' + esc((draft.export_capabilities && draft.export_capabilities.mpp_label) || "") + "</p></div>" +
      "</section>";
  }

  function renderComparison(draft, state) {
    var comparison = draft.comparison || (state.preview && state.preview.comparison) || null;
    if (!comparison) return "";
    return '<section class="planning-section"><h3>' + esc(t("project-planning-change-summary", "Change summary")) + "</h3>" +
      '<p>' + esc(t("project-planning-before-after", "Before {beforeFinish} / {beforeCost} → after {afterFinish} / {afterCost}", {
        beforeFinish: date(comparison.before_finish), beforeCost: money(comparison.before_cost, draft.inputs && draft.inputs.currency),
        afterFinish: date(comparison.after_finish), afterCost: money(comparison.after_cost, draft.inputs && draft.inputs.currency)
      })) + "</p>" +
      '<p>' + esc(t("project-planning-change-counts", "+{added} added · -{removed} removed · ~{changed} changed", {
        added: comparison.added_tasks, removed: comparison.removed_tasks, changed: comparison.changed_tasks
      })) + "</p>" +
      (comparison.summary ? '<p class="planning-hint">' + esc(comparison.summary) + "</p>" : "") + "</section>";
  }

  function taskRow(draft, task, index, state) {
    var entry = scheduleEntry(draft, task.id) || {};
    var assignments = ((draft.allocations && draft.allocations.assignments) || []).filter(function (assignment) {
      return String(assignment.task_id) === String(task.id);
    }).map(function (assignment) { return memberName(draft, assignment.resource_id); });
    var errors = taskErrors(draft, task);
    var errorHtml = errors.map(function (error) {
      return '<div class="planning-row-error" role="alert">' + esc(t("project-planning-row-error", "Row {row}: {message}", {
        row: rowNumber(draft, index), message: error.message
      })) + "</div>";
    }).join("");
    var selectable = task.kind === "summary";
    var isMilestone = task.kind === "milestone" || task.is_approval_gate;
    return '<tr data-planning-task-row="' + esc(task.id) + '" data-has-error="' + (errors.length ? "true" : "false") + '">' +
      '<td>' + (selectable ? '<input type="checkbox" data-planning-package="' + esc(task.id) + '"' +
        (state.selectedPackages[task.id] ? " checked" : "") + ' aria-label="' + esc(task.wbs) + '">' : "") + "</td>" +
      '<td>' + esc(task.wbs) + (isMilestone ? ' <span class="planning-mark">◆</span>' : "") +
      (entry.is_critical ? ' <span class="planning-mark planning-critical">!</span>' : "") + "</td>" +
      '<td><input class="planning-cell" data-planning-edit="name" data-task-id="' + esc(task.id) + '" type="text" value="' + esc(task.name) + '">' +
      (errors.length ? errorHtml : "") + "</td>" +
      '<td><input class="planning-cell planning-number" data-planning-edit="duration_days" data-task-id="' + esc(task.id) + '" type="number" min="0" value="' + esc(task.duration_days != null ? task.duration_days : "") + '"></td>' +
      '<td>' + esc(date(entry.early_start || task.start_constraint)) + " → " + esc(date(entry.early_finish || task.start_constraint)) + "</td>" +
      '<td><input class="planning-cell planning-number" data-planning-edit="effort_low_hours" data-task-id="' + esc(task.id) + '" type="number" min="0" step="0.5" value="' + esc(task.effort ? task.effort.low_hours : "") + '">' +
      ' – <input class="planning-cell planning-number" data-planning-edit="effort_high_hours" data-task-id="' + esc(task.id) + '" type="number" min="0" step="0.5" value="' + esc(task.effort ? task.effort.high_hours : "") + '"></td>' +
      '<td>' + esc(assignments.join(", ") || "—") + "</td>" +
      '<td><label><input type="checkbox" data-planning-edit="pinned" data-task-id="' + esc(task.id) + '"' + (task.pinned ? " checked" : "") + "> " +
      esc(t("project-planning-pinned", "Pinned")) + '</label> <label><input type="checkbox" data-planning-edit="locked" data-task-id="' + esc(task.id) + '"' + (task.locked ? " checked" : "") + "> " +
      esc(t("project-planning-locked", "Locked")) + "</label></td></tr>";
  }

  function renderGantt(draft, state) {
    var tasks = draft.tasks || [];
    return '<section class="planning-section"><h3>' + esc(t("project-planning-gantt", "Gantt")) + "</h3>" +
      '<div class="planning-toolbar">' +
      '<button type="button" class="btn-secondary" data-planning-rerun' + (Object.keys(state.selectedPackages).some(function (id) { return state.selectedPackages[id]; }) ? "" : " disabled") + ">" +
      esc(t("project-planning-rerun-selected", "Rerun selected packages")) + "</button>" +
      '<span class="planning-hint">' + esc(t("project-planning-rerun-hint", "Selected packages rerun; pinned decisions stay locked.")) + "</span></div>" +
      '<div class="planning-table-wrap"><table class="planning-table"><thead><tr>' +
      "<th></th><th>" + esc(t("project-col-wbs", "WBS")) + "</th><th>" + esc(t("project-col-task-name", "Task Name")) + "</th>" +
      "<th>" + esc(t("project-col-duration", "Duration")) + "</th><th>" + esc(t("project-planning-dates", "Dates")) + "</th>" +
      "<th>" + esc(t("project-planning-effort", "Effort range (h)")) + "</th><th>" + esc(t("project-planning-people", "People")) + "</th>" +
      "<th>" + esc(t("project-planning-actions", "Actions")) + "</th></tr></thead><tbody>" +
      tasks.map(function (task, index) { return taskRow(draft, task, index, state); }).join("") +
      "</tbody></table></div></section>";
  }

  function renderResourceUsage(draft) {
    var cells = (draft.allocations && draft.allocations.capacity) || [];
    var assignments = (draft.allocations && draft.allocations.assignments) || [];
    var taskNames = {};
    (draft.tasks || []).forEach(function (task) { taskNames[String(task.id)] = task.name; });
    var capacityRows = cells.map(function (cell) {
      var overload = Math.max(0, Number(cell.booked_hours || 0) - Number(cell.capacity_hours || 0));
      return "<tr" + (overload > 0.001 ? ' class="planning-overloaded"' : "") + "><td>" + esc(memberName(draft, cell.resource_id)) +
        "</td><td>" + esc(cell.discipline) + "</td><td>" + esc(date(cell.week_start)) + "</td><td>" + hours(cell.capacity_hours) +
        "</td><td>" + hours(cell.booked_hours) + "</td><td>" + hours(cell.remaining_hours) + "</td><td>" + hours(overload) + "</td></tr>";
    }).join("");
    var assignmentRows = assignments.map(function (assignment) {
      return "<tr><td>" + esc(memberName(draft, assignment.resource_id)) + "</td><td>" +
        esc(taskNames[String(assignment.task_id)] || assignment.task_id) + "</td><td>" + hours(assignment.hours) +
        "</td><td>" + hours(assignment.units) + "</td><td>" + esc(assignment.locked ? t("project-planning-pinned", "Pinned") : "") + "</td></tr>";
    }).join("");
    return '<section class="planning-section"><h3>' + esc(t("project-planning-resource-usage", "Resource Usage")) + "</h3>" +
      '<div class="planning-table-wrap"><table class="planning-table"><thead><tr>' +
      "<th>" + esc(t("project-planning-resource", "Resource")) + "</th><th>" + esc(t("project-planning-role", "Role")) +
      "</th><th>" + esc(t("project-planning-week", "Week")) + "</th><th>" + esc(t("project-planning-capacity", "Capacity (h)")) +
      "</th><th>" + esc(t("project-planning-booked", "Booked (h)")) + "</th><th>" + esc(t("project-planning-remaining", "Remaining (h)")) +
      "</th><th>" + esc(t("project-planning-overload", "Overload (h)")) + "</th></tr></thead><tbody>" +
      (capacityRows || '<tr><td colspan="7">' + esc(t("project-planning-empty-rows", "No rows.")) + "</td></tr>") +
      "</tbody></table></div>" +
      '<h4>' + esc(t("project-planning-assignments", "Assignments")) + "</h4>" +
      '<div class="planning-table-wrap"><table class="planning-table"><thead><tr>' +
      "<th>" + esc(t("project-planning-resource", "Resource")) + "</th><th>" + esc(t("project-col-task-name", "Task Name")) +
      "</th><th>" + esc(t("project-planning-hours", "Hours")) + "</th><th>" + esc(t("project-planning-units", "Units")) +
      "</th><th>" + esc(t("project-planning-actions", "Actions")) + "</th></tr></thead><tbody>" +
      (assignmentRows || '<tr><td colspan="5">' + esc(t("project-planning-empty-rows", "No rows.")) + "</td></tr>") +
      "</tbody></table></div></section>";
  }

  function renderGoals(draft, state) {
    var milestones = (draft.tasks || []).filter(function (task) {
      return task.kind === "milestone" || task.is_approval_gate;
    });
    var selected = milestones.filter(function (task) { return state.goalSelection[task.id]; }).length;
    return '<section class="planning-section"><h3>' + esc(t("project-planning-goals-links", "Goals links")) + "</h3>" +
      '<p class="planning-hint">' + esc(t("project-planning-goals-preview",
        "Selected milestone links: {count}. Publishing never accepts a gate, changes a KPI or replaces an approved target.",
        { count: selected })) + "</p>" +
      milestones.map(function (task) {
        var entry = scheduleEntry(draft, task.id);
        var checked = !!state.goalSelection[task.id];
        var value = state.goalInputs[task.id] != null ? state.goalInputs[task.id] : (task.goal_id || "");
        return '<div class="planning-goal-row"><label><input type="checkbox" data-planning-goal-check="' + esc(task.id) + '"' +
          (checked ? " checked" : "") + "> " + esc(t("project-planning-select-goal", "Link milestone {name} to Goal", { name: task.name })) +
          "</label> <span>" + esc(date(entry ? entry.early_finish : task.start_constraint)) + "</span> " +
          '<label>' + esc(t("project-planning-goal-id", "Goal ID")) + ' <input class="planning-cell" data-planning-goal-input="' +
          esc(task.id) + '" type="text" value="' + esc(value) + '"></label></div>';
      }).join("") + "</section>";
  }

  function renderNotifications(state) {
    var list = Array.isArray(state.notifications) ? state.notifications : [];
    var preview = list.map(function (item) {
      var status = state.confirmExternal
        ? t("project-planning-notification-queued", "Queued after publication.")
        : t("project-planning-preview-only", "Preview only; not queued.");
      return "<li><strong>" + esc(item.name || item.email || "—") + "</strong> (" + esc(item.email || "—") + "): " +
        esc(item.message || "") + " — " + esc(status) + "</li>";
    }).join("");
    var editors = list.map(function (item, index) {
      return '<div class="planning-notification-row" data-planning-notification="' + index + '">' +
        '<input class="planning-cell" data-planning-notification-field="name" type="text" placeholder="' +
        esc(t("project-planning-recipient-name", "Name")) + '" value="' + esc(item.name || "") + '" aria-label="' +
        esc(t("project-planning-recipient-name", "Name")) + '">' +
        '<input class="planning-cell" data-planning-notification-field="email" type="email" placeholder="' +
        esc(t("project-planning-recipient-email", "Email")) + '" value="' + esc(item.email || "") + '" aria-label="' +
        esc(t("project-planning-recipient-email", "Email")) + '">' +
        '<input class="planning-cell" data-planning-notification-field="message" type="text" placeholder="' +
        esc(t("project-planning-recipient-message", "Message")) + '" value="' + esc(item.message || "") + '" aria-label="' +
        esc(t("project-planning-recipient-message", "Message")) + '"></div>';
    }).join("");
    return '<section class="planning-section"><h3>' + esc(t("project-planning-notifications", "Optional notifications")) + "</h3>" +
      '<button type="button" class="btn-secondary" data-planning-add-recipient>' + esc(t("project-planning-add-recipient", "Add recipient")) + "</button>" +
      editors +
      '<h4>' + esc(t("project-planning-recipient-preview", "Preview recipients and content")) + "</h4>" +
      (preview ? '<ul class="planning-list">' + preview + "</ul>" : '<p class="planning-empty">—</p>') +
      '<label class="planning-confirm"><input type="checkbox" data-planning-confirm-external' + (state.confirmExternal ? " checked" : "") + "> " +
      esc(t("project-planning-confirm-external", "I have separate authorization to send external communications")) + "</label></section>";
  }

  function selectedGoalSummary(draft, state) {
    return (draft.tasks || []).filter(function (task) {
      return state.goalSelection[task.id];
    }).map(function (task) {
      var entry = scheduleEntry(draft, task.id);
      var goal = state.goalInputs[task.id] || task.goal_id || "";
      return "<li>" + esc(task.name) + " → " + esc(goal || "—") + " (" +
        esc(date(entry ? entry.early_finish : task.start_constraint)) + ")</li>";
    }).join("");
  }

  function renderApproval(draft, state) {
    var schedule = draft.schedule || {};
    var assignmentPeople = ((draft.allocations && draft.allocations.assignments) || []).map(function (assignment) {
      return memberName(draft, assignment.resource_id);
    }).filter(function (name, index, list) { return list.indexOf(name) === index; });
    var projectLine = draft.active_project_id
      ? t("project-planning-existing-project", "Existing project {id}", { id: draft.active_project_id })
      : t("project-planning-new-project", "New project");
    var conflicts = Array.isArray(state.conflicts) ? state.conflicts : [];
    var busy = !!state.publishing;
    var blocked = busy || (state.requiresReview && !state.reviewedChanged);
    return '<section class="planning-section planning-approval"><h3>' + esc(t("project-planning-approve-publish", "Approve and publish")) + "</h3>" +
      '<p>' + esc(t("project-planning-approved-revision", "Approving revision {revision}", { revision: draft.revision })) + "</p>" +
      '<p>' + esc(t("project-planning-binding",
        "Bound to project {project}, source revision {source}, availability snapshot {snapshot}", {
          project: draft.active_project_id || draft.name,
          source: draft.source_revision != null ? draft.source_revision : "—",
          snapshot: draft.availability_snapshot_id || "—"
        })) + "</p>" +
      '<dl class="planning-impact"><dt>' + esc(t("project-planning-project", "Project")) + "</dt><dd>" + esc(projectLine) +
      (state.preview && state.preview.project ? " — " + esc(state.preview.project.name) : "") + "</dd>" +
      "<dt>" + esc(t("project-planning-people", "People")) + "</dt><dd>" + esc(assignmentPeople.join(", ") || "—") + "</dd>" +
      "<dt>" + esc(t("project-planning-dates-affected", "Dates affected")) + "</dt><dd>" +
      esc(date(schedule.project_start) + " → " + date(schedule.project_finish)) + "</dd>" +
      "<dt>" + esc(t("project-planning-goals-links", "Goals links")) + "</dt><dd><ul class=\"planning-list\">" +
      (selectedGoalSummary(draft, state) || "<li>—</li>") + "</ul></dd></dl>" +
      (conflicts.length ? '<div class="planning-conflicts" role="alert"><strong>' +
        esc(t("project-planning-conflicts", "The plan changed and needs review before publishing:")) + "</strong><ul>" +
        conflicts.map(function (line) { return '<li data-planning-conflict-row="' + esc(line) + '">' + esc(line) + "</li>"; }).join("") + "</ul></div>" : "") +
      (state.requiresReview ? '<label class="planning-confirm"><input type="checkbox" data-planning-review-changed' +
        (state.reviewedChanged ? " checked" : "") + "> " +
        esc(t("project-planning-confirm-review", "I reviewed the changed proposal and its conflicting rows.")) + "</label>" : "") +
      '<button type="button" class="btn-primary planning-publish" data-planning-approve' + (blocked ? " disabled" : "") + ">" +
      esc(busy ? t("project-planning-publish-progress", "Publishing plan…") : t("project-planning-approve-publish", "Approve and publish")) +
      "</button></section>";
  }

  function renderReceipt(state) {
    var receipt = state.receipt;
    if (!receipt) return "";
    var downstream = Array.isArray(receipt.downstream) ? receipt.downstream : [];
    var goals = Array.isArray(receipt.goals_links) ? receipt.goals_links : [];
    return '<section class="planning-section planning-receipt" role="status" aria-live="polite"><h3>' +
      esc(t("project-planning-published", "Published revision {revision} to project {project}.", {
        revision: receipt.draft_revision, project: receipt.project_id
      })) + "</h3>" +
      '<p><a href="app://project?project_id=' + encodeURIComponent(receipt.project_id) + '">' +
      esc(t("project-planning-open-project", "Open project")) + "</a></p>" +
      '<p>' + esc(t("project-planning-reconciliation", "Reconciliation: {state}", { state: receipt.reconciliation_state })) + "</p>" +
      '<p>' + esc(t("project-planning-committed-ids", "Committed tasks: {tasks} · assignments: {assignments} · resources: {resources}", {
        tasks: (receipt.task_ids || []).length, assignments: (receipt.assignment_ids || []).length,
        resources: (receipt.resource_ids || []).length
      })) + "</p>" +
      '<details><summary>' + esc(t("project-planning-committed-list", "Committed IDs")) + "</summary><p>" +
      esc((receipt.task_ids || []).join(", ")) + "</p><p>" + esc((receipt.assignment_ids || []).join(", ")) + "</p></details>" +
      (goals.length ? '<p>' + goals.map(function (goal) {
        return '<a href="app://goals?goal_id=' + encodeURIComponent(goal.goal_id) + '">' +
          esc(t("project-planning-goal-link", "Goal {goal} (milestone {milestone})", {
            goal: goal.goal_id, milestone: goal.milestone_id
          })) + "</a>";
      }).join(" · ") + "</p>" : "") +
      (downstream.length ? '<h4>' + esc(t("project-planning-downstream", "Downstream actions")) + "</h4><ul class=\"planning-list\">" +
        downstream.map(function (action) {
          return "<li>" + esc(action.kind) + " → " + esc(action.target) + " (" + esc(action.status) + ", " +
            esc(String(action.attempts || 0)) + " attempt(s)) " + esc(action.message || "") + "</li>";
        }).join("") + "</ul>" +
        (downstream.some(function (action) { return action.status === "queued" || action.status === "failed"; })
          ? '<button type="button" class="btn-secondary" data-planning-retry>' +
            esc(t("project-planning-retry-downstream", "Retry failed downstream work")) + "</button>" : "") : "") +
      "</section>";
  }

  function renderDraft(state) {
    var draft = state.draft;
    if (!draft) return "";
    return renderScope(draft) + renderComparison(draft, state) + renderGantt(draft, state) +
      renderResourceUsage(draft) + renderGoals(draft, state) + renderNotifications(state) +
      renderApproval(draft, state) + renderReceipt(state);
  }

  function renderPicker(drafts, state) {
    if (!Array.isArray(drafts) || !drafts.length) {
      return '<p class="planning-empty">' + esc(t("project-planning-empty", "No generated plan drafts to review.")) + "</p>";
    }
    return '<h3>' + esc(t("project-planning-picker-title", "Generated plan drafts")) + "</h3><ul class=\"planning-list\">" +
      drafts.map(function (draft) {
        return '<li><button type="button" class="btn-secondary" data-planning-open-draft="' + esc(draft.id) + '">' +
          esc(draft.name || draft.id) + " (" + esc(t("project-planning-draft-meta", "Draft revision {revision} · {status}", {
            revision: draft.revision, status: draft.status
          })) + ")</button></li>";
      }).join("") + "</ul>";
  }

  window.ProjectPlanningRender = {
    t: t,
    esc: esc,
    date: date,
    hours: hours,
    money: money,
    renderHeader: renderHeader,
    renderDraft: renderDraft,
    renderPicker: renderPicker
  };
})(window);
