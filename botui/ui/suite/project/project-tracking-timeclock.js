"use strict";

/*
 * #4533 — review and apply confirmed Timeclock daily hours from explicitly
 * linked Tasks records. Unlinked work stays in Tasks and attendance fields
 * never enter Project.
 */
(function (window, document) {
  "use strict";

  var activeTaskId = null;
  var pendingNotice = null;
  var renderSeq = 0;

  function t(key, fallback, params) {
    var text = window.gbT ? window.gbT(key, fallback, params) : fallback;
    if (params && typeof params === "object" && typeof text === "string") {
      Object.keys(params).forEach(function (name) {
        text = text.split("{" + name + "}").join(String(params[name]));
      });
    }
    return text;
  }
  function csrfToken() {
    try {
      var match = String(document.cookie || "").match(/(?:^|;\s*)csrf_token=([^;]+)/);
      return match ? decodeURIComponent(match[1]) : "";
    } catch (error) {
      return "";
    }
  }
  function esc(value) {
    return String(value == null ? "" : value)
      .replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;").replace(/'/g, "&#39;");
  }
  function tasks() { return Array.isArray(window.currentTasks) ? window.currentTasks : []; }
  function projectId() { return window.currentProjectId || null; }
  function requireRefresh() {
    ["project-timeclock-apply", "project-timeclock-link-confirm"].forEach(function (id) {
      var button = document.getElementById(id);
      if (button) button.disabled = true;
    });
  }
  function hours(value) {
    var number = Number(value || 0);
    if (!isFinite(number)) return "0";
    return number.toFixed(2).replace(/\.?0+$/, "");
  }
  function apiJson(url, method, body) {
    var headers = { "Content-Type": "application/json" };
    var csrf = csrfToken();
    if (csrf) headers["X-CSRF-Token"] = csrf;
    return fetch(url, {
      method: method,
      headers: headers,
      credentials: "same-origin",
      body: body == null ? undefined : JSON.stringify(body)
    }).then(function (response) {
      return response.text().then(function (text) {
        var data = null;
        try { data = text ? JSON.parse(text) : null; } catch (error) { data = null; }
        return { ok: response.ok, status: response.status, data: data };
      });
    });
  }
  function issueText(data, fallback) {
    if (data && data.code === "timeclock_source_unavailable") {
      return t("project-timeclock-source-unavailable", "Choose a Tasks record available to this project in the current branch.");
    }
    if (data && Array.isArray(data.issues) && data.issues.length) {
      return data.issues.map(function (issue) { return issue.message || issue.field; }).join("; ");
    }
    return (data && (data.error || data.message)) || fallback;
  }
  function announce(message, tone) {
    var node = document.getElementById("project-tracking-status");
    if (!node) return;
    node.textContent = message || "";
    node.setAttribute("data-tone", tone || "info");
  }
  function feedback(message, tone) {
    var node = document.getElementById("project-timeclock-feedback");
    if (!node) return;
    node.textContent = message || "";
    node.setAttribute("data-tone", tone || "info");
  }
  function container() { return document.getElementById("project-timeclock-review"); }
  function eligibleActivities() {
    return tasks().filter(function (task) {
      var type = String(task.task_type || "").toLowerCase();
      return !task.is_summary && !task.is_milestone && type !== "summary" && type !== "milestone";
    });
  }
  function activityOptions(selectedId) {
    return eligibleActivities().map(function (task) {
      var selected = String(task.id) === String(selectedId) ? " selected" : "";
      return '<option value="' + esc(task.id) + '"' + selected + ">" +
        esc((task.wbs ? task.wbs + " · " : "") + (task.name || task.id)) + "</option>";
    }).join("");
  }
  function statusLabel(status) {
    if (status === "ready") return t("project-timeclock-status-ready", "Ready to apply");
    if (status === "no_change") return t("project-timeclock-status-applied", "Already applied");
    if (status === "conflict") return t("project-timeclock-status-conflict", "Needs review");
    return t("project-timeclock-status-pending", "Pending review");
  }
  function renderRows(rows) {
    if (!rows.length) {
      return '<p class="project-timeclock-empty" role="status">' +
        esc(t("project-timeclock-empty", "No confirmed linked Timeclock workdays are ready for this project.")) + "</p>";
    }
    var body = rows.map(function (row) {
      return '<tr data-workday="' + esc(row.workday) + '" data-activity-id="' + esc(row.activity_id) + '">' +
        "<td>" + esc(row.workday) + "</td>" +
        "<td>" + esc((row.activity_wbs ? row.activity_wbs + " · " : "") + (row.activity_name || row.activity_id)) + "</td>" +
        "<td>" + esc(hours(row.current_hours)) + " h</td>" +
        "<td>" + esc(hours(row.confirmed_hours)) + " h</td>" +
        "<td><strong>" + esc(hours(row.proposed_total_hours)) + " h</strong></td>" +
        '<td><span class="project-timeclock-badge" data-status="' + esc(row.status) + '">' +
        esc(statusLabel(row.status)) + "</span></td></tr>";
    }).join("");
    return '<div class="project-report-table-wrap" tabindex="0" role="region" aria-labelledby="project-timeclock-title"><table class="task-list-table project-timeclock-table"><thead><tr>' +
      "<th>" + esc(t("project-timeclock-workday", "Workday")) + "</th>" +
      "<th>" + esc(t("project-timeclock-activity", "Linked activity")) + "</th>" +
      "<th>" + esc(t("project-timeclock-current", "Current hours")) + "</th>" +
      "<th>" + esc(t("project-timeclock-confirmed", "Confirmed contribution")) + "</th>" +
      "<th>" + esc(t("project-timeclock-proposed", "Proposed total")) + "</th>" +
      "<th>" + esc(t("project-timeclock-state", "Review")) + "</th></tr></thead><tbody>" +
      body + "</tbody></table></div>";
  }
  function renderReviewLists(preview) {
    if (!preview.can_review) return "";
    var html = "";
    var conflicts = Array.isArray(preview.conflicts) ? preview.conflicts : [];
    var issues = Array.isArray(preview.issues) ? preview.issues : [];
    if (conflicts.length || issues.length) {
      var items = conflicts.map(function (conflict) {
        return "<li>" + esc(conflict.message || conflict.code) + "</li>";
      });
      issues.forEach(function (issue) {
        if (issue && issue.message && !items.some(function (item) { return item.indexOf(esc(issue.message)) >= 0; })) {
          items.push("<li>" + esc(issue.message) + "</li>");
        }
      });
      html += '<section class="project-timeclock-conflicts" role="group" aria-label="' +
        esc(t("project-timeclock-conflicts-title", "Unresolved mappings and conflicts")) + '">' +
        "<h4>" + esc(t("project-timeclock-conflicts-title", "Unresolved mappings and conflicts")) + "</h4>" +
        "<ul>" + items.join("") + "</ul></section>";
    }
    var unassigned = Array.isArray(preview.unassigned) ? preview.unassigned : [];
    if (unassigned.length) {
      var rows = unassigned.map(function (item) {
        return "<li>" + esc(t("project-timeclock-unassigned-row",
          "{workday} · Tasks record {task} · {minutes} min stays in Tasks",
          { workday: item.workday, task: item.source_task_id, minutes: item.minutes })) + "</li>";
      }).join("");
      html += '<section class="project-timeclock-unassigned" role="group" aria-label="' +
        esc(t("project-timeclock-unassigned-title", "Unmapped work staying in Tasks")) + '">' +
        "<h4>" + esc(t("project-timeclock-unassigned-title", "Unmapped work staying in Tasks")) + "</h4>" +
        "<ul>" + rows + "</ul></section>";
    }
    html += '<section class="project-timeclock-link" role="group" aria-label="' +
      esc(t("project-timeclock-link-title", "Confirm a Tasks → activity link")) + '">' +
      "<h4>" + esc(t("project-timeclock-link-title", "Confirm a Tasks → activity link")) + "</h4>" +
      '<p class="project-report-meta">' + esc(t("project-timeclock-link-hint",
        "Choose an explicit Tasks record and Project activity. Links are never guessed.")) + "</p>" +
      '<div class="project-timeclock-link-fields">' +
      '<label class="project-tracking-field"><span>' + esc(t("project-timeclock-source-task", "Tasks record ID")) + "</span>" +
      '<input class="form-input" id="project-timeclock-source-task" type="text" autocomplete="off" placeholder="' +
      esc(t("project-timeclock-source-placeholder", "Tasks record ID")) + '" /></label>' +
      '<label class="project-tracking-field"><span>' + esc(t("project-timeclock-activity", "Linked activity")) + "</span>" +
      '<select class="form-input" id="project-timeclock-activity">' +
      activityOptions(preview.activity_id || activeTaskId) + "</select></label>" +
      '<button type="button" class="btn-secondary" id="project-timeclock-link-confirm">' +
      esc(t("project-timeclock-link-confirm", "Confirm link")) + "</button></div></section>";
    return html;
  }
  function renderPreview(preview) {
    var box = container();
    if (!box) return;
    var rows = Array.isArray(preview.rows) ? preview.rows : [];
    var hasReady = rows.some(function (row) { return row.status === "ready"; });
    var applyDisabled = !preview.can_review || !hasReady ? " disabled" : "";
    var canReview = !!preview.can_review;
    box.innerHTML = '<section class="project-timeclock-panel" aria-labelledby="project-timeclock-title">' +
      '<header class="project-timeclock-head"><h4 id="project-timeclock-title">' +
      esc(t("project-timeclock-title", "Timeclock daily hours from linked Tasks")) + "</h4>" +
      '<p class="project-report-meta">' + esc(t("project-timeclock-hint",
        "Only confirmed workdays with an explicit linked activity are included. Open shifts, breaks and unassigned time stay out of Project.")) + "</p></header>" +
      '<div class="project-timeclock-actions">' +
      '<button type="button" class="btn-secondary" id="project-timeclock-refresh">' +
      esc(t("project-timeclock-refresh", "Refresh preview")) + "</button>" +
      (canReview ? '<button type="button" class="btn-primary" id="project-timeclock-apply"' + applyDisabled + ">" +
        esc(t("project-timeclock-apply", "Apply confirmed hours once")) + "</button>" : "") +
      "</div>" +
      '<div id="project-timeclock-feedback" class="project-tracking-status" role="status" aria-live="polite" aria-atomic="true"></div>' +
      renderRows(rows) +
      renderReviewLists(preview) +
      "</section>";
    var refreshButton = document.getElementById("project-timeclock-refresh");
    if (refreshButton) refreshButton.addEventListener("click", function () { refreshAll(); });
    var applyButton = document.getElementById("project-timeclock-apply");
    if (applyButton) applyButton.addEventListener("click", function () { applyHours(preview); });
    var linkButton = document.getElementById("project-timeclock-link-confirm");
    if (linkButton) linkButton.addEventListener("click", function () { confirmLink(preview); });
    if (pendingNotice) {
      feedback(pendingNotice.message, pendingNotice.tone);
      pendingNotice = null;
    }
  }
  function loadPreview() {
    var box = container();
    var projectKey = projectId();
    if (!box || !projectKey) return;
    var seq = ++renderSeq;
    box.innerHTML = '<div class="empty-state-inline" role="status">' +
      esc(t("project-timeclock-loading", "Loading Timeclock workdays…")) + "</div>";
    function showRetry(data) {
      if (seq !== renderSeq || box !== container() || projectId() !== projectKey) return;
      var message = issueText(data, t("project-timeclock-load-failed", "Could not load Timeclock workdays. Retry the preview."));
      box.innerHTML = '<div class="project-timeclock-error" role="alert">' + esc(message) +
        ' <button type="button" class="btn-secondary" id="project-timeclock-retry">' +
        esc(t("project-timeclock-refresh", "Refresh preview")) + "</button></div>";
      document.getElementById("project-timeclock-retry").addEventListener("click", loadPreview);
    }
    apiJson("/api/projects/" + encodeURIComponent(projectKey) + "/timeclock-actuals", "GET").then(function (result) {
      if (seq !== renderSeq || box !== container() || projectId() !== projectKey) return;
      if (!result.ok || !result.data || result.data.project_id !== projectKey ||
          !Number.isSafeInteger(result.data.revision) || result.data.revision < 0) return showRetry(result.data);
      renderPreview(result.data);
    }).catch(function () { showRetry(null); });
  }
  function reloadProjectThenOpen(taskId) {
    var projectKey = projectId();
    if (!projectKey) return;
    var box = container();
    if (typeof window.loadProjectData === "function") {
      Promise.resolve(window.loadProjectData(projectKey)).then(function () {
        if (!box || box !== container() || projectId() !== projectKey) return;
        if (window.ProjectTrackingActuals && typeof window.ProjectTrackingActuals.open === "function") {
          window.ProjectTrackingActuals.open(taskId || activeTaskId, true);
        } else {
          loadPreview();
        }
      }).catch(function (error) {
        if (!box || box !== container() || projectId() !== projectKey) return;
        feedback((error && error.message) || String(error), "error");
        loadPreview();
      });
      return;
    }
    loadPreview();
  }
  function refreshAll() {
    pendingNotice = null;
    reloadProjectThenOpen(activeTaskId);
  }
  function applyHours(preview) {
    var projectKey = projectId();
    if (!projectKey || projectKey !== preview.project_id) return;
    var statusInput = document.getElementById("project-actuals-status");
    var statusDate = statusInput ? String(statusInput.value || "").trim() : "";
    var body = {};
    if (statusDate) body.status_date = statusDate;
    var origin = container();
    var requestSeq = renderSeq;
    body.base_revision = preview.revision;
    var button = document.getElementById("project-timeclock-apply");
    if (button) button.disabled = true;
    feedback(t("project-timeclock-applying", "Applying confirmed Timeclock hours…"), "info");
    apiJson("/api/projects/" + encodeURIComponent(projectKey) + "/timeclock-actuals/apply", "POST", body).then(function (result) {
      if (requestSeq !== renderSeq || origin !== container() || projectId() !== projectKey) return;
      if (!result.ok || !result.data || result.data.durable === false) {
        var conflict = result.status === 409 || (result.data && result.data.code === "revision_conflict");
        var message = conflict && typeof window.projectConflictMessage === "function"
          ? window.projectConflictMessage(result.data)
          : issueText(result.data, t("project-timeclock-apply-failed", "Could not apply Timeclock hours; the project is unchanged."));
        feedback(message, "error");
        announce(message, "error");
        if (conflict) requireRefresh();
        else if (button) button.disabled = false;
        return;
      }
      if (result.data.project) window.currentProjectData = result.data.project;
      if (result.data.idempotent) {
        var replayMessage = t("project-timeclock-already-applied",
          "Already applied: {skipped} confirmed contribution(s) were skipped and zero hours were added.",
          { skipped: Number(result.data.skipped_count || 0) });
        feedback(replayMessage, "success");
        announce(replayMessage, "success");
        if (button) button.disabled = false;
        return;
      }
      var message = t("project-timeclock-applied",
        "Applied {applied} confirmed contribution(s); {skipped} already up to date.",
        { applied: Number(result.data.applied_count || 0), skipped: Number(result.data.skipped_count || 0) });
      pendingNotice = { message: message, tone: "success" };
      announce(message, "success");
      reloadProjectThenOpen(activeTaskId);
    }).catch(function (error) {
      if (requestSeq !== renderSeq || origin !== container() || projectId() !== projectKey) return;
      var message = (error && error.message) || String(error);
      feedback(message, "error");
      announce(message, "error");
      if (button) button.disabled = false;
    });
  }
  function confirmLink(preview) {
    var projectKey = projectId();
    if (!projectKey || projectKey !== preview.project_id) return;
    var sourceInput = document.getElementById("project-timeclock-source-task");
    var activitySelect = document.getElementById("project-timeclock-activity");
    var sourceTaskId = sourceInput ? String(sourceInput.value || "").trim() : "";
    var activityId = activitySelect ? String(activitySelect.value || "").trim() : "";
    if (!sourceTaskId || !activityId) {
      feedback(t("project-timeclock-link-required", "Enter the Tasks record ID and choose a Project activity."), "error");
      return;
    }
    var body = { source_task_id: sourceTaskId, activity_id: activityId };
    var origin = container();
    var requestSeq = renderSeq;
    body.base_revision = preview.revision;
    feedback(t("project-timeclock-linking", "Confirming link…"), "info");
    apiJson("/api/projects/" + encodeURIComponent(projectKey) + "/timeclock-links", "POST", body).then(function (result) {
      if (requestSeq !== renderSeq || origin !== container() || projectId() !== projectKey) return;
      if (!result.ok || !result.data || result.data.durable === false) {
        var conflict = result.status === 409 || (result.data && result.data.code === "revision_conflict");
        var message = conflict && typeof window.projectConflictMessage === "function"
          ? window.projectConflictMessage(result.data)
          : issueText(result.data, t("project-timeclock-link-failed", "Could not confirm the link."));
        if (conflict) requireRefresh();
        feedback(message, "error");
        return;
      }
      if (result.data.project) window.currentProjectData = result.data.project;
      var message = result.data.idempotent
        ? t("project-timeclock-link-reused", "The verified link was already active.")
        : t("project-timeclock-link-saved", "Link confirmed. The preview will include this Tasks record.");
      pendingNotice = { message: message, tone: "success" };
      announce(message, "success");
      reloadProjectThenOpen(activeTaskId);
    }).catch(function (error) {
      if (requestSeq !== renderSeq || origin !== container() || projectId() !== projectKey) return;
      feedback((error && error.message) || String(error), "error");
    });
  }
  function mount(selectedTaskId) {
    activeTaskId = selectedTaskId ||
      (typeof window.ProjectTaskSheet !== "undefined" && window.ProjectTaskSheet &&
        typeof window.ProjectTaskSheet.selectedTask === "function" &&
        window.ProjectTaskSheet.selectedTask() ? window.ProjectTaskSheet.selectedTask().id : null) ||
      (tasks()[0] ? tasks()[0].id : null);
    loadPreview();
  }

  window.ProjectTrackingTimeclock = {
    mount: mount,
    refresh: loadPreview
  };
})(window, document);
