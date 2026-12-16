"use strict";

/*
 * #4088 — resource load panel for the project resource view.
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

  var current = { state: null, section: null };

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
      '</div>';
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

  function renderControls(model) {
    var candidates = core.contributors(model);
    var options = candidates.map(function (item) {
      var label = item.task_name + ' · ' + item.date + ' · ' + hours(item.hours);
      return '<option value="' + esc(item.task_id) + '">' + esc(label) + '</option>';
    }).join('');
    var disabled = candidates.length ? '' : ' disabled';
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
      '<button type="button" class="btn-secondary" id="project-load-discard-btn">' +
        esc(t("project-load-discard", "Discard preview")) + '</button>' +
      '</div>';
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
        esc(t("project-load-milestone", "Milestone")) + '</strong> ' +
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
    if (!state || !host) return;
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
    current.state = state;
    current.section = section;
    section.innerHTML =
      '<header class="project-load-header">' +
        '<h3 id="project-load-title">' + esc(t("project-load-title", "Resource load")) + '</h3>' +
        '<p class="project-load-muted">' +
          esc(t("project-load-hint", "Temporary preview — nothing is saved")) + '</p>' +
      '</header>' +
      renderSummary(state.model) +
      renderLoadTable(state.model) +
      renderControls(state.model) +
      '<div id="project-load-preview" class="project-load-preview" role="status" aria-live="polite"></div>';
    var previewBtn = section.querySelector("#project-load-preview-btn");
    if (previewBtn && previewBtn.addEventListener) {
      previewBtn.addEventListener("click", function () { previewSelection(section); });
    }
    var discardBtn = section.querySelector("#project-load-discard-btn");
    if (discardBtn && discardBtn.addEventListener) {
      discardBtn.addEventListener("click", function () { discardPreview(section); });
    }
  }

  function revisionFor() {
    var generation = root.projectLoadGeneration != null ? root.projectLoadGeneration : 0;
    return String(root.currentProjectId == null ? "" : root.currentProjectId) + ":" + generation;
  }

  function projectOptions(revision) {
    var project = root.currentProjectData || {};
    var settings = project.settings || {};
    return {
      revision: revision,
      working_days: settings.working_days || settings.workingDays,
      holidays: settings.holidays,
      hours_per_day: settings.hours_per_day != null ? settings.hours_per_day : settings.hoursPerDay,
      project_start: settings.project_start || project.start_date || project.startDate,
    };
  }

  function fetchJson(url) {
    if (typeof root.fetch !== "function") return Promise.resolve(null);
    return root.fetch(url, { credentials: "same-origin", headers: { Accept: "application/json" } })
      .then(function (response) {
        return response && response.ok ? response.json() : null;
      })
      .catch(function () { return null; });
  }

  function fetchAssignments(tasks) {
    var assigned = tasks.filter(function (task) {
      var ids = task && (task.assigned_to || task.assignedTo);
      return Array.isArray(ids) && ids.length > 0;
    });
    var candidates = (assigned.length ? assigned : tasks).slice(0, 40);
    return Promise.all(candidates.map(function (task) {
      return fetchJson("/api/tasks/" + encodeURIComponent(String(task.id)) + "/assignments")
        .then(function (list) { return Array.isArray(list) ? list : []; });
    })).then(function (lists) {
      var out = [];
      lists.forEach(function (list) {
        list.forEach(function (entry) { out.push(entry); });
      });
      return out;
    });
  }

  function clearPanel(container) {
    var section = container && container.querySelector(".project-load");
    if (section && section.parentNode) section.parentNode.removeChild(section);
    current.state = null;
    current.section = null;
  }

  function refresh() {
    var doc = root.document;
    var container = doc && doc.getElementById("resource-container");
    if (!container || !root.currentProjectId) return Promise.resolve();
    if (!root.currentProjectData || root.currentTasksLoaded === false) return Promise.resolve();
    var projectId = String(root.currentProjectId);
    var revision = revisionFor();
    var tasks = Array.isArray(root.currentTasks) ? root.currentTasks.slice() : [];
    var isCurrent = function () {
      return projectId === String(root.currentProjectId) && revision === revisionFor();
    };
    return Promise.all([
      fetchJson("/api/projects/" + encodeURIComponent(projectId) + "/resources"),
      fetchAssignments(tasks),
    ]).then(function (results) {
      if (!isCurrent()) return;
      var resources = Array.isArray(results[0]) ? results[0] : [];
      if (!resources.length) {
        clearPanel(container);
        return;
      }
      var assignments = results[1] || [];
      var options = projectOptions(revision);
      var model = core.simulate(tasks, resources, assignments, options);
      if (!model) return;
      mount(container, {
        projectId: projectId,
        revision: revision,
        tasks: tasks,
        resources: resources,
        assignments: assignments,
        options: options,
        model: model,
      });
    }).catch(function () {
      if (isCurrent()) clearPanel(container);
    });
  }

  function install() {
    if (current.installed) return;
    var base = root.renderResourceView;
    if (typeof base !== "function") return;
    root.renderResourceView = function () {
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
    mount: mount,
    refresh: refresh,
    install: install,
    core: core,
  };

  root.ProjectResourceSimulation = api;
  install();
  if (typeof module !== "undefined" && module.exports) module.exports = api;
})(typeof window !== "undefined" ? window : (typeof globalThis !== "undefined" ? globalThis : this));
