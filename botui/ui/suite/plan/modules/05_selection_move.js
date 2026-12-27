"use strict";
// #3507 — one selected task across board, Gantt and list. A drop or date edit
// is only a preview until the user applies it; affected dependencies are named
// before anything is written and the timeline keeps its horizontal position.
(function (app) {
  "use strict";
  if (app._modules && app._modules.selection) return;
  var $ = app.$;
  var $$ = app.$$;
  var state = { selectedId: null, preview: null, scrollLeft: 0 };
  var BAR_ID = "plan-move-preview-bar";
  function t(key, fallback, params) {
    return typeof window.gbT === "function" ? window.gbT(key, fallback, params) : fallback;
  }

  function tasks() {
    return (app.Store && app.Store.data && app.Store.data.tasks) || [];
  }

  function taskById(id) {
    return tasks().find(function (task) { return task.id === id; }) || null;
  }

  function pad2(n) { return n < 10 ? "0" + n : String(n); }

  function dateInputValue(ts) {
    if (ts == null || ts === "") return "";
    if (typeof app.dateInputValue === "function") return app.dateInputValue(ts);
    var d = new Date(ts);
    if (isNaN(d.getTime())) return "";
    return d.getUTCFullYear() + "-" + pad2(d.getUTCMonth() + 1) + "-" + pad2(d.getUTCDate());
  }

  function parseDateInput(value, current) {
    var text = String(value == null ? "" : value).trim();
    if (!text) return current;
    if (current != null && dateInputValue(current) === text) return current;
    if (typeof app.parseDateInput === "function") return app.parseDateInput(text, current);
    var parts = text.split("-");
    var parsed = Date.UTC(Number(parts[0]), Number(parts[1]) - 1, Number(parts[2]), 12, 0, 0, 0);
    return isNaN(parsed) ? current : parsed;
  }

  function civilDate(ts) { return ts == null || ts === "" ? "" : dateInputValue(ts); }

  function scheduleChanged(task, patch) {
    if (patch.status !== task.status) return true;
    if (civilDate(patch.start) !== civilDate(task.start)) return true;
    if (civilDate(patch.end) !== civilDate(task.end)) return true;
    return false;
  }

  function snapshot(task) {
    return {
      title: task.title,
      status: task.status,
      priority: task.priority,
      assignee: task.assignee,
      start: task.start,
      end: task.end,
      progress: task.progress,
      tags: Array.isArray(task.tags) ? task.tags.slice() : task.tags,
    };
  }

  function dependencyIds(task) {
    var list = (task && task.depends) || [];
    return list.map(function (entry) {
      if (typeof entry === "string") return entry;
      return entry && (entry.id || entry.task_id || entry.predecessor_id || entry.depends_on) || "";
    }).filter(Boolean);
  }

  function dependents(id) {
    return tasks().filter(function (task) {
      return dependencyIds(task).indexOf(id) >= 0;
    });
  }

  function blockers(id) {
    return dependencyIds(taskById(id)).map(taskById).filter(Boolean).filter(function (task) {
      return task.status !== "done";
    });
  }

  function statusLabel(id) {
    var found = (app.STATUSES || []).find(function (status) { return status.id === id; });
    return found ? found.label : id;
  }

  function paint() {
    var selected = state.selectedId;
    $$("#plan-content .plan-card").forEach(function (card) {
      card.classList.toggle("is-selected", card.dataset.id === selected);
      card.setAttribute("aria-selected", card.dataset.id === selected ? "true" : "false");
    });
    $$("#plan-content .plan-gantt-bar, #plan-content .plan-list-table tr[data-id]").forEach(function (node) {
      node.classList.toggle("is-selected", node.dataset.id === selected);
    });
    $$("#plan-content [data-gb-task-id]").forEach(function (node) {
      node.classList.toggle("is-selected", node.getAttribute("data-gb-task-id") === selected);
    });
  }

  function select(id) {
    if (!id) return;
    state.selectedId = id;
    paint();
  }

  function renameTaskIdentity(oldId, newId) {
    if (!oldId || !newId || oldId === newId) return;
    var changed = false;
    if (state.selectedId === oldId) {
      state.selectedId = newId;
      changed = true;
    }
    if (state.preview && state.preview.id === oldId) {
      state.preview.id = newId;
      changed = true;
    }
    if (changed) paint();
  }

  function hideBar() {
    var bar = $("#" + BAR_ID);
    if (bar && bar.parentNode) bar.parentNode.removeChild(bar);
    state.preview = null;
  }

  function ensureBar() {
    var host = $("#plan-content");
    if (!host) return null;
    var bar = $("#" + BAR_ID);
    if (bar) return bar;
    bar = document.createElement("section");
    bar.id = BAR_ID;
    bar.className = "plan-move-preview";
    bar.setAttribute("role", "region");
    bar.setAttribute("aria-live", "polite");
    bar.innerHTML =
      '<p class="plan-move-title"></p>' +
      '<p class="plan-move-detail"></p>' +
      '<p class="plan-move-deps"></p>' +
      '<div class="plan-move-actions">' +
      '<button type="button" class="plan-btn plan-btn-primary" data-plan-apply></button>' +
      '<button type="button" class="plan-btn plan-btn-secondary" data-plan-cancel></button>' +
      '</div>' +
      '<p class="plan-move-status" role="status" aria-live="polite"></p>';
    host.parentElement.insertBefore(bar, host);
    bar.querySelector("[data-plan-apply]").addEventListener("click", applyPreview);
    bar.querySelector("[data-plan-cancel]").addEventListener("click", function () {
      hideBar();
      if (state.selectedId) select(state.selectedId);
      focusSelected();
    });
    return bar;
  }

  function describe(patch) {
    var task = taskById(state.preview && state.preview.id) || taskById(state.selectedId);
    var parts = [];
    var statusChanged = Boolean(patch.status && (!task || patch.status !== task.status));
    if (statusChanged) {
      parts.push(t("plan-move-status-detail", "Move to {status}", { status: statusLabel(patch.status) }));
    }
    var startChanged = patch.start != null && (!task || civilDate(patch.start) !== civilDate(task.start));
    var endChanged = patch.end != null && (!task || civilDate(patch.end) !== civilDate(task.end));
    if (startChanged || endChanged) {
      parts.push(t("plan-move-date-detail", "Move dates: start {start}, end {end}", {
        start: patch.start ? app.fmtDate(patch.start) : "—",
        end: patch.end ? app.fmtDate(patch.end) : "—",
      }));
    }
    return parts.join(" · ");
  }

  function preview(taskId, patch) {
    var task = taskById(taskId);
    if (!task) return;
    var affected = dependents(taskId);
    var blockedBy = blockers(taskId);
    state.selectedId = taskId;
    state.preview = {
      id: taskId,
      patch: patch,
      before: snapshot(task),
    };
    var bar = ensureBar();
    if (!bar) return;
    bar.querySelector(".plan-move-title").textContent = t("plan-move-preview", "Preview: {task}", { task: patch.title || task.title });
    bar.querySelector(".plan-move-detail").textContent = describe(patch) +
      " · " + t("plan-move-not-saved", "not saved yet");
    var deps = affected.map(function (item) { return item.title; });
    var blockersText = blockedBy.map(function (item) { return item.title; });
    var lines = [];
    if (deps.length) lines.push(t("plan-move-affected", "Linked tasks affected: {list}", { list: deps.join(", ") }));
    if (blockersText.length) lines.push(t("plan-move-blockers", "Still blocked by: {list}", { list: blockersText.join(", ") }));
    if (!lines.length) lines.push(t("plan-move-no-deps", "No linked task changes with this move."));
    bar.querySelector(".plan-move-deps").textContent = lines.join(" ");
    bar.querySelector("[data-plan-apply]").textContent = t("action-apply", "Apply move");
    bar.querySelector("[data-plan-cancel]").textContent = t("action-cancel", "Cancel");
    bar.querySelector("[data-plan-apply]").disabled = false;
    var moveStatus = bar.querySelector(".plan-move-status");
    if (moveStatus) moveStatus.textContent = "";
    paint();
    bar.scrollIntoView({ block: "nearest" });
  }

  function applyPreview() {
    var pending = state.preview;
    if (!pending || state.applying) return;
    var task = taskById(pending.id);
    if (!task) {
      hideBar();
      return;
    }
    state.applying = true;
    var bar = $("#" + BAR_ID);
    var status = bar && bar.querySelector(".plan-move-status");
    if (status) status.textContent = t("plan-saving", "Saving…");
    var applyButton = bar && bar.querySelector("[data-plan-apply]");
    if (applyButton) applyButton.disabled = true;
    var merged = Object.assign({}, task, pending.patch);
    app.Store.updateTask(pending.id, pending.patch);
    if (window.GBCollab && window.GBCollab.isConnected && window.GBCollab.isConnected()) {
      window.GBCollab.send("plan_update", {
        content: JSON.stringify(Object.assign({ type: "task", id: pending.id }, pending.patch)),
      });
    }
    app.syncTaskToBackend(Object.assign({ id: pending.id }, merged), "update", {
      onSuccess: function () {
        state.applying = false;
        var modal = $("#plan-modal-container");
        if (modal) {
          modal.innerHTML = "";
          if (modal.removeAttribute) modal.removeAttribute("data-task-id");
        }
        hideBar();
        select(pending.id);
      },
      onError: function () {
        state.applying = false;
        // #3507 — a rejected move puts the previous placement back and keeps
        // the preview bar open so the user can retry or cancel.
        app.Store.updateTask(pending.id, pending.before);
        preview(pending.id, pending.patch);
        var current = $("#" + BAR_ID);
        var region = current && current.querySelector(".plan-move-status");
        if (region) region.textContent = t("plan-move-rejected",
          "The server rejected the move. The previous placement was restored; retry or cancel.");
      },
    });
  }

  function focusSelected() {
    var node = $('#plan-content .plan-card.is-selected, #plan-content .plan-gantt-bar.is-selected, #plan-content tr.is-selected');
    if (node && typeof node.focus === "function") node.focus({ preventScroll: true });
  }

  function moveStatus(delta) {
    var task = taskById(state.selectedId);
    if (!task) return;
    var ids = (app.STATUSES || []).map(function (status) { return status.id; });
    var at = ids.indexOf(task.status);
    var next = Math.max(0, Math.min(ids.length - 1, at + delta));
    if (next === at) return;
    preview(task.id, { status: ids[next] });
  }

  function shiftDates(days) {
    var task = taskById(state.selectedId);
    if (!task) return;
    var start = task.start ?? app.today();
    var end = task.end ?? app.addDays(start, 1);
    var patch = {
      start: app.addDays(start, days),
      end: app.addDays(end, days),
    };
    preview(task.id, patch);
  }

  function scrollSnapshot() {
    var scroll = $("#plan-content .plan-gantt-scroll");
    if (scroll) state.scrollLeft = scroll.scrollLeft || 0;
  }

  function restoreScroll() {
    var scroll = $("#plan-content .plan-gantt-scroll");
    if (scroll && state.scrollLeft) scroll.scrollLeft = state.scrollLeft;
  }

  function editorTask(modal) {
    var id = modal && (modal.getAttribute("data-task-id") ||
      (modal.dataset && modal.dataset.taskId));
    if (!id) id = state.selectedId;
    return id ? taskById(id) : null;
  }

  function editedPatch(modal, task) {
    function value(selector) {
      var input = modal.querySelector(selector);
      return input ? input.value : "";
    }
    if (!task) return null;
    return {
      status: value("#f-status") || task.status,
      priority: value("#f-priority") || task.priority,
      assignee: value("#f-assignee").trim(),
      start: parseDateInput(value("#f-start"), task.start),
      end: parseDateInput(value("#f-end"), task.end),
      progress: Math.max(0, Math.min(100, parseInt(value("#f-progress"), 10) || 0)),
      tags: value("#f-tags").split(",").map(function (part) { return part.trim(); }).filter(Boolean),
      title: value("#f-title").trim() || task.title,
    };
  }

  function interceptSave(event) {
    var button = event.target.closest && event.target.closest("#plan-save");
    if (!button) return;
    var modal = $("#plan-modal-container");
    if (!modal) return;
    var task = editorTask(modal);
    if (!task) return;
    var patch = editedPatch(modal, task);
    if (!patch) return;
    // Metadata-only edits keep the ordinary editor save (all fields once).
    if (!scheduleChanged(task, patch)) return;
    event.preventDefault();
    event.stopImmediatePropagation();
    preview(task.id, patch);
  }

  function onContentClick(event) {
    var node = event.target.closest && event.target.closest(".plan-card[data-id], .plan-gantt-bar[data-id], .plan-list-table tr[data-id]");
    if (node) select(node.dataset.id || node.getAttribute("data-id"));
  }

  function onDrop(event) {
    var list = event.target.closest && event.target.closest(".plan-kanban-col-list");
    if (!list) return;
    var id = event.dataTransfer && event.dataTransfer.getData("text/plain");
    if (!id) return;
    event.preventDefault();
    event.stopPropagation();
    preview(id, { status: list.dataset.status });
  }

  function onKey(event) {
    var tag = (event.target && event.target.tagName) || "";
    if (/INPUT|TEXTAREA|SELECT/.test(tag) || (event.target && event.target.isContentEditable)) return;
    if (event.key === "Escape" && state.preview) {
      event.preventDefault();
      hideBar();
      return;
    }
    if (!state.selectedId) return;
    if (event.altKey && event.key === "ArrowUp") {
      event.preventDefault();
      moveStatus(-1);
    } else if (event.altKey && event.key === "ArrowDown") {
      event.preventDefault();
      moveStatus(1);
    } else if (event.altKey && event.key === "ArrowLeft") {
      event.preventDefault();
      shiftDates(-1);
    } else if (event.altKey && event.key === "ArrowRight") {
      event.preventDefault();
      shiftDates(1);
    }
  }

  function openMoveChat() {
    if (!window.GBEntityChat || typeof window.GBEntityChat.open !== "function") return;
    var task = taskById(state.selectedId);
    if (!task) return;
    var planId = (app.Store.data && app.Store.data.id) || "default";
    var proposed = state.preview && state.preview.id === task.id ? state.preview.patch : null;
    window.GBEntityChat.open({
      app: "plan",
      title: t("plan-move-chat", "What changes if I move this task?"),
      context: {
        label: t("plan-move-context", "Plan {plan} · task {task} · proposed change {change} (not saved)", {
          plan: String(planId).slice(0, 8),
          task: String(task.id).slice(0, 8),
          change: proposed ? describe(proposed) : t("plan-move-context-none", "none"),
        }),
      },
      question: t("plan-move-question", "What changes if I move this task? Name the linked tasks and dates that move with it."),
      placeholder: t("plan-move-placeholder", "Ask about this task or the proposed move"),
      resolve: function () {
        return taskById(task.id)
          ? { allowed: true }
          : { allowed: false, message: t("plan-move-lost", "The task changed, so the draft was not created.") };
      },
    });
  }

  function ensureToolbarButton() {
    if ($("#planMoveChatBtn")) return;
    var bar = $(".plan-toolbar-center");
    if (!bar) return;
    var button = document.createElement("button");
    button.type = "button";
    button.className = "plan-btn plan-btn-secondary";
    button.id = "planMoveChatBtn";
    button.setAttribute("data-i18n-title", "plan-move-chat");
    button.setAttribute("data-i18n-aria-label", "plan-move-chat");
    button.title = t("plan-move-chat", "What changes if I move this task?");
    button.setAttribute("aria-label", button.title);
    button.textContent = t("plan-move-chat-short", "Move impact");
    button.addEventListener("click", openMoveChat);
    bar.appendChild(button);
  }

  var Observer = window.MutationObserver || window.WebKitMutationObserver;
  var observer = null;
  if (Observer) {
    observer = new Observer(function () {
      if (app._disposed) return;
      ensureToolbarButton();
      paint();
      restoreScroll();
    });
    observer.observe(app.root || document.body || document.documentElement, { childList: true, subtree: true });
    app._cleanup.push(function () { if (typeof observer.disconnect === "function") observer.disconnect(); });
  }
  // Scoped target replaces document.addEventListener("scroll", scrollSnapshot, true)
  var eventTarget = app.root && typeof app.root.addEventListener === "function" ? app.root : document;
  var listeners = [
    ["click", onContentClick, true], ["click", interceptSave, true],
    ["drop", onDrop, true], ["keydown", onKey, false], ["scroll", scrollSnapshot, true]
  ];
  listeners.forEach(function (entry) { eventTarget.addEventListener(entry[0], entry[1], entry[2]); });
  function onDomReady() { ensureToolbarButton(); paint(); }
  if (document.readyState === "loading" || !document.currentScript) {
    window.addEventListener("DOMContentLoaded", onDomReady);
    app._cleanup.push(function () { window.removeEventListener("DOMContentLoaded", onDomReady); });
  }
  app._cleanup.push(function () {
    listeners.forEach(function (entry) { eventTarget.removeEventListener(entry[0], entry[1], entry[2]); });
  });
  app._modules.selection = true;
  Object.assign(app, {
    selectTask: select, selectedTask: function () { return state.selectedId; },
    renameTaskIdentity: renameTaskIdentity, previewMove: preview, openMoveChat: openMoveChat, ensureMoveToolbar: ensureToolbarButton,
  });
  window.PlanMove = { select: select, preview: preview, apply: applyPreview };
})(window.__gbPlan = window.__gbPlan || {});
