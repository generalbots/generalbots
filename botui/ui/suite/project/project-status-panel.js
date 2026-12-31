"use strict";
// #3509 — milestones, linked tasks and blockers in one status panel. Marking a
// project complete is a preview: open child tasks are listed with links and the
// write happens only after acknowledgement.
(function (window) {
  var PANEL_ID = "project-status-panel";
  var state = { pendingStatus: "", open: [], source: null };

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
      .replace(/"/g, "&quot;");
  }

  function tasks() {
    return Array.isArray(window.currentTasks) ? window.currentTasks : [];
  }

  function project() {
    return window.currentProjectData || null;
  }

  function loaded() {
    return typeof window.projectIsLoaded === "function" && window.projectIsLoaded();
  }

  function dateOf(value) {
    if (!value) return "";
    return String(value).slice(0, 10);
  }

  function isOpen(task) {
    var pct = task.percent_complete != null ? task.percent_complete : (task.percentComplete || 0);
    var status = String(task.status || "").toLowerCase();
    return pct < 100 && status !== "completed" && status !== "done";
  }

  function isMilestone(task) {
    return !!task.is_milestone || String(task.task_type || "").toLowerCase() === "milestone";
  }

  function dependencies(task) {
    return Array.isArray(task.dependencies) ? task.dependencies : [];
  }

  function progressOf(task) {
    var pct = task && (task.percent_complete != null ? task.percent_complete : task.percentComplete);
    return Math.max(0, Math.min(100, Number(pct) || 0));
  }

  function linkTypeOf(dep) {
    var key = String(dep && (dep.dependency_type || dep.dependencyType || "finish_to_start"))
      .trim().toLowerCase().replace(/[\s-]+/g, "_");
    if (key === "ss" || key === "startstart") return "start_to_start";
    if (key === "ff" || key === "finishfinish") return "finish_to_finish";
    if (key === "sf" || key === "startfinish") return "start_to_finish";
    return "finish_to_start";
  }

  /* Classify each link as upcoming, satisfied or actually blocking. A
   * start-to-start link is satisfied once its predecessor has started, even
   * while both tasks are still open. */
  function dependencyState(task, predecessor, dep) {
    if (!task || !predecessor) return null;
    if (!isOpen(task)) return { state: "satisfied", reason: "task-complete" };
    var type = linkTypeOf(dep);
    var predPct = progressOf(predecessor);
    var taskPct = progressOf(task);
    var predDone = !isOpen(predecessor);
    if (predDone) return { state: "satisfied", reason: "predecessor-complete" };
    if (type === "start_to_start" || type === "start_to_finish") {
      if (predPct > 0) return { state: "satisfied", reason: "predecessor-started" };
      if (taskPct > 0) return { state: "blocking", reason: "successor-started-before-predecessor" };
      return { state: "upcoming", reason: "predecessor-not-started" };
    }
    if (taskPct > 0 || predPct > 0) {
      return { state: "blocking", reason: "predecessor-not-finished" };
    }
    return { state: "upcoming", reason: "predecessor-not-started" };
  }

  function linkAudit(projectTasks) {
    var byId = {};
    projectTasks.forEach(function (task) { byId[task.id] = task; });
    var out = [];
    projectTasks.forEach(function (task) {
      dependencies(task).forEach(function (dep) {
        var predecessor = byId[dep.predecessor_id || dep.id];
        if (!predecessor) return;
        var status = dependencyState(task, predecessor, dep);
        if (!status) return;
        out.push({
          task: task,
          blockedBy: predecessor,
          type: linkTypeOf(dep),
          lag: dep.lag_days != null ? dep.lag_days : (dep.lagDays || 0),
          state: status.state,
          reason: status.reason,
        });
      });
    });
    return out;
  }

  function blockers(projectTasks) {
    return linkAudit(projectTasks).filter(function (row) {
      return row.state === "blocking";
    });
  }

  function inspectTask(projectTasks, taskId, options) {
    var list = Array.isArray(projectTasks) ? projectTasks : [];
    var wanted = String(taskId);
    var task = list.find(function (item) { return String(item.id) === wanted; });
    if (!task) return null;
    var projectData = project() || {};
    var projectSettings = projectData.settings || {};
    var links = linkAudit(list);
    var mine = links.filter(function (row) { return row.task === task; });
    var scheduleApi = window.GBProjectSchedule;
    var schedule = scheduleApi && typeof scheduleApi.schedule === "function"
      ? scheduleApi.schedule(list, Object.assign({
          working_days: projectSettings.working_days || projectSettings.workingDays || undefined,
          holidays: projectSettings.holidays,
          working_windows: projectSettings.working_windows || projectSettings.workingWindows,
          calendar_exceptions: projectSettings.calendar_exceptions || projectSettings.calendarExceptions,
          hours_per_day: projectSettings.hours_per_day,
          project_start: (projectData && (projectData.start_date || projectData.startDate)) || undefined,
          project_finish: (projectData && (projectData.end_date || projectData.endDate)) || undefined,
          schedule_direction: projectSettings.schedule_direction || projectSettings.scheduleDirection,
        }, options || {})) : null;
    var row = schedule && schedule.tasks ? schedule.tasks[wanted] : null;
    var calendar = schedule && schedule.calendar ? schedule.calendar : null;
    var drivingLink = null;
    var drivingNeed = null;
    if (row && schedule && calendar) {
      mine.forEach(function (item) {
        var predRow = schedule.tasks[String(item.blockedBy.id)];
        if (!predRow) return;
        var lag = Number(item.lag) || 0;
        var span = Math.max(0, Math.round(Number(row.durationDays) || 0) - 1);
        var need;
        if (item.type === "start_to_start") {
          need = calendar.shift(predRow.earlyStart, lag);
        } else if (item.type === "finish_to_finish") {
          need = calendar.shift(calendar.shift(predRow.earlyFinish, lag), -span);
        } else if (item.type === "start_to_finish") {
          need = calendar.shift(calendar.shift(predRow.earlyStart, lag), -span);
        } else {
          var fsOffset = (Number(row.durationDays) || 0) > 0 ? 1 : 0;
          need = calendar.shift(predRow.earlyFinish, fsOffset + lag);
        }
        if (need === row.earlyStart && (drivingNeed == null || need > drivingNeed)) {
          drivingNeed = need;
          drivingLink = item;
        }
      });
    }
    if (!drivingLink) {
      drivingLink = mine.find(function (item) { return item.state === "blocking"; }) ||
        mine.find(function (item) { return row && row.isCritical; }) || null;
    }
    var descendants = {};
    var queue = [wanted];
    while (queue.length) {
      var current = queue.shift();
      list.forEach(function (item) {
        var id = String(item.id);
        if (descendants[id]) return;
        dependencies(item).forEach(function (dep) {
          if (String(dep.predecessor_id || dep.id) !== current) return;
          descendants[id] = true;
          queue.push(id);
        });
      });
    }
    var downstream = list.filter(function (item) {
      return isMilestone(item) && isOpen(item) && item.id !== task.id && descendants[String(item.id)];
    }).map(function (item) {
      var dates = schedule && schedule.tasks ? schedule.tasks[String(item.id)] : null;
      return {
        id: item.id,
        name: item.name || item.title || item.id,
        date: dates ? dates.earlyFinishDate : dateOf(item.end_date || item.endDate),
        delayedByTask: !!(row && dates && row.isCritical && dates.isCritical),
      };
    });
    var calUid = task.calendar_uid != null ? task.calendar_uid
      : (task.calendarUid != null ? task.calendarUid
        : (task.meta && task.meta.calendar_uid != null ? task.meta.calendar_uid
          : (task.meta && task.meta.calendarUid != null ? task.meta.calendarUid : null)));
    var projectUid = projectSettings.source_calendar_uid != null
      ? projectSettings.source_calendar_uid : projectSettings.sourceCalendarUid;
    var calendars = Array.isArray(projectSettings.calendars) ? projectSettings.calendars : [];
    var chosenUid = calUid != null ? calUid : projectUid;
    var calendarRow = calendars.find(function (entry) { return entry && entry.uid === chosenUid; }) || null;
    var calendarName = calendarRow && calendarRow.name
      ? calendarRow.name
      : (calUid == null && projectSettings.source_calendar_name
        ? projectSettings.source_calendar_name
        : (calUid != null ? t("project-task-calendar-task", "Task calendar {uid}", { uid: calUid })
          : t("project-task-calendar-project", "Project calendar")));
    var taskMode;
    var isManual = task.is_manual === true || task.isManual === true;
    if (isManual) taskMode = "manual";
    else if (window.GBProjectCalendar && typeof window.GBProjectCalendar.taskMode === "function") {
      taskMode = window.GBProjectCalendar.taskMode(task);
    } else {
      taskMode = task.task_mode || task.taskMode || "auto";
    }
    return {
      taskId: task.id,
      taskName: task.name || task.title || String(task.id),
      drivingPredecessor: drivingLink ? {
        id: drivingLink.blockedBy.id,
        name: drivingLink.blockedBy.name || drivingLink.blockedBy.title || drivingLink.blockedBy.id,
        type: drivingLink.type,
        lag: drivingLink.lag,
        state: drivingLink.state,
        reason: drivingLink.reason,
      } : null,
      restriction: {
        taskMode: taskMode,
        constraintType: task.constraint_type || task.constraintType || task.constraint || "as_soon_as_possible",
        constraintDate: dateOf(task.constraint_date || task.constraintDate),
        deadline: dateOf(task.deadline),
        fixed: !!(row && (taskMode === "manual" || row.isCritical)),
      },
      calendar: (calUid != null ? "task:" : "project:") + (chosenUid != null ? chosenUid : "default"),
      calendarName: calendarName,
      scheduledStart: row ? row.earlyStartDate : dateOf(task.start_date || task.startDate),
      scheduledFinish: row ? row.earlyFinishDate : dateOf(task.end_date || task.endDate),
      remainingFloat: row ? row.totalFloatDays : null,
      negativeFloat: !!(row && row.negativeFloat),
      conflicts: sampleableConflicts(schedule, wanted),
      dependencies: mine,
      blockers: schedule && Array.isArray(schedule.blockers)
        ? schedule.blockers.filter(function (item) { return String(item.task_id) === wanted; })
        : [],
      downstreamMilestones: downstream,
    };
  }
  function sampleableConflicts(schedule, taskId) {
    if (!schedule || !Array.isArray(schedule.conflicts)) return [];
    return schedule.conflicts.filter(function (row) { return String(row.task_id) === String(taskId); });
  }

  // The panel and the Chat handoff share this selector, so it must only return
  // an item that is really the "next milestone".
  // - candidates are open milestones: completed/done or 100% milestones never
  //   qualify, and a regular task is never promoted to a milestone;
  // - a past-due milestone is not upcoming, so only dates from today on count;
  // - date order: nearest due date first, then undated milestones (the panel
  //   shows "No date" for those);
  // - ties (same date, or both undated) break by id and then name, so the
  //   winner is deterministic for the same task list.
  function nextMilestone(projectTasks) {
    var today = dateOf(new Date().toISOString());
    var milestones = projectTasks.filter(isMilestone).filter(isOpen).filter(function (task) {
      var due = dateOf(task.end_date || task.endDate);
      return !due || due >= today;
    });
    milestones.sort(function (a, b) {
      var dueA = dateOf(a.end_date || a.endDate);
      var dueB = dateOf(b.end_date || b.endDate);
      if (dueA && dueB && dueA !== dueB) return dueA < dueB ? -1 : 1;
      if (dueA && !dueB) return -1;
      if (!dueA && dueB) return 1;
      var idA = milestoneId(a);
      var idB = milestoneId(b);
      if (idA !== idB) return idA < idB ? -1 : 1;
      return String(a.name || a.title || "").localeCompare(String(b.name || b.title || ""));
    });
    return milestones[0] || null;
  }

  function milestoneId(task) {
    return task && task.id != null ? String(task.id) : "";
  }

  // The Chat draft must describe the blockers of the milestone that is on
  // screen. Capture its ids and the task revision so a reload or a project
  // switch between render and click cannot silently retarget the draft.
  function taskRevision(projectTasks) {
    return projectTasks.map(function (task) {
      return [task.id, task.status,
        task.percent_complete != null ? task.percent_complete : "",
        dateOf(task.end_date || task.endDate),
        dependencies(task).map(function (dep) {
          return dep.predecessor_id || dep.id || "";
        }).join(",")].join(":");
    }).join("|");
  }

  function chatSource() {
    var current = project();
    var milestone = nextMilestone(tasks());
    var id = milestoneId(milestone);
    if (!loaded() || !current || !window.currentProjectId) return null;
    if (!milestone || !isMilestone(milestone) || !id) return null;
    return {
      projectId: String(window.currentProjectId),
      projectName: current.name || current.title || "",
      milestoneId: id,
      milestoneName: milestone.name || milestone.title || id,
      revision: taskRevision(tasks()),
    };
  }

  function sameSource(snapshot) {
    if (!snapshot) return false;
    var current = chatSource();
    return !!current && current.projectId === snapshot.projectId &&
      current.milestoneId === snapshot.milestoneId &&
      current.revision === snapshot.revision;
  }

  function ensurePanel() {
    var panel = document.getElementById(PANEL_ID);
    if (panel) return panel;
    var main = document.querySelector(".project-main");
    if (!main) return null;
    panel = document.createElement("section");
    panel.id = PANEL_ID;
    panel.className = "project-status-panel";
    panel.setAttribute("role", "region");
    panel.setAttribute("aria-live", "polite");
    // #4828 — keep the Gantt view ahead of the status panels in the main
    // scroll column; panels below it scroll with the page instead of
    // consuming the views' height.
    main.appendChild(panel);
    return panel;
  }

  function taskButton(task, kind) {
    return '<button type="button" class="project-status-task" data-project-task="' +
      esc(task.id) + '">' + esc(task.name || task.title || task.id) + "</button>" +
      (kind ? ' <span class="project-status-kind">' + esc(kind) + "</span>" : "");
  }

  function render() {
    if (!loaded()) return;
    var panel = ensurePanel();
    if (!panel) return;
    var projectTasks = tasks();
    var milestone = nextMilestone(projectTasks);
    state.source = chatSource();
    var linked = projectTasks.filter(function (task) { return dependencies(task).length; });
    var blocked = blockers(projectTasks);
    var open = projectTasks.filter(isOpen);
    var blockedHtml = blocked.length
      ? '<ul class="project-status-list">' + blocked.slice(0, 6).map(function (row) {
        return "<li>" + taskButton(row.task) + " ← " + esc(row.blockedBy.name || row.blockedBy.title || "") + "</li>";
      }).join("") + "</ul>"
      : '<p class="project-status-empty">' + esc(t("project-blockers-none", "No blocked tasks.")) + "</p>";
    panel.innerHTML =
      '<div class="project-status-head">' +
      '<h2>' + esc(t("project-status-panel-title", "Project status")) + "</h2>" +
      '<p>' + esc((project() && (project().name || project().title)) || "") + "</p></div>" +
      '<div class="project-status-grid">' +
      '<section><h3>' + esc(t("project-next-milestone", "Next milestone")) + "</h3>" +
      (milestone
        ? '<p>' + taskButton(milestone) + "</p><p class=\"project-status-meta\">" +
          esc(dateOf(milestone.end_date || milestone.endDate) || t("project-no-date", "No date")) + "</p>"
        : '<p class="project-status-empty">' + esc(t("project-no-milestone", "No upcoming milestone.")) + "</p>") +
      "</section>" +
      '<section><h3>' + esc(t("project-linked-tasks", "Linked tasks")) + "</h3>" +
      (linked.length
        ? '<ul class="project-status-list">' + linked.slice(0, 6).map(function (task) {
          return "<li>" + taskButton(task) + "</li>";
        }).join("") + "</ul>"
        : '<p class="project-status-empty">' + esc(t("project-no-linked-tasks", "No tasks are linked by a dependency yet.")) + "</p>") +
      "</section>" +
      '<section class="project-status-blockers"><h3>' + esc(t("project-blockers", "Blockers")) + "</h3>" +
      blockedHtml +
      '<button type="button" class="btn-secondary project-blockers-chat" data-blockers-chat>' +
      esc(t("project-blockers-chat", "Summarize the blockers for this milestone")) +
      (milestone ? ": " + esc(milestone.name || milestone.title || milestone.id) : "") +
      "</button></section>" +
      "</div>" +
      '<p class="project-status-counts">' + esc(t("project-status-counts",
        "{open} open · {done} complete · {total} total",
        { open: open.length, done: projectTasks.length - open.length, total: projectTasks.length })) + "</p>" +
      '<p class="project-status-feedback" role="status" aria-live="polite"></p>';
    panel.querySelectorAll("[data-project-task]").forEach(function (button) {
      button.addEventListener("click", function () {
        if (typeof window.showTaskDetail === "function") window.showTaskDetail(button.getAttribute("data-project-task"));
      });
    });
    var chatButton = panel.querySelector("[data-blockers-chat]");
    if (chatButton) chatButton.addEventListener("click", openBlockerChat);
  }

  function openBlockerChat() {
    var current = chatSource();
    var previous = state.source;
    if (!current) {
      // A project without a real milestone has nothing to summarize. If the
      // panel previously showed one, the selection changed under the click.
      feedback(previous
        ? t("project-blockers-stale", "The project changed. Select the milestone again.")
        : t("project-blockers-no-milestone", "Select a milestone before summarizing its blockers."), "error");
      return;
    }
    if (previous && (previous.projectId !== current.projectId ||
        previous.milestoneId !== current.milestoneId || previous.revision !== current.revision)) {
      feedback(t("project-blockers-stale", "The project changed. Select the milestone again."), "error");
      return;
    }
    var chat = window.GBEntityChat;
    if (!chat || typeof chat.handoff !== "function") {
      feedback(t("app-service-unavailable", "Service unavailable"), "error");
      return;
    }
    var result = chat.handoff(
      "project",
      t("project-blockers-context", "Project {project} · milestone {milestone}", {
        project: current.projectName || "—",
        milestone: current.milestoneName || "—",
      }),
      t("project-blockers-question", "Summarize the blockers for this milestone. Use only this project and its tasks."),
      {
        scope: {
          projectId: current.projectId,
          milestoneId: current.milestoneId,
          revision: current.revision,
        },
        checkAccess: function () { return sameSource(current); },
      }
    );
    if (!result || result.ok !== true) {
      feedback((result && result.reason) ||
        t("project-blockers-stale", "The project changed. Select the milestone again."), "error");
      return;
    }
    // handoff only stages a draft: the person still edits and presses Send.
    feedback(t("entity-chat-handed-off", "Added to Chat as a draft. Nothing is sent from here."), "success");
  }

  function feedback(message, tone) {
    var panel = ensurePanel();
    var node = panel && panel.querySelector(".project-status-feedback");
    if (!node) return;
    node.textContent = message || "";
    node.setAttribute("data-tone", tone || "info");
  }

  function previewComplete() {
    var panel = ensurePanel();
    if (!panel) return false;
    var open = tasks().filter(isOpen);
    state.pendingStatus = "completed";
    state.open = open;
    var host = panel.querySelector(".project-complete-preview");
    if (!host) {
      host = document.createElement("div");
      host.className = "project-complete-preview";
      host.setAttribute("role", "alertdialog");
      host.setAttribute("aria-label", t("project-complete-preview-title", "Open tasks before completing"));
      panel.appendChild(host);
    }
    host.hidden = false;
    host.innerHTML =
      '<p class="project-complete-title">' + esc(t("project-complete-preview-title", "Open tasks before completing")) + "</p>" +
      '<p class="project-complete-hint">' + esc(t("project-complete-preview-hint",
        "These tasks are still open. Completing the project does not close them.")) + "</p>" +
      (open.length
        ? '<ul class="project-status-list">' + open.map(function (task) { return "<li>" + taskButton(task) + "</li>"; }).join("") + "</ul>"
        : '<p class="project-status-empty">' + esc(t("project-complete-no-open", "No open tasks.")) + "</p>") +
      '<div class="project-complete-actions">' +
      '<button type="button" class="btn-primary" data-complete-apply>' + esc(t("project-complete-apply", "Mark complete")) + "</button>" +
      '<button type="button" class="btn-secondary" data-complete-cancel>' + esc(t("action-cancel", "Cancel")) + "</button>" +
      "</div>";
    host.querySelectorAll("[data-project-task]").forEach(function (button) {
      button.addEventListener("click", function () {
        if (typeof window.showTaskDetail === "function") window.showTaskDetail(button.getAttribute("data-project-task"));
      });
    });
    host.querySelector("[data-complete-cancel]").addEventListener("click", function () {
      state.pendingStatus = "";
      state.open = [];
      host.hidden = true;
      feedback(t("project-status-cancelled", "Status change cancelled. Nothing was saved."), "info");
      resetSelect();
    });
    host.querySelector("[data-complete-apply]").addEventListener("click", function () { writeStatus("completed"); });
    return true;
  }

  function resetSelect() {
    var select = document.getElementById("project-status-select");
    if (select && project()) select.value = String(project().status || "active").toLowerCase();
  }

  function writeStatus(status) {
    if (!loaded()) return;
    var id = window.currentProjectId;
    if (!id) return;
    var body = { status: status };
    var revision = project() && project().revision;
    if (revision != null && isFinite(Number(revision))) body.base_revision = Number(revision);
    feedback(t("project-status-saving", "Saving the new status…"), "info");
    fetch("/api/projects/" + encodeURIComponent(id) + "/status", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      credentials: "same-origin",
      body: JSON.stringify(body),
    })
      .then(function (response) {
        if (!response.ok) {
          return response.text().then(function (text) {
            var data = null;
            try { data = text ? JSON.parse(text) : null; } catch (error) { data = null; }
            var conflict = typeof window.projectIsConflict === "function"
              ? window.projectIsConflict(response.status, data)
              : response.status === 409;
            if (conflict && typeof window.projectConflictMessage === "function") {
              throw new Error(window.projectConflictMessage(data));
            }
            throw new Error((data && data.error) || ("HTTP " + response.status));
          });
        }
        state.pendingStatus = "";
        state.open = [];
        var host = document.querySelector(".project-complete-preview");
        if (host) host.hidden = true;
        feedback(t("project-status-saved", "Status saved. Reloading the project…"), "success");
        return window.loadProjectData(id);
      })
      .catch(function (error) {
        resetSelect();
        feedback(t("project-status-rejected", "The status change was rejected: {error}. The project and its tasks are unchanged.", { error: error.message }), "error");
      });
  }

  function requestStatus(status) {
    if (!loaded() || !status) return false;
    var current = String((project() && project().status) || "").toLowerCase();
    if (status === current) {
      resetSelect();
      return true;
    }
    if (status === "completed") {
      previewComplete();
      return true;
    }
    state.pendingStatus = status;
    writeStatus(status);
    return true;
  }

  document.addEventListener("keydown", function (event) {
    if (event.key !== "Escape") return;
    var host = document.querySelector(".project-complete-preview");
    if (host && !host.hidden) {
      state.pendingStatus = "";
      host.hidden = true;
      resetSelect();
      feedback(t("project-status-cancelled", "Status change cancelled. Nothing was saved."), "info");
    }
  });

  window.ProjectStatusPanel = {
    render: render,
    requestStatus: requestStatus,
    nextMilestone: nextMilestone,
    blockers: blockers,
    linkAudit: linkAudit,
    inspectTask: inspectTask,
  };
})(window);
