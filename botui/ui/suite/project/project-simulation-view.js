"use strict";

/*
 * #4088 — resource load panel for the project resource view.
 * #4272 — the panel reads every project assignment through the bulk,
 * viewer-scoped endpoint with cursor pagination, checks revision/coverage,
 * and flags an incomplete report instead of silently showing partial hours.
 *
 * The panel is read-only: it renders the dated workload table and a temporary
 * before/after preview of moving one contributing assignment. It never POSTs,
 * PUTs or DELETEs; discarding a preview just drops it from the DOM.
 */

(function (root) {
  var core =
    root.GBProjectSimulation ||
    (typeof globalThis !== "undefined" && globalThis.GBProjectSimulation) ||
    null;
  if (!core && typeof module !== "undefined" && module.exports) {
    require("./project-simulation.js");
    require("./project-simulation-preview.js");
    core = globalThis.GBProjectSimulation;
  }

  var current = {
    state: null,
    section: null,
    controller: null,
    token: 0,
    lastStaleKey: "",
  };
  var lastGood = { key: null, state: null, at: null };

  function t(key, fallback, params) {
    if (typeof root.gbT === "function") return root.gbT(key, fallback, params);
    return String(fallback).replace(/\{\s*\$?([\w]+)\s*\}/g, function (token, name) {
      return params && params[name] != null ? params[name] : token;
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

  function hours(value) {
    return t("project-load-hours", "{ $hours }h", { hours: core.roundHours(value) });
  }

  function days(value) {
    return t("project-days-value", "{ $days }d", { days: Math.round(Number(value) || 0) });
  }

  function statusLabel(status) {
    var labels = {
      feasible: ["project-load-status-feasible", "Feasible"],
      overload: ["project-load-status-overload", "Still overloaded"],
      blocked: ["project-load-status-blocked", "Blocked by a dependency"],
      delay: ["project-load-status-delay", "Delays the milestone"],
      unknown: ["project-load-status-unknown", "Unknown — missing estimates"],
      cycle: ["project-load-status-cycle", "Blocked by a dependency cycle"],
      invalid: ["project-load-status-invalid", "Cannot preview"],
    };
    var entry = labels[status] || labels.invalid;
    return t(entry[0], entry[1]);
  }

  function reasonLabel(reason) {
    if (reason === "time-off") return t("project-load-reason-time-off", "Time off");
    if (reason === "holiday") return t("project-load-reason-holiday", "Holiday");
    if (reason === "weekend") return t("project-load-reason-weekend", "Non-working day");
    return "";
  }

  function conflictLine(model) {
    var rows = (model && model.rows ? model.rows : []).filter(function (item) {
      return item.overload > 0;
    });
    if (!rows.length) return "";
    return rows.map(function (row) {
      var tasks = (row.tasks || []).map(function (task) { return task.name; }).join(", ");
      return '<p class="project-load-conflict" role="status">' +
        esc(t("project-load-conflict",
          "{resource} on {date}: capacity {capacity}, allocated {allocated}, excess {excess}. Contributing tasks: {tasks}.",
          { resource: row.resource_name, date: row.date, capacity: hours(row.capacity),
            allocated: hours(row.allocated), excess: hours(row.overload), tasks: tasks })) + '</p>';
    }).join("");
  }

  function renderSummary(model) {
    if (!model) return "";
    var unknown = (model.unknown_tasks || []).length;
    return '<div class="project-load-grid">' +
      '<div class="project-load-card"><span class="project-load-card-label">' +
        esc(t("project-load-total-over", "Total overload")) + '</span><strong class="project-load-card-value">' +
        esc(hours(model.sums.overload)) + '</strong></div>' +
      '<div class="project-load-card"><span class="project-load-card-label">' +
        esc(t("project-load-over-days", "Days over capacity")) + '</span><strong class="project-load-card-value">' +
        esc(String(model.overload_days)) + '</strong></div>' +
      '<div class="project-load-card"><span class="project-load-card-label">' +
        esc(t("project-load-missing", "Missing estimates")) + '</span><strong class="project-load-card-value">' +
        esc(String(unknown)) + '</strong></div>' +
      '</div>' + conflictLine(model);
  }

  function taskCell(row) {
    if (!row.tasks.length) return '<span class="project-load-muted">—</span>';
    var parts = row.tasks.map(function (task) {
      var label = esc(task.name) + ' <span class="project-load-muted">' + esc(hours(task.hours)) + '</span>';
      return '<span class="project-load-task" data-task-id="' + esc(task.id) + '">' + label + '</span>';
    });
    if (row.unknown) {
      parts.push('<span class="project-load-badge is-unknown">' +
        esc(t("project-load-missing", "Missing estimate")) + '</span>');
    }
    var reason = reasonLabel(row.reason);
    if (reason) parts.push('<span class="project-load-badge">' + esc(reason) + '</span>');
    return parts.join(' ');
  }

  function renderLoadTable(model) {
    if (!model || !model.rows.length) {
      return '<div class="empty-state-inline" role="status">' +
        esc(t("project-load-empty", "No dated effort to simulate. Add hours to assignments to see the load.")) +
        '</div>';
    }
    var head = '<tr>' +
      '<th scope="col">' + esc(t("project-load-resource", "Resource")) + '</th>' +
      '<th scope="col">' + esc(t("project-load-day", "Day")) + '</th>' +
      '<th scope="col" class="num">' + esc(t("project-load-assigned", "Assigned")) + '</th>' +
      '<th scope="col" class="num">' + esc(t("project-load-available", "Available")) + '</th>' +
      '<th scope="col" class="num">' + esc(t("project-load-over", "Over")) + '</th>' +
      '<th scope="col">' + esc(t("project-load-tasks", "Tasks")) + '</th>' +
      '</tr>';
    var body = model.rows.map(function (row) {
      var over = row.overload > 0;
      return '<tr class="project-load-row' + (over ? ' is-over' : '') + '"' +
        ' data-resource-id="' + esc(row.resource_id) + '" data-day="' + esc(row.date) + '">' +
        '<td>' + esc(row.resource_name) + '</td>' +
        '<td>' + esc(row.date) + '</td>' +
        '<td class="num">' + esc(hours(row.allocated)) + '</td>' +
        '<td class="num">' + esc(hours(row.capacity)) + '</td>' +
        '<td class="num project-load-over' + (over ? ' is-over' : '') + '">' +
          (over ? esc(hours(row.overload)) : '—') + '</td>' +
        '<td>' + taskCell(row) + '</td>' +
        '</tr>';
    }).join('');
    return '<div class="project-load-table-wrap">' +
      '<table class="task-list-table project-load-table">' +
      '<caption class="project-load-caption">' +
        esc(t("project-load-table-caption", "Workload by person and day")) + '</caption>' +
      '<thead>' + head + '</thead><tbody>' + body + '</tbody></table></div>';
  }

  function nextWorkingDate(model) {
    var candidates = core.contributors(model);
    if (!candidates.length || !model.calendar) return "";
    var next = model.calendar.shift(candidates[0].day, 1);
    return new Date(next * 86400000).toISOString().slice(0, 10);
  }

  function renderControls(model, incomplete) {
    var locked = incomplete === true;
    var candidates = core.contributors(model);
    var options = candidates.map(function (item) {
      var label = item.task_name + ' · ' + item.date + ' · ' + hours(item.hours);
      return '<option value="' + esc(item.task_id) + '">' + esc(label) + '</option>';
    }).join('');
    var disabled = locked || !candidates.length ? ' disabled' : '';
    var inert = locked ? ' disabled' : '';
    return '<div class="project-load-controls">' +
      '<div class="project-load-field">' +
        '<label for="project-load-candidate">' +
          esc(t("project-load-candidate", "Contributing assignment")) + '</label>' +
        '<select id="project-load-candidate" class="form-input"' + disabled + '>' +
          (options || '<option value="">' +
            esc(t("project-load-select-empty", "No overloaded assignment to move")) + '</option>') +
        '</select>' +
      '</div>' +
      '<div class="project-load-field">' +
        '<label for="project-load-target">' + esc(t("project-load-target", "Move to")) + '</label>' +
        '<input type="date" id="project-load-target" class="form-input" value="' +
          esc(nextWorkingDate(model)) + '"' + disabled + ' />' +
      '</div>' +
      '<button type="button" class="btn-secondary" id="project-load-preview-btn"' + disabled + '>' +
        esc(t("project-load-preview-action", "Preview move")) + '</button>' +
      '<button type="button" class="btn-secondary" id="project-load-level-btn"' + inert + '>' +
        esc(t("project-load-level-action", "Level resources")) + '</button>' +
      '<button type="button" class="btn-secondary" id="project-load-discard-btn"' + inert + '>' +
        esc(t("project-load-discard", "Discard preview")) + '</button>' +
      '<label class="project-load-check"><input type="checkbox" id="project-load-allow-reassign"' + inert + ' /> ' +
        esc(t("project-load-level-allow-reassign", "Allow reassignment")) + '</label>' +
      '<label class="project-load-check"><input type="checkbox" id="project-load-allow-overtime"' + inert + ' /> ' +
        esc(t("project-load-level-allow-overtime", "Allow overtime")) + '</label>' +
      '<label class="project-load-check"><input type="checkbox" id="project-load-allow-split"' + inert + ' /> ' +
        esc(t("project-load-level-allow-splitting", "Allow splitting")) + '</label>' +
      '<label class="project-load-check"><input type="checkbox" id="project-load-preserve-deadlines" checked' + inert + ' /> ' +
        esc(t("project-load-level-preserve-deadlines", "Preserve deadlines")) + '</label>' +
      '</div>';
  }

  function levelSelection(section) {
    var state = current.state;
    var host = section.querySelector("#project-load-leveling");
    if (!state || state.complete === false || !host) return;
    var controls = current.leveling || { pinned: [], rejected: [] };
    current.leveling = controls;
    var check = function (id, fallback) {
      var input = section.querySelector(id);
      return input ? !!input.checked : fallback;
    };
    var result = typeof core.levelResources === "function"
      ? core.levelResources(state.tasks, state.resources, state.assignments, state.options, {
          pinned: controls.pinned.slice(),
          rejected_task_ids: controls.rejected.slice(),
          allow_reassignment: check("#project-load-allow-reassign", false),
          allow_overtime: check("#project-load-allow-overtime", false),
          allow_splitting: check("#project-load-allow-split", false),
          preserve_deadlines: check("#project-load-preserve-deadlines", true),
        })
      : null;
    controls.result = result;
    var leveling = root.GBProjectSimulationLeveling;
    host.innerHTML = leveling && result ? leveling.renderLeveling(result) : renderPreview(null);
    if (leveling && result && leveling.bindLeveling) {
      leveling.bindLeveling(host, function (taskId) {
        var move = (result.moves || []).find(function (item) { return String(item.task_id) === String(taskId); });
        if (!move) return;
        controls.pinned = controls.pinned.filter(function (item) { return String(item.task_id) !== String(taskId); });
        controls.pinned.push(move);
        controls.rejected = controls.rejected.filter(function (id) { return String(id) !== String(taskId); });
        levelSelection(section);
      }, function (taskId) {
        controls.pinned = controls.pinned.filter(function (item) { return String(item.task_id) !== String(taskId); });
        if (controls.rejected.indexOf(String(taskId)) === -1) controls.rejected.push(String(taskId));
        levelSelection(section);
      });
    }
  }

  function describeDates(entry) {
    if (!entry) return '—';
    return esc(entry.earlyStart) + ' → ' + esc(entry.earlyFinish) + ' · ' +
      esc(t("project-analysis-total-float", "Total float")) + ' ' + esc(days(entry.totalFloat)) +
      (entry.isCritical ? ' · ' + esc(t("project-critical-task", "Critical")) : '');
  }

  function renderPreview(preview) {
    if (!preview) {
      return '<p class="project-load-muted" role="status">' +
        esc(t("project-load-status-invalid", "Cannot preview")) + '</p>';
    }
    var milestone = preview.milestone || {};
    var before = milestone.before || {};
    var after = milestone.after || {};
    var impacted = (preview.impacted_tasks || []).map(function (entry) {
      return '<tr><td>' + esc(entry.name) + '</td><td>' + describeDates(entry.before) +
        '</td><td>' + describeDates(entry.after) + '</td></tr>';
    }).join('');
    var violations = (preview.violated_dependencies || []).map(function (violation) {
      return '<li>' + esc(t("project-load-violation",
        "{ $task } cannot start on { $requested }: { $predecessor } finishes on { $required }.",
        {
          task: violation.task_name,
          requested: violation.requested,
          predecessor: violation.predecessor_name,
          required: violation.required,
        })) + '</li>';
    }).join('');
    var notes = [];
    if (preview.move && preview.move.snapped) {
      notes.push(t("project-load-snapped",
        "The target is not a working day; the nearest working day was used."));
    }
    if (preview.critical_changed) {
      notes.push(t("project-load-critical-changed", "The critical path changed."));
    }
    return '<div class="project-load-result" data-status="' + esc(preview.status) + '">' +
      '<h4 class="project-load-result-title">' +
        esc(t("project-load-preview-title", "Temporary move")) + ': ' +
        esc(preview.move.task_name) + ' ' + esc(preview.move.from_date) + ' → ' +
        esc(preview.move.to_date) + '</h4>' +
      '<p class="project-load-status" data-status="' + esc(preview.status) + '">' +
        esc(statusLabel(preview.status)) + '</p>' +
      '<p class="project-load-line"><strong>' +
        esc(t(milestone.contractual ? "project-load-contractual-milestone" : "project-load-milestone",
          milestone.contractual ? "Contractual milestone" : "Milestone")) + '</strong> ' +
        esc(before.name || before.id || '—') + ': ' + esc(before.date || '—') + ' → ' +
        esc(after.date || '—') + '</p>' +
      '<p class="project-load-line"><strong>' +
        esc(t("project-load-load-line", "Overload on affected days")) + '</strong> ' +
        esc(hours(preview.load.before.total)) + ' → ' + esc(hours(preview.load.after.total)) +
        '</p>' +
      (impacted ? '<div class="project-load-impact-wrap"><table class="task-list-table project-load-impact"><caption>' +
        esc(t("project-load-impacted", "Impacted tasks")) + '</caption><thead><tr>' +
        '<th scope="col">' + esc(t("project-load-task", "Task")) + '</th>' +
        '<th scope="col">' + esc(t("project-load-before", "Before")) + '</th>' +
        '<th scope="col">' + esc(t("project-load-after", "After")) + '</th>' +
        '</tr></thead><tbody>' + impacted + '</tbody></table></div>' : '') +
      (violations ? '<ul class="project-load-violations">' + violations + '</ul>' : '') +
      (notes.length ? '<p class="project-load-muted">' + esc(notes.join(' ')) + '</p>' : '') +
      '</div>';
  }

  function renderStale() {
    return '<p class="project-load-muted" role="status">' +
      esc(t("project-load-stale", "This preview was discarded because the project changed.")) +
      '</p>';
  }

  function previewSelection(section) {
    var state = current.state;
    var host = section.querySelector("#project-load-preview");
    if (!state || state.complete === false || !host) return;
    var select = section.querySelector("#project-load-candidate");
    var target = section.querySelector("#project-load-target");
    var taskId = select && select.value;
    if (!taskId) return;
    if (typeof core.previewMove !== "function") {
      host.innerHTML = renderPreview(null);
      return;
    }
    var result = core.previewMove(state.tasks, state.resources, state.assignments,
      state.options, { task_id: taskId, to_date: target && target.value });
    if (!result || core.isStale(result, state.revision)) {
      host.innerHTML = result ? renderStale() : renderPreview(null);
      return;
    }
    host.innerHTML = renderPreview(result);
  }

  function discardPreview(section) {
    var host = section.querySelector("#project-load-preview");
    if (host) host.innerHTML = "";
    var leveling = section.querySelector("#project-load-leveling");
    if (leveling) leveling.innerHTML = "";
    current.leveling = { pinned: [], rejected: [] };
  }

  function bindControls(section) {
    var previewBtn = section.querySelector("#project-load-preview-btn");
    if (previewBtn && previewBtn.addEventListener) {
      previewBtn.addEventListener("click", function () { previewSelection(section); });
    }
    var levelBtn = section.querySelector("#project-load-level-btn");
    if (levelBtn && levelBtn.addEventListener) {
      levelBtn.addEventListener("click", function () { levelSelection(section); });
    }
    var discardBtn = section.querySelector("#project-load-discard-btn");
    if (discardBtn && discardBtn.addEventListener) {
      discardBtn.addEventListener("click", function () { discardPreview(section); });
    }
  }

  function mount(container, state) {
    var doc = root.document;
    if (!doc || !container) return;
    var section = container.querySelector(".project-load");
    if (!section) {
      section = doc.createElement("section");
      section.className = "project-load";
      section.id = "project-load";
      section.setAttribute("aria-labelledby", "project-load-title");
      container.appendChild(section);
    }
    section.setAttribute("data-complete", "true");
    current.state = state;
    current.section = section;
    current.leveling = { pinned: [], rejected: [] };
    section.innerHTML =
      '<header class="project-load-header">' +
        '<h3 id="project-load-title">' + esc(t("project-load-title", "Resource load")) + '</h3>' +
        '<p class="project-load-muted">' +
          esc(t("project-load-hint", "Temporary preview — nothing is saved")) + '</p>' +
      '</header>' +
      renderSummary(state.model) +
      renderLoadTable(state.model) +
      renderControls(state.model, false) +
      '<div id="project-load-preview" class="project-load-preview" role="status" aria-live="polite"></div>' +
      '<div id="project-load-leveling" class="project-load-preview" role="status" aria-live="polite"></div>';
    bindControls(section);
  }

  function revisionFor() {
    var generation = root.projectLoadGeneration != null ? root.projectLoadGeneration : 0;
    return String(root.currentProjectId == null ? "" : root.currentProjectId) + ":" + generation;
  }

  function taskFingerprint(tasks) {
    return (Array.isArray(tasks) ? tasks : []).map(function (task) {
      return [
        task && task.id,
        task && task.updated_at,
        task && task.name,
        task && task.start_date,
        task && task.end_date,
        task && task.duration_days,
        task && task.estimated_hours,
      ].join(":");
    }).join("|");
  }

  function calendarFingerprint(project) {
    var settings = (project && project.settings) || {};
    return JSON.stringify([
      settings.working_days || settings.workingDays || [],
      settings.holidays || [],
      settings.working_windows || settings.workingWindows || [],
      settings.calendar_exceptions || settings.calendarExceptions || [],
      settings.calendars || [],
      settings.hours_per_day != null ? settings.hours_per_day : settings.hoursPerDay,
      settings.schedule_direction || settings.scheduleDirection || "",
    ]);
  }

  /* #4272 — resolve the contractual milestone from an explicit project
   * setting, a task marker, or a milestone carrying the contractual deadline.
   * This keeps the preview pinned to that milestone instead of the latest. */
  function contractualMilestoneId(project, tasks) {
    var settings = (project && project.settings) || {};
    var explicit = root.currentContractualMilestoneId ||
      (project && (project.contractual_milestone_id || project.contractualMilestoneId)) ||
      settings.contractual_milestone_id || settings.contractualMilestoneId || null;
    if (explicit) return explicit;
    var list = Array.isArray(tasks) ? tasks : [];
    var marked = list.find(function (task) {
      return task && (task.contractual_milestone || task.contractualMilestone ||
        task.is_contractual_milestone || task.isContractualMilestone ||
        (task.meta && (task.meta.contractual_milestone || task.meta.contractualMilestone)));
    });
    if (marked) return marked.id;
    var dated = list.find(function (task) {
      var milestone = task && (task.is_milestone || task.isMilestone ||
        String(task.task_type || task.taskType || "").toLowerCase() === "milestone");
      return milestone && (task.deadline || (task.meta && task.meta.deadline));
    });
    return dated ? dated.id : null;
  }

  function projectOptions(revision) {
    var project = root.currentProjectData || {};
    var settings = project.settings || {};
    return {
      revision: revision,
      working_days: settings.working_days || settings.workingDays,
      holidays: settings.holidays,
      working_windows: settings.working_windows || settings.workingWindows,
      calendar_exceptions: settings.calendar_exceptions || settings.calendarExceptions,
      hours_per_day: settings.hours_per_day != null ? settings.hours_per_day : settings.hoursPerDay,
      project_start: settings.project_start || project.start_date || project.startDate,
      resource_units_version: settings.resource_units_version != null
        ? settings.resource_units_version : settings.resourceUnitsVersion,
      milestone_id: root.currentContractualMilestoneId ||
        project.contractual_milestone_id || project.contractualMilestoneId ||
        settings.contractual_milestone_id || settings.contractualMilestoneId ||
        contractualMilestoneId(project, root.currentTasks),
    };
  }

  /* #4272 — the legacy fetchJson("/api/tasks/...") per-task read is gone:
   * every assignment now arrives from the project bulk endpoint below. */
  function fetchJson(url, signal) {
    if (typeof root.fetch !== "function") return Promise.reject(new Error("unavailable"));
    var options = { credentials: "same-origin", headers: { Accept: "application/json" } };
    if (signal) options.signal = signal;
    return root.fetch(url, options).then(function (response) {
      if (!response || !response.ok) {
        var error = new Error("HTTP " + (response && response.status));
        error.status = response ? response.status : 0;
        throw error;
      }
      return response.json();
    });
  }

  function markedError(message, flag) {
    var error = new Error(message);
    error[flag] = true;
    return error;
  }

  function fetchAssignments(projectId, expectedRevision, isCurrent, signal) {
    var all = [];
    var seenCursors = Object.create(null);
    var seenIds = Object.create(null);
    var duplicateIds = false;
    function page(cursor) {
      if (cursor && seenCursors[cursor]) {
        return Promise.reject(markedError("duplicate cursor", "incomplete"));
      }
      if (cursor) seenCursors[cursor] = true;
      var url = "/api/projects/" + encodeURIComponent(projectId) + "/assignments?limit=1000" +
        (cursor ? "&cursor=" + encodeURIComponent(cursor) : "");
      return fetchJson(url, signal).then(function (payload) {
        if (!isCurrent()) throw markedError("superseded", "superseded");
        if (Array.isArray(payload)) {
          payload.forEach(function (entry) {
            var id = entry && entry.id != null ? String(entry.id) : "";
            if (id && seenIds[id]) return;
            if (id) seenIds[id] = true;
            all.push(entry);
          });
          return { assignments: all, complete: true, coverage: null, revision: expectedRevision };
        }
        if (!payload || !Array.isArray(payload.assignments)) {
          throw markedError("invalid assignment page", "incomplete");
        }
        if (payload.project_id != null && String(payload.project_id) !== String(projectId)) {
          throw markedError("cross-project assignment page", "stale");
        }
        if (payload.coverage && payload.coverage.project_id != null &&
            String(payload.coverage.project_id) !== String(projectId)) {
          throw markedError("cross-project assignment coverage", "stale");
        }
        if (payload.revision != null && expectedRevision != null &&
            String(payload.revision) !== String(expectedRevision)) {
          throw markedError("stale revision", "stale");
        }
        payload.assignments.forEach(function (entry) {
          var id = entry && entry.id != null ? String(entry.id) : "";
          if (id && seenIds[id]) {
            duplicateIds = true;
            return;
          }
          if (id) seenIds[id] = true;
          all.push(entry);
        });
        if (duplicateIds) {
          throw markedError("duplicate assignment page", "incomplete");
        }
        if (payload.coverage && payload.coverage.complete === false) {
          throw markedError("incomplete coverage", "incomplete");
        }
        if (payload.complete === false) {
          throw markedError("incomplete report", "incomplete");
        }
        if (payload.next_cursor) {
          var next = String(payload.next_cursor);
          if (!next || next === (cursor || "")) {
            throw markedError("duplicate cursor", "incomplete");
          }
          return page(next);
        }
        if (payload.coverage && payload.coverage.assignment_count != null &&
            Number(payload.coverage.assignment_count) !== all.length) {
          throw markedError("assignment coverage mismatch", "incomplete");
        }
        return {
          assignments: all,
          complete: true,
          coverage: payload.coverage || null,
          revision: payload.revision != null ? String(payload.revision) : expectedRevision,
        };
      });
    }
    return page("");
  }

  function abortActive() {
    var controller = current.controller;
    current.controller = null;
    if (controller && typeof controller.abort === "function") {
      try {
        controller.abort();
      } catch (abortError) {
        /* An already-finished load has nothing left to cancel. */
      }
    }
  }

  function clearPanel(container) {
    var section = container && container.querySelector(".project-load");
    if (section && section.parentNode) section.parentNode.removeChild(section);
    current.state = null;
    current.section = null;
  }

  function renderIncomplete(container, state) {
    var doc = root.document;
    if (!doc || !container) return;
    var section = container.querySelector(".project-load");
    if (!section) {
      section = doc.createElement("section");
      section.className = "project-load";
      section.id = "project-load";
      container.appendChild(section);
    }
    section.setAttribute("data-complete", "false");
    var stamp = state.lastGoodAt || "";
    section.innerHTML = '<header class="project-load-header">' +
      '<h3 id="project-load-title">' + esc(t("project-load-title", "Resource load")) + '</h3>' +
      '<p class="project-load-muted">' +
        esc(t("project-load-hint", "Temporary preview — nothing is saved")) + '</p></header>' +
      '<p class="project-load-incomplete" role="alert" data-tone="error" data-last-good-at="' +
        esc(stamp) + '">' +
      esc(t("project-load-incomplete",
        "Resource load is incomplete. Decisions that require complete data are disabled.")) +
      (stamp ? ' <span class="project-load-dated">' +
        esc(t("project-load-last-good", "Last complete view: {date}", { date: stamp })) + '</span>' : '') +
      '</p>' +
      '<button type="button" class="btn-secondary" id="project-load-retry-btn">' +
      esc(t("action-retry", "Retry")) + '</button>' +
      (state.model ? renderSummary(state.model) + renderLoadTable(state.model) : '') +
      renderControls(state.model, true) +
      '<div id="project-load-preview" class="project-load-preview" role="status" aria-live="polite"></div>' +
      '<div id="project-load-leveling" class="project-load-preview" role="status" aria-live="polite"></div>';
    var retry = section.querySelector("#project-load-retry-btn");
    if (retry && retry.addEventListener) {
      retry.addEventListener("click", function () { refresh(); });
    }
    bindControls(section);
    current.state = state;
    current.section = section;
  }

  function incompleteStateFor(projectId, revision, tasks, retained, error) {
    var revoked = error && (error.status === 401 || error.status === 403);
    return {
      projectId: projectId,
      revision: revision,
      tasks: tasks,
      resources: retained ? retained.resources : [],
      assignments: retained ? retained.assignments : [],
      options: projectOptions(revision),
      model: retained ? retained.model : null,
      complete: false,
      incomplete: true,
      revoked: !!revoked,
      errorStatus: error && error.status ? error.status : 0,
      lastGoodAt: retained ? retained.lastGoodAt : null,
    };
  }

  function refresh() {
    var doc = root.document;
    var container = doc && doc.getElementById("resource-container");
    abortActive();
    if (!container || !root.currentProjectId) return Promise.resolve();
    if (!root.currentProjectData || root.currentTasksLoaded === false) return Promise.resolve();
    var projectId = String(root.currentProjectId);
    var revision = revisionFor();
    var projectData = root.currentProjectData;
    var serverRevision = projectData.revision != null ? String(projectData.revision) : null;
    var tasks = Array.isArray(root.currentTasks) ? root.currentTasks.slice() : [];
    var taskStamp = taskFingerprint(tasks);
    var calendarStamp = calendarFingerprint(projectData);
    var token = ++current.token;
    var controller = typeof root.AbortController === "function" ? new root.AbortController() : null;
    current.controller = controller;
    var signal = controller ? controller.signal : undefined;
    var isCurrent = function () {
      if (token !== current.token) return false;
      if (projectId !== String(root.currentProjectId)) return false;
      if (revision !== revisionFor()) return false;
      if (!root.currentProjectData) return false;
      if (serverRevision != null &&
          (root.currentProjectData.revision == null ||
           String(root.currentProjectData.revision) !== serverRevision)) return false;
      if (taskFingerprint(root.currentTasks) !== taskStamp) return false;
      if (calendarFingerprint(root.currentProjectData) !== calendarStamp) return false;
      return true;
    };
    var request = Promise.all([
      fetchJson("/api/projects/" + encodeURIComponent(projectId) + "/resources", signal),
      fetchAssignments(projectId, serverRevision, isCurrent, signal)
    ]);
    return request.then(function (results) {
      if (!isCurrent()) return;
      current.controller = null;
      current.lastStaleKey = "";
      var resources = Array.isArray(results[0]) ? results[0] : null;
      if (!resources) throw markedError("invalid resources", "incomplete");
      var assignmentPage = results[1];
      if (!assignmentPage || assignmentPage.complete !== true) {
        throw markedError("incomplete", "incomplete");
      }
      if (assignmentPage.revision != null && serverRevision != null &&
          String(assignmentPage.revision) !== serverRevision) {
        throw markedError("stale revision", "stale");
      }
      if (!resources.length && !assignmentPage.assignments.length) {
        lastGood = { key: null, state: null, at: null };
        clearPanel(container);
        return;
      }
      var options = projectOptions(revision);
      /* #4272 — never let an assignment from another project leak into the
       * load totals even if a malformed page slipped past the server shape. */
      var taskIds = Object.create(null);
      tasks.forEach(function (task) {
        if (task && task.id != null) taskIds[String(task.id)] = true;
      });
      var resourceIds = Object.create(null);
      resources.forEach(function (resource) {
        if (resource && resource.id != null) resourceIds[String(resource.id)] = true;
      });
      var assignments = assignmentPage.assignments.filter(function (assignment) {
        var taskId = assignment && assignment.task_id != null
          ? assignment.task_id : (assignment ? assignment.taskId : null);
        var resourceId = assignment && assignment.resource_id != null
          ? assignment.resource_id : (assignment ? assignment.resourceId : null);
        return taskId != null && resourceIds[resourceId != null ? String(resourceId) : ""] === true &&
          taskIds[String(taskId)] === true;
      });
      var model = core.simulate(tasks, resources, assignments, options);
      if (!model) return;
      var state = {
        projectId: projectId,
        revision: revision,
        serverRevision: serverRevision,
        tasks: tasks,
        resources: resources,
        assignments: assignments,
        options: options,
        model: model,
        complete: true,
        coverage: assignmentPage.coverage,
        lastGoodAt: new Date().toISOString(),
      };
      lastGood = {
        key: projectId + ':' + (serverRevision != null ? serverRevision : revision),
        state: state,
        at: state.lastGoodAt,
      };
      mount(container, state);
    }).catch(function (error) {
      if (!isCurrent()) return;
      if (current.controller === controller) abortActive();
      if (error && error.superseded) return;
      if (error && error.stale) {
        var staleKey = projectId + ':' + (serverRevision || '') + ':' + taskStamp + ':' + calendarStamp;
        if (current.lastStaleKey !== staleKey && typeof root.loadProjectData === "function") {
          current.lastStaleKey = staleKey;
          Promise.resolve(root.loadProjectData(projectId)).catch(function (reloadError) {
            console.warn("Failed to reload the project after a resource revision change:", reloadError);
          });
          return;
        }
        renderIncomplete(container,
          incompleteStateFor(projectId, revision, tasks, null, error));
        return;
      }
      var revoked = error && (error.status === 401 || error.status === 403);
      if (revoked) {
        lastGood = { key: null, state: null, at: null };
      }
      var retained = !revoked && lastGood && lastGood.key &&
        lastGood.key.indexOf(projectId + ':') === 0 ? lastGood.state : null;
      renderIncomplete(container,
        incompleteStateFor(projectId, revision, tasks, retained, error));
    });
  }

  function install() {
    if (current.installed) return;
    var base = root.renderResourceView;
    if (typeof base !== "function") return;
    root.renderResourceView = function () {
      abortActive();
      var result = base.apply(this, arguments);
      Promise.resolve(result).then(refresh, refresh);
      return result;
    };
    current.installed = true;
  }

  var api = {
    renderLoadTable: renderLoadTable,
    renderSummary: renderSummary,
    renderControls: renderControls,
    renderPreview: renderPreview,
    renderStale: renderStale,
    renderIncomplete: renderIncomplete,
    fetchAssignments: fetchAssignments,
    mount: mount,
    refresh: refresh,
    install: install,
    cancel: abortActive,
    core: core,
  };

  root.ProjectResourceSimulation = api;
  install();
  if (typeof module !== "undefined" && module.exports) module.exports = api;
})(typeof window !== "undefined" ? window : (typeof globalThis !== "undefined" ? globalThis : this));
