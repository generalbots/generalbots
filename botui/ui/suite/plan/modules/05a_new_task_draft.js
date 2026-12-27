/*
 * #3993 — New Task opens an unsaved draft.
 *
 * The board and the stored plan are only written when Save confirms the new
 * item; Cancel, the close button, a backdrop click and Escape leave both
 * untouched and issue no create or collaboration request. This module owns the
 * create path alone, so it does not race the editor used for existing items.
 */
(function (app) {
  "use strict";
  if (app._modules && app._modules.newTask) return;
  const { STATUSES, PRIORITIES, $, uid, today, clamp, Store } = app;

  const DRAFT_DAYS = 7;
  const state = { open: false, pending: false, committed: false, opener: null, keyHandler: null, draft: null };

  function eventTarget() {
    if (app.root && typeof app.root.addEventListener === "function") return app.root;
    return document;
  }

  function translated(key, fallback) { return window.gbT ? window.gbT(key, fallback) : fallback; }

  function escapeHtml(value) {
    return String(value == null ? "" : value)
      .replace(/&/g, "&amp;")
      .replace(/</g, "&lt;")
      .replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;");
  }

  function toDateInput(timestamp) {
    if (!timestamp) return "";
    if (typeof app.dateInputValue === "function") return app.dateInputValue(timestamp);
    const date = new Date(timestamp);
    if (isNaN(date.getTime())) return "";
    const pad = function (n) { return String(n).padStart(2, "0"); };
    return date.getUTCFullYear() + "-" + pad(date.getUTCMonth() + 1) + "-" + pad(date.getUTCDate());
  }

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

  // The draft exists only in memory: no Store call, no cache write and no fetch.
  function makeTaskDraft(status) {
    const start = typeof today === "function" ? today() : app.today();
    const end = typeof app.addDays === "function" ? app.addDays(start, DRAFT_DAYS) : app.addDays(start, DRAFT_DAYS);
    return {
      id: uid(),
      title: "",
      status: status || "todo",
      priority: "medium",
      assignee: "",
      start: start,
      end: end,
      progress: 0,
      tags: [],
      depends: []
    };
  }

  function options(list, selected) {
    return list.map(function (item) {
      return '<option value="' + escapeHtml(item.id) + '"' + (item.id === selected ? " selected" : "") + ">" + escapeHtml(item.label) + "</option>";
    }).join("");
  }

  function field(key, fallback, control) {
    return "<label><span data-i18n=\"" + key + "\">" + escapeHtml(translated(key, fallback)) + "</span>" + control + "</label>";
  }

  function openNewTaskDraft(status, opener) {
    const modal = $("#plan-modal-container");
    if (!modal) return null;
    if (state.open) {
      // Rapid double activation keeps the first draft instead of stacking two.
      const current = $("#f-title");
      if (current && current.focus) current.focus();
      return state.draft;
    }
    const draft = makeTaskDraft(status);
    state.open = true;
    state.pending = false;
    state.committed = false;
    state.draft = draft;
    state.opener = opener || document.activeElement || $("#newTaskBtn");
    modal.innerHTML =
      '<div class="plan-modal-backdrop" id="plan-newtask-backdrop"></div>' +
      '<div class="plan-modal" role="dialog" aria-modal="true" aria-labelledby="plan-newtask-heading">' +
        '<div class="plan-modal-header">' +
          '<h3 id="plan-newtask-heading">' + escapeHtml(translated("tasks-new-task", "New task")) + "</h3>" +
          '<button type="button" class="plan-modal-close" id="plan-newtask-close" style="min-width:44px;min-height:44px" aria-label="' + escapeHtml(translated("action-close", "Close")) + '" data-i18n-aria-label="action-close">×</button>' +
        "</div>" +
        '<div class="plan-modal-body">' +
          '<p class="plan-newtask-error" id="plan-newtask-error" role="status" aria-live="polite" style="margin:0;color:var(--danger);font-size:var(--id-text-xs)" hidden></p>' +
          field("label-title", "Title",
            '<input id="f-title" maxlength="200" placeholder="' + escapeHtml(translated("tasks-new-task-title-placeholder", "What needs to be done?")) + '" data-i18n-placeholder="tasks-new-task-title-placeholder" />') +
          field("label-status", "Status", '<select id="f-status">' + options(STATUSES, draft.status) + "</select>") +
          field("label-priority", "Priority", '<select id="f-priority">' + options(PRIORITIES, draft.priority) + "</select>") +
          field("tasks-assignee", "Assignee", '<input id="f-assignee" value="" />') +
          field("mail-dialog-start-date", "Start date", '<input type="date" id="f-start" value="' + escapeHtml(toDateInput(draft.start)) + '" />') +
          field("mail-dialog-end-date", "End date", '<input type="date" id="f-end" value="' + escapeHtml(toDateInput(draft.end)) + '" />') +
          field("goals-progress-label", "Progress", '<input type="number" min="0" max="100" id="f-progress" value="0" />') +
          field("contacts-field-tags", "Tags", '<input id="f-tags" value="" />') +
        "</div>" +
        '<div class="plan-modal-footer">' +
          '<button type="button" class="plan-btn plan-btn-secondary" id="plan-newtask-cancel" style="min-height:44px">' + escapeHtml(translated("action-cancel", "Cancel")) + "</button>" +
          '<button type="button" class="plan-btn plan-btn-primary" id="plan-newtask-create" style="min-height:44px">' + escapeHtml(translated("tasks-new-task-create", "Create task")) + "</button>" +
        "</div>" +
      "</div>";

    bind("#plan-newtask-close", cancel);
    bind("#plan-newtask-backdrop", cancel);
    bind("#plan-newtask-cancel", cancel);
    bind("#plan-newtask-create", submit);
    state.keyHandler = function (event) {
      if (!event || event.key !== "Escape") return;
      if (event.preventDefault) event.preventDefault();
      if (event.stopPropagation) event.stopPropagation();
      cancel();
    };
    eventTarget().addEventListener("keydown", state.keyHandler);
    const title = $("#f-title");
    if (title && title.focus) title.focus();
    return draft;
  }

  function bind(selector, handler) {
    const node = $(selector);
    if (node) node.addEventListener("click", handler);
  }

  function readDraft() {
    const draft = state.draft || makeTaskDraft("todo");
    const value = function (selector) { const node = $(selector); return node ? node.value : ""; };
    const start = value("#f-start") ? inputToTime(value("#f-start")) : draft.start;
    const end = value("#f-end") ? inputToTime(value("#f-end")) : draft.end;
    return {
      id: draft.id,
      title: String(value("#f-title") || "").trim(),
      status: value("#f-status") || draft.status,
      priority: value("#f-priority") || draft.priority,
      assignee: String(value("#f-assignee") || "").trim(),
      start: start == null ? draft.start : start,
      end: end == null ? draft.end : end,
      progress: clamp(parseInt(value("#f-progress"), 10) || 0, 0, 100),
      tags: String(value("#f-tags") || "").split(",").map(function (tag) { return tag.trim(); }).filter(Boolean),
      depends: draft.depends || []
    };
  }

  function submit() {
    if (!state.open || state.pending || state.committed) return;
    const task = readDraft();
    if (!task.title) {
      showError(translated("tasks-new-task-title-required", "Give the task a title."));
      const title = $("#f-title");
      if (title && title.focus) title.focus();
      return;
    }
    state.pending = true;
    setBusy(true);
    hideError();
    createTask(task).then(function (serverTask) {
      if (!state.open) return;
      const reconciled = typeof app.reconcileTaskIdentity === "function"
        ? app.reconcileTaskIdentity(task.id, serverTask)
        : serverTask;
      if (!reconciled || !reconciled.id) {
        throw Object.assign(new Error("malformed-response"), { status: 0 });
      }
      state.committed = true;
      state.pending = false;
      if (typeof app.markAllSaved === "function") app.markAllSaved();
      finish(reconciled.id);
    }).catch(function (error) {
      if (!state.open) return;
      state.pending = false;
      setBusy(false);
      const status = error && typeof error.status === "number" ? error.status : 0;
      if (typeof app.markSyncFailed === "function") app.markSyncFailed(status);
      // A rejected or unconfirmed create is recoverable: the draft keeps the
      // entered values and the provisional id, so a retry is idempotent.
      if (status === 401) {
        showError(translated("plan-server-auth-required",
          "Sign in to save this plan on the server. Your changes are kept on this device."));
      } else if (status === 403) {
        showError(translated("plan-server-forbidden",
          "You do not have permission to save this plan on the server. Your changes are kept on this device."));
      } else {
        showError(translated("tasks-new-task-unsaved",
          "Could not create the task. Your draft is kept — check your connection and try Create task again."));
      }
    });
  }

  function createTask(task) {
    const ready = typeof app.ensureServerPlan === "function" ? app.ensureServerPlan() : Promise.resolve(Store.data.id);
    return Promise.resolve(ready).then(function (planId) {
      if (!planId) {
        const status = (Store && Store.serverErrorStatus) || 0;
        return Promise.reject(Object.assign(new Error("plan-unavailable"), { status: status }));
      }
      const headers = typeof app.authHeaders === "function" ? app.authHeaders() : { "Content-Type": "application/json" };
      const payload = {
        plan_id: planId,
        task_id: task.id,
        title: task.title,
        status: task.status,
        priority: task.priority,
        assignee: task.assignee || null,
        start: task.start || null,
        end: task.end || null,
        progress: clamp(parseInt(task.progress, 10) || 0, 0, 100),
        tags: task.tags || []
      };
      return app.postPlanTask("/api/plan/task", payload, headers).then(function (result) {
        const serverTask = app.serverTaskFromResponse(result && result.data, "create", task);
        if (!serverTask) {
          return Promise.reject(Object.assign(new Error("application-refused"), {
            status: result && result.response ? result.response.status : 0
          }));
        }
        return serverTask;
      });
    });
  }

  function cancel() {
    // While the create request is in flight there is nothing left to cancel.
    if (!state.open || state.pending) return;
    const opener = state.opener;
    close();
    if (opener && opener.isConnected && opener.focus) opener.focus();
    else {
      const button = $("#newTaskBtn");
      if (button && button.focus) button.focus();
    }
  }

  function close() {
    const modal = $("#plan-modal-container");
    if (modal) modal.innerHTML = "";
    if (state.keyHandler) {
      eventTarget().removeEventListener("keydown", state.keyHandler);
      state.keyHandler = null;
    }
    state.open = false;
    state.pending = false;
    state.committed = false;
    state.opener = null;
    state.draft = null;
  }

  function finish(taskId) {
    close();
    const selector = '[data-id="' + String(taskId).replace(/"/g, '\\"') + '"]';
    const added = $(selector);
    if (added) {
      if (!added.hasAttribute("tabindex")) added.setAttribute("tabindex", "-1");
      if (added.focus) added.focus();
      return;
    }
    const button = $("#newTaskBtn");
    if (button && button.focus) button.focus();
  }

  function showError(message) {
    const node = $("#plan-newtask-error");
    if (!node) return;
    node.removeAttribute("data-i18n");
    node.textContent = message;
    node.removeAttribute("hidden");
  }

  function hideError() {
    const node = $("#plan-newtask-error");
    if (!node) return;
    node.textContent = "";
    node.setAttribute("hidden", "");
  }

  function setBusy(busy) {
    const create = $("#plan-newtask-create");
    if (create) {
      create.disabled = busy;
      create.textContent = busy ? translated("label-saving", "Saving…") : translated("tasks-new-task-create", "Create task");
    }
    const cancelButton = $("#plan-newtask-cancel");
    if (cancelButton) cancelButton.disabled = busy;
    const closeButton = $("#plan-newtask-close");
    if (closeButton) closeButton.disabled = busy;
  }

  function promptNewTask(status, opener) {
    if (Store && Store.loadState && Store.loadState !== "ready") return null;
    return openNewTaskDraft(status, opener);
  }

  // The toolbar button was wired to the old create-immediately handler at boot.
  // Replacing the node drops that listener and keeps a single New Task path.
  function wireNewTaskDraftToolbar() {
    const button = $("#newTaskBtn");
    if (!button || button.getAttribute("data-plan-newtask") === "1") return;
    const fresh = button.cloneNode(true);
    fresh.setAttribute("data-plan-newtask", "1");
    button.replaceWith(fresh);
    fresh.addEventListener("click", function (event) {
      if (event && event.preventDefault) event.preventDefault();
      promptNewTask("todo", fresh);
    });
  }

  app._cleanup.push(function () { if (state.open) close(); });
  app._modules.newTask = true;
  Object.assign(app, { makeTaskDraft, openNewTaskDraft, promptNewTask, wireNewTaskDraftToolbar });
})(window.__gbPlan);
