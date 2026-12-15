
(function (app) {
  "use strict";
  const { Store, $, el } = app;

  const TOOLBAR = ["newTaskBtn", "aiAssistBtn", "exportBtn", "importBtn"];

  function t(key, fallback) {
    return window.gbT ? window.gbT(key, fallback) : fallback;
  }

  // A saved plan with zero tasks is "empty"; no stored entry at all is
  // "first-use"; unreadable saved data is never treated as an empty plan.
  function planState() {
    if (Store.loadState === "unreadable") return "unreadable";
    if (Store.loadState === "loading") return "loading";
    const tasks = Store.data && Array.isArray(Store.data.tasks) ? Store.data.tasks : [];
    if (tasks.length) return "ready";
    return Store.firstUse ? "first-use" : "empty";
  }

  function syncChrome(state) {
    const usable = state === "ready" || state === "empty" || state === "first-use";
    TOOLBAR.forEach(function (id) {
      const control = document.getElementById(id);
      if (control) control.disabled = !usable;
    });
    const title = $("#planTitle");
    if (title) {
      title.disabled = !usable;
      if (document.activeElement !== title) title.value = usable ? String(Store.data.title || "") : "";
    }
    const status = $("#saveStatus");
    if (status) status.hidden = !usable || state === "first-use";
  }

  function actionButton(label, primary, handler) {
    return el("button", {
      type: "button",
      class: "plan-btn plan-empty-action" + (primary ? " plan-btn-primary" : " plan-btn-secondary"),
      onclick: handler
    }, label);
  }

  function focusAction(host) {
    const target = host && host.querySelector("button");
    if (target && typeof target.focus === "function") target.focus();
  }

  function onNewTask() {
    if (typeof app.promptNewTask === "function") app.promptNewTask("todo");
    renderEmptyState();
    const field = $("#f-title");
    if (field && typeof field.focus === "function") field.focus();
  }

  function onSample() {
    if (!Store.applySample()) {
      renderEmptyState();
      return;
    }
    Store.data.tasks.forEach(function (task) {
      if (typeof app.syncTaskToBackend === "function") app.syncTaskToBackend(task, "create");
    });
    if (typeof app.render === "function") app.render();
    renderEmptyState();
    const next = document.getElementById("newTaskBtn");
    if (next && typeof next.focus === "function") next.focus();
  }

  function onRetry() {
    Store.load();
    if (typeof app.render === "function") app.render();
    renderEmptyState();
    const host = document.getElementById("plan-empty-state");
    focusAction(host);
  }

  function onReset() {
    const message = t("plan-empty-reset-confirm", "Start a new plan? The saved plan on this device will be replaced.");
    const run = function () {
      Store.reset();
      renderEmptyState();
      focusAction(document.getElementById("plan-empty-state"));
    };
    if (window.GBModal && typeof window.GBModal.confirm === "function") {
      window.GBModal.confirm(message, run);
      return;
    }
    if (window.console && typeof window.console.error === "function") window.console.error(message);
  }

  function buildState(state) {
    const panel = el("section", { class: "plan-start-state", data: { state: state } });
    if (state === "loading") {
      panel.appendChild(el("p", { class: "plan-start-body" }, t("status-loading", "Loading…")));
      return panel;
    }
    const unreadable = state === "unreadable";
    panel.appendChild(el("h2", { class: "plan-start-title" }, unreadable
      ? t("plan-empty-unreadable-title", "Couldn't read this plan")
      : t("plan-empty-title", "No tasks yet")));
    panel.appendChild(el("p", { class: "plan-start-body" }, unreadable
      ? t("plan-empty-unreadable-body", "The saved plan on this device couldn't be read. Nothing was overwritten.")
      : t("plan-empty-body", "Add your first task, or add sample work to explore the board.")));
    const actions = el("div", { class: "plan-start-actions" });
    if (unreadable) {
      actions.appendChild(actionButton(t("plan-empty-retry", "Try again"), true, onRetry));
      actions.appendChild(actionButton(t("plan-empty-reset", "Start a new plan"), false, onReset));
    } else {
      actions.appendChild(actionButton(t("plan-empty-new-task", "New task"), true, onNewTask));
      actions.appendChild(actionButton(t("plan-empty-sample", "Add sample tasks"), false, onSample));
    }
    panel.appendChild(actions);
    return panel;
  }

  function renderEmptyState() {
    const host = document.getElementById("plan-empty-state");
    if (!host) return;
    const state = planState();
    const content = document.getElementById("plan-content");
    host.hidden = state === "ready";
    if (content) content.hidden = state !== "ready";
    syncChrome(state);
    host.innerHTML = "";
    if (state !== "ready") host.appendChild(buildState(state));
  }

  if (Store && typeof Store.subscribe === "function") Store.subscribe(renderEmptyState);
  if (typeof window.addEventListener === "function") window.addEventListener("DOMContentLoaded", renderEmptyState);
  renderEmptyState();

  Object.assign(app, { renderEmptyState, planState });
})(window.__gbPlan);
