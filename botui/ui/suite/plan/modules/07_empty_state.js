
(function (app) {
  "use strict";
  if (app._modules && app._modules.empty) return;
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
      const control = $("#" + id);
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
    const next = $("#newTaskBtn");
    if (next && typeof next.focus === "function") next.focus();
  }

  function onRetry() {
    Store.load();
    if (typeof app.render === "function") app.render();
    renderEmptyState();
    focusAction($("#plan-empty-state"));
  }

  function onReset() {
    const message = t("plan-empty-reset-confirm", "Start a new plan? The saved plan on this device will be replaced.");
    const run = function () {
      Store.reset();
      renderEmptyState();
      focusAction($("#plan-empty-state"));
    };
    if (typeof app.planConfirm === "function") {
      Promise.resolve(app.planConfirm(message)).then(function (confirmed) {
        if (confirmed) run();
      });
      return;
    }
    if (window.GBModal && typeof window.GBModal.confirm === "function") {
      Promise.resolve(window.GBModal.confirm(message)).then(function (confirmed) {
        if (confirmed) run();
      });
      return;
    }
    run();
  }

  function onRetryServer() {
    if (typeof app.retryServerConnection === "function") {
      Promise.resolve(app.retryServerConnection()).then(renderEmptyState);
    }
  }

  function onSignIn() {
    if (window.GBAuthGuard && typeof window.GBAuthGuard.loginUrl === "function") {
      window.location.href = window.GBAuthGuard.loginUrl();
    }
  }

  const SERVER_ERRORS = {
    unauthenticated: [
      "plan-server-auth-required",
      "Sign in to save this plan on the server. Your changes are kept on this device."
    ],
    forbidden: [
      "plan-server-forbidden",
      "You do not have permission to save this plan on the server. Your changes are kept on this device."
    ],
    unavailable: [
      "plan-server-unavailable",
      "Can't reach the server. Your plan is kept on this device."
    ]
  };

  function renderServerState() {
    const host = $("#plan-server-state");
    if (!host) return;
    const state = Store.serverState;
    const spec = SERVER_ERRORS[state];
    if (Store.loadState !== "ready" || !spec) {
      host.hidden = true;
      host.innerHTML = "";
      host.removeAttribute("data-state");
      return;
    }
    host.hidden = false;
    host.setAttribute("data-state", state);
    host.innerHTML = "";
    host.appendChild(el("span", { class: "plan-server-message" }, t(spec[0], spec[1])));
    if (state === "unauthenticated") {
      host.appendChild(actionButton(t("plan-server-sign-in", "Sign in"), false, onSignIn));
    }
    host.appendChild(actionButton(t("plan-server-retry", "Retry connection"), false, onRetryServer));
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
    const firstUse = state === "first-use";
    panel.appendChild(el("p", { class: "plan-start-body" }, unreadable
      ? t("plan-empty-unreadable-body", "The saved plan on this device couldn't be read. Nothing was overwritten.")
      : firstUse
        ? t("plan-empty-body", "Add your first task, or add sample work to explore the board.")
        : t("plan-empty-saved-body", "This saved plan has no tasks. Add a task or load sample work.")));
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
    const host = $("#plan-empty-state");
    if (!host) {
      renderServerState();
      return;
    }
    const state = planState();
    const content = $("#plan-content");
    host.hidden = state === "ready";
    if (content) content.hidden = state !== "ready";
    syncChrome(state);
    if (host.dataset) host.dataset.state = state;
    host.innerHTML = "";
    if (state !== "ready") host.appendChild(buildState(state));
    renderServerState();
  }

  if (Store && typeof Store.subscribe === "function") {
    app._unsubscribers.push(Store.subscribe(renderEmptyState));
  }
  renderEmptyState();

  app._modules.empty = true;
  Object.assign(app, { renderEmptyState, planState, renderServerState });
  if (typeof app.scheduleBoot === "function") app.scheduleBoot();
})(window.__gbPlan);
