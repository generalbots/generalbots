"use strict";
// #3509 — milestones, linked tasks and blockers in one status panel. Marking a
// project complete is a preview: open child tasks are listed with links and the
// write happens only after acknowledgement.
(function (window) {
  var PANEL_ID = "project-status-panel";
  var state = { pendingStatus: "", open: [] };

  function t(key, fallback, params) {
    return typeof window.gbT === "function" ? window.gbT(key, fallback, params) : fallback;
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

  function blockers(projectTasks) {
    var byId = {};
    projectTasks.forEach(function (task) { byId[task.id] = task; });
    var out = [];
    projectTasks.forEach(function (task) {
      dependencies(task).forEach(function (dep) {
        var predecessor = byId[dep.predecessor_id || dep.id];
        if (!predecessor) return;
        if (isOpen(predecessor) && isOpen(task)) out.push({ task: task, blockedBy: predecessor });
      });
    });
    return out;
  }

  function nextMilestone(projectTasks) {
    var today = new Date().toISOString().slice(0, 10);
    var milestones = projectTasks.filter(isMilestone).filter(function (task) {
      return !dateOf(task.end_date || task.endDate) || dateOf(task.end_date || task.endDate) >= today;
    });
    milestones.sort(function (a, b) {
      return dateOf(a.end_date || a.endDate).localeCompare(dateOf(b.end_date || b.endDate));
    });
    if (milestones.length) return milestones[0];
    var upcoming = projectTasks.filter(isOpen).sort(function (a, b) {
      return dateOf(a.end_date || a.endDate).localeCompare(dateOf(b.end_date || b.endDate));
    });
    return upcoming[0] || null;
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
    var views = main.querySelector(".project-views");
    if (views && views.parentNode) views.parentNode.insertBefore(panel, views);
    else main.appendChild(panel);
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
      esc(t("project-blockers-chat", "Summarize the blockers for this milestone")) + "</button></section>" +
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
    if (!window.GBEntityChat || typeof window.GBEntityChat.open !== "function") return;
    if (!loaded()) return;
    var current = project();
    var milestone = nextMilestone(tasks());
    window.GBEntityChat.open({
      app: "project",
      title: t("project-blockers-chat", "Summarize the blockers for this milestone"),
      context: {
        label: t("project-blockers-context", "Project {project} · milestone {milestone}", {
          project: (current && (current.name || current.title)) || "—",
          milestone: (milestone && (milestone.name || milestone.title)) || "—",
        }),
      },
      question: t("project-blockers-question", "Summarize the blockers for this milestone. Use only this project and its tasks."),
      placeholder: t("project-blockers-placeholder", "Ask about the blockers in this project"),
      resolve: function () {
        return loaded() && window.currentProjectId
          ? { allowed: true }
          : { allowed: false, message: t("project-blockers-stale", "The project changed, so the draft was not created.") };
      },
    });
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
    feedback(t("project-status-saving", "Saving the new status…"), "info");
    fetch("/api/projects/" + encodeURIComponent(id) + "/status", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      credentials: "same-origin",
      body: JSON.stringify({ status: status }),
    })
      .then(function (response) {
        if (!response.ok) throw new Error("HTTP " + response.status);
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

  window.ProjectStatusPanel = { render: render, requestStatus: requestStatus };
})(window);
