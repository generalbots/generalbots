
(function (app) {
  "use strict";
  if (app._modules && app._modules.editor) return;
  const {
    APP, STATUSES, PRIORITIES, isServerPlanId, authHeaders,
    $, $$, uid, today, addDays, clamp, Store, View, renderKanban, renderGantt, renderList,
    markAllSaved, markSyncFailed, taskPayload, postPlanTask, serverTaskFromResponse,
    reconcileTaskIdentity, syncTaskToBackend, syncTaskDelete,
  } = app;

  function t(key, fallback, params) {
    return window.gbT ? window.gbT(key, fallback, params) : fallback;
  }

  function openTaskEditor(task) {
    const modal = $("#plan-modal-container");
    if (!modal) return;
    const previous = document.activeElement;
    const escape = value => String(value ?? "").replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/"/g, "&quot;");
    const tr = (key, fallback) => escape(window.gbT ? window.gbT(key, fallback) : fallback);
    modal.innerHTML = "";
    const prioOpts = PRIORITIES.map(function (p) { return '<option value="' + p.id + '"' + (task.priority === p.id ? " selected" : "") + '>' + escape(p.label) + '</option>'; }).join("");
    const stOpts = STATUSES.map(function (s) { return '<option value="' + s.id + '"' + (task.status === s.id ? " selected" : "") + '>' + escape(s.label) + '</option>'; }).join("");
    // #4487 — date inputs show the stored UTC civil day; this is stable across
    // negative/positive offsets and DST boundaries.
    const toDateInput = function (ts) {
      if (!ts) return "";
      if (typeof app.dateInputValue === "function") return app.dateInputValue(ts);
      const d = new Date(ts);
      if (isNaN(d.getTime())) return "";
      const pad = function (n) { return String(n).padStart(2, "0"); };
      return d.getUTCFullYear() + "-" + pad(d.getUTCMonth() + 1) + "-" + pad(d.getUTCDate());
    };
    modal.innerHTML = '<div class="plan-modal-backdrop" id="plan-modal-backdrop"></div>' +
      '<div class="plan-modal" role="dialog" aria-modal="true" aria-labelledby="plan-edit-heading">' +
        '<div class="plan-modal-header"><h3 id="plan-edit-heading" tabindex="-1" data-i18n="tasks-edit-task">' + tr("tasks-edit-task", "Edit Task") + '</h3><button class="plan-modal-close" id="plan-modal-close" aria-label="' + tr("action-close", "Close") + '" data-i18n-aria-label="action-close">×</button></div>' +
        '<div class="plan-modal-body">' +
          '<label><span data-i18n="label-title">' + tr("label-title", "Title") + '</span><input id="f-title" value="' + escape((task.title || "")) + '" /></label>' +
          '<label><span data-i18n="label-status">' + tr("label-status", "Status") + '</span><select id="f-status">' + stOpts + '</select></label>' +
          '<label><span data-i18n="label-priority">' + tr("label-priority", "Priority") + '</span><select id="f-priority">' + prioOpts + '</select></label>' +
          '<label><span data-i18n="tasks-assignee">' + tr("tasks-assignee", "Assignee") + '</span><input id="f-assignee" value="' + escape((task.assignee || "")) + '" /></label>' +
          '<label><span data-i18n="mail-dialog-start-date">' + tr("mail-dialog-start-date", "Start date") + '</span><input type="date" id="f-start" value="' + toDateInput(task.start) + '" /></label>' +
          '<label><span data-i18n="mail-dialog-end-date">' + tr("mail-dialog-end-date", "End date") + '</span><input type="date" id="f-end" value="' + toDateInput(task.end) + '" /></label>' +
          '<label><span><span data-i18n="goals-progress-label">' + tr("goals-progress-label", "Progress") + '</span> (%)</span><input type="number" min="0" max="100" id="f-progress" value="' + escape(task.progress || 0) + '" /></label>' +
          '<label><span data-i18n="contacts-field-tags">' + tr("contacts-field-tags", "Tags") + '</span><input id="f-tags" value="' + escape((task.tags || []).join(", ")) + '" /></label>' +
        '</div>' +
        '<div class="plan-modal-footer">' +
          '<button class="plan-btn plan-btn-secondary" id="plan-comment" aria-label="' + tr("tasks-comments-button", "Comments") + '" data-i18n-aria-label="tasks-comments-button">' + (window.GBIcons ? window.GBIcons.html("chat", 14) : tr("tasks-comments-button", "Comments")) + '</button>' +
          '<button class="plan-btn plan-btn-secondary" id="plan-cancel" data-i18n="action-cancel">' + (window.gbT ? window.gbT("action-cancel", "Cancel") : "Cancel") + '</button>' +
          '<button class="plan-btn plan-btn-primary" id="plan-save" data-i18n="action-save">' + (window.gbT ? window.gbT("action-save", "Save") : "Save") + '</button>' +
        '</div>' +
      '</div>';
    if (modal.dataset) modal.dataset.taskId = task.id;
    function close() {
      modal.innerHTML = "";
      if (previous && previous.isConnected) previous.focus({ preventScroll: true });
      if (modal.removeAttribute) modal.removeAttribute("data-task-id");
    }
    $("#plan-comment").onclick = function () { openPlanTaskComments(task.id, task.title || ""); };
    const dialog = modal.querySelector(".plan-modal");
    dialog.addEventListener("keydown", function (event) {
      if (event.key !== "Escape") return;
      event.stopPropagation();
      close();
    });
    $("#plan-edit-heading").focus({ preventScroll: true });
    $("#plan-modal-close").onclick = close;
    $("#plan-modal-backdrop").onclick = close;
    $("#plan-cancel").onclick = close;
    function inputToTime(value) {
      if (!value) return null;
      if (typeof app.parseDateInput === "function") {
        const parsed = app.parseDateInput(value, null);
        return parsed == null ? null : parsed;
      }
      const parts = value.split("-");
      const parsed = Date.UTC(Number(parts[0]), Number(parts[1]) - 1, Number(parts[2]), 12, 0, 0, 0);
      return isNaN(parsed) ? null : parsed;
    }
    $("#plan-save").onclick = function () {
      const parseDateInput = function (value, current) {
        if (!value) return current;
        if (current != null && toDateInput(current) === value) return current;
        const parsed = inputToTime(value);
        return parsed == null ? current : parsed;
      };
      const patch = {
        title: $("#f-title").value.trim() || task.title,
        status: $("#f-status").value,
        priority: $("#f-priority").value,
        assignee: $("#f-assignee").value.trim(),
        start: parseDateInput($("#f-start").value, task.start),
        end: parseDateInput($("#f-end").value, task.end),
        progress: clamp(parseInt($("#f-progress").value, 10) || 0, 0, 100),
        tags: $("#f-tags").value.split(",").map(function (s) { return s.trim(); }).filter(Boolean)
      };
      const previous = {
        title: task.title,
        status: task.status,
        priority: task.priority,
        assignee: task.assignee || "",
        start: task.start,
        end: task.end,
        progress: task.progress,
        tags: Array.isArray(task.tags) ? task.tags.slice() : []
      };
      Store.updateTask(task.id, patch);
      if (window.GBCollab && window.GBCollab.isConnected && window.GBCollab.isConnected()) {
        window.GBCollab.send("plan_update", { content: JSON.stringify(Object.assign({ type: "task", id: task.id }, patch)) });
      }
      const pending = syncTaskToBackend(Object.assign({ id: task.id }, patch), "update");
      close();
      Promise.resolve(pending).then(function (reconciled) {
        if (reconciled) return;
        Store.updateTask(task.id, previous);
        if (typeof app.planAlert === "function") {
          app.planAlert(t("plan-save-failed", "Could not save the task. The previous values were restored."));
        }
      });
    };
  }

  function promptNewTask(status) {
    const id = uid();
    const start = today();
    const task = {
      id: id,
      title: t("plan-new-task-default", "New task"),
      status: status || "todo",
      priority: "medium",
      start: start,
      end: addDays(start, 7),
      progress: 0,
      assignee: "",
      tags: []
    };
    Store.addTask(task);
    syncTaskToBackend(task, "create");
    openTaskEditor(task);
  }

  function render() {
    if (View.current === "kanban") renderKanban();
    else if (View.current === "gantt") renderGantt();
    else renderList();
  }

  function initViewTabs() {
    $$(".plan-view-tab").forEach(function (b) {
      b.addEventListener("click", function () {
        View.current = b.dataset.view;
        $$(".plan-view-tab").forEach(function (x) { x.classList.toggle("active", x === b); });
        render();
      });
    });
  }

  function initCollab() {
    if (!window.GBCollab || app._collabInitialized) return;
    app._collabInitialized = true;
    window.GBCollab.connect({
      app: APP,
      docId: String(Store.data.id),
      collaboratorsEl: $("#collaborators"),
      onEdit: function (msg) {
        if (!msg || !msg.content) return;
        try {
          const u = JSON.parse(msg.content);
          if (u.type === "task") Store.updateTask(u.id, u);
          else if (u.type === "status") Store.updateTask(u.id, { status: u.status });
        } catch (_) { window.gbLogError ? gbLogError(_, "onEdit") : console.error("onEdit", _); }
      }
    });
    app._cleanup.push(function () {
      if (typeof window.GBCollab.disconnect === "function") window.GBCollab.disconnect();
      app._collabInitialized = false;
    });
  }

  function initAuth() {
    if (window.GBAuthGuard) GBAuthGuard.injectLoginButton($("#gb-auth-button"));
  }


  async function showAlert(message) {
    if (typeof app.planAlert === "function") return app.planAlert(message);
    if (window.GBModal && typeof window.GBModal.alert === "function") return window.GBModal.alert(message);
    if (typeof window.alert === "function") window.alert(message);
    return undefined;
  }

  async function onAiAssist() {
    const promptText = t("plan-ai-prompt", "Describe what the AI should plan (for example, add QA steps):");
    const instruction = await (window.GBModal && typeof window.GBModal.prompt === "function"
      ? window.GBModal.prompt(promptText)
      : Promise.resolve(window.prompt ? window.prompt(promptText) : ""));
    if (!instruction) return;
    const aiBtn = $("#aiAssistBtn");
    if (aiBtn) { aiBtn.disabled = true; aiBtn.innerHTML = (window.GBIcons ? window.GBIcons.html("robot", 15) + " " : "") + "..."; }
    const context = JSON.stringify({ title: Store.data.title, tasks: Store.data.tasks });
    try {
      const res = await fetch("/api/plan/ai/assist", {
        method: "POST",
        headers: authHeaders(),
        credentials: "same-origin",
        body: JSON.stringify({ instruction: instruction, context: context })
      });
      const data = await res.json();
      if (data.ok && Array.isArray(data.suggestions) && data.suggestions.length) {
        const start = today();
        const end = addDays(start, 7);
        data.suggestions.forEach(function (s) {
          const id = uid();
          const task = {
            id: id,
            title: s.title || t("plan-new-task-default", "New task"),
            status: ["todo", "inprogress", "review", "done"].indexOf(s.status) >= 0 ? s.status : "todo",
            priority: ["low", "medium", "high", "urgent"].indexOf(s.priority) >= 0 ? s.priority : "medium",
            assignee: s.assignee || "",
            start: start,
            end: end,
            progress: 0,
            tags: []
          };
          Store.addTask(task);
          syncTaskToBackend(task, "create");
        });
        await showAlert(t("plan-ai-added", "{count} suggested task(s) added.", { count: data.suggestions.length }));
      } else {
        await showAlert(t("plan-ai-no-suggestions", "AI: no suggestions") + (data.error ? " (" + data.error + ")" : ""));
      }
    } catch (e) {
      console.error(e);
      await showAlert(t("plan-ai-failed", "Could not call the AI."));
    } finally {
      if (aiBtn) {
        aiBtn.disabled = false;
        aiBtn.innerHTML = (window.GBIcons ? window.GBIcons.html("robot", 15) + " " : "") + t("plan-ai-assist", "AI Assist");
      }
    }
  }

  function onExport() {
    const data = JSON.stringify(Store.data, null, 2);
    const blob = new Blob([data], { type: "application/json" });
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a");
    a.href = url;
    a.download = (Store.data.title || "plan").replace(/\s+/g, "_") + ".json";
    document.body.appendChild(a);
    a.click();
    document.body.removeChild(a);
    URL.revokeObjectURL(url);
  }

  function wireToolbar() {
    const aiBtn = $("#aiAssistBtn");
    if (aiBtn && aiBtn.getAttribute("data-plan-wired") !== "1") {
      aiBtn.setAttribute("data-plan-wired", "1");
      aiBtn.addEventListener("click", function () { onAiAssist(); });
    }

    const expBtn = $("#exportBtn");
    if (expBtn && expBtn.getAttribute("data-plan-wired") !== "1") {
      expBtn.setAttribute("data-plan-wired", "1");
      expBtn.addEventListener("click", function () { onExport(); });
    }

    const impBtn = $("#importBtn");
    if (impBtn && impBtn.getAttribute("data-plan-wired") !== "1") {
      impBtn.setAttribute("data-plan-wired", "1");
      let fileInput = $("#plan-import-input");
      if (!fileInput) {
        fileInput = document.createElement("input");
        fileInput.type = "file";
        fileInput.id = "plan-import-input";
        fileInput.accept = "application/json";
        fileInput.style.display = "none";
        (app.root || document.body).appendChild(fileInput);
        fileInput.addEventListener("change", function (ev) { app.onImportFile(ev); });
      }
      impBtn.addEventListener("click", function () { fileInput.click(); });
    }
  }

  function bindPlanCommentsBadge() {
    const btn = $("#commentsBtn");
    if (btn && window.GBCollabComments) {
      window.GBCollabComments.bindBadge(btn, {
        resourceType: "plan",
        resourceId: String(Store.data.id),
        includeChildren: true
      });
    }
  }

  app._modules.editor = true;
  Object.assign(app, {
    openTaskEditor,
    promptNewTask,
    render,
    initViewTabs,
    initCollab,
    initAuth,
    syncTaskToBackend,
    syncTaskDelete,
    taskPayload,
    postPlanTask,
    serverTaskFromResponse,
    reconcileTaskIdentity,
    markAllSaved,
    markSyncFailed,
    onAiAssist,
    onExport,
    wireToolbar,
    bindPlanCommentsBadge,
  });
})(window.__gbPlan);
