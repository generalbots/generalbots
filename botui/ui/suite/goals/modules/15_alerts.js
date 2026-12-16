"use strict";

/*
 * #3213 — the in-app consumer for Goals alerts.
 *
 * `okr_alerts` (#3217) stored crossings and exposed `GET /api/goals/alerts`,
 * but nothing rendered them: the operator only saw the API row and the digest.
 * This module is the in-app channel:
 *
 *  - the header badge counts live alerts the in-app channel has not shown yet
 *    (`payload.in_app_delivered_at` absent);
 *  - the panel lists every open/acked alert of the branch with its objective or
 *    key-result title;
 *  - opening the panel marks the rows delivered through
 *    `POST /api/goals/alerts/in-app-delivered`, so the badge clears while the
 *    alert itself stays open (state is never changed by a view).
 *
 * Chat delivery is the server consumer (`analytics/goals_alert_chat.rs`); this
 * file never sends a chat frame and never acks or resolves an alert.
 */
(function (app) {
  "use strict";

  // The suite re-injects an app fragment without a page reload; do not stack a
  // second poller or duplicate the header listeners on the same DOM.
  if (app.alerts) {
    app.alerts.load();
    if (typeof app.alerts.start === "function") app.alerts.start();
    return;
  }

  const POLL_MS = 60000;
  let alerts = [];
  let timer = null;
  // Alerts already pushed to the desktop notification centre this page load.
  const notified = new Set();

  /* #3671 — the alert poller is owned by the exact Goals window instance. */
  function goalsAlertsInstance() {
    const root = typeof document.querySelector === "function"
      ? document.querySelector('[data-gb-app="goals"]')
      : null;
    if (window.GBAppLifecycle && typeof window.GBAppLifecycle.instanceId === "function") {
      return window.GBAppLifecycle.instanceId(root) || "goals";
    }
    return "goals";
  }

  function stopPoll() {
    if (timer) {
      window.clearInterval(timer);
      timer = null;
    }
  }

  function startPoll() {
    stopPoll();
    if (window.GBAppLifecycle && typeof window.GBAppLifecycle.onDispose === "function") {
      window.GBAppLifecycle.onDispose(goalsAlertsInstance(), stopPoll);
    }
    timer = window.setInterval(load, POLL_MS);
  }

  function t(key, fallback, params) {
    return typeof app.t === "function" ? app.t(key, fallback, params) : fallback;
  }

  function escapeHtml(value) {
    return typeof app.escapeHtml === "function"
      ? app.escapeHtml(value)
      : String(value == null ? "" : value);
  }

  function isLive(alert) {
    return !!alert && (alert.state === "open" || alert.state === "acked");
  }

  function isNew(alert) {
    return isLive(alert) && !(alert.payload && alert.payload.in_app_delivered_at);
  }

  function titleOf(alert) {
    return alert.key_result_title || alert.objective_title || alert.code || alert.rule_kind;
  }

  function statusOf(alert) {
    const status = alert.payload && alert.payload.status;
    return status ? String(status) : String(alert.rule_kind || "");
  }

  function badge() {
    return document.getElementById("goals-alerts-badge");
  }

  function renderBadge() {
    const node = badge();
    if (!node) return;
    const count = alerts.filter(isNew).length;
    node.hidden = count === 0;
    node.textContent = count > 99 ? "99+" : String(count);
    const button = document.getElementById("goals-alerts-btn");
    if (button) {
      button.setAttribute(
        "aria-label",
        t("goals-alerts-count", "Alerts ({ $count })", { count: String(count) }),
      );
    }
  }

  function row(alert) {
    const objectiveId = alert.objective_id || "";
    const link = objectiveId
      ? `<button class="goals-alert-open" type="button" data-goal-alert-open="${escapeHtml(objectiveId)}">${escapeHtml(t("goals-alerts-open", "Open goal"))}</button>`
      : "";
    return (
      `<div class="goals-alert-row" data-severity="${escapeHtml(alert.severity || "warning")}">` +
      `<span class="goals-alert-dot" aria-hidden="true"></span>` +
      `<div class="goals-alert-title"><strong>${escapeHtml(titleOf(alert))}</strong>` +
      `<span>${escapeHtml(statusOf(alert))}</span></div>` +
      link +
      "</div>"
    );
  }

  function renderList() {
    const list = document.getElementById("goals-alerts-list");
    if (!list) return;
    if (!alerts.length) {
      list.innerHTML =
        `<p class="empty-message">${escapeHtml(t("goals-alerts-empty", "No open alerts."))}</p>`;
      return;
    }
    list.innerHTML = alerts.map(row).join("");
  }

  function render() {
    renderBadge();
    renderList();
    surfaceNotifications();
  }

  /* #3213 — the desktop shell owns the in-app notification list/badge
     (`window.GBAlerts`). Push each not-yet-delivered alert there once, with an
     action that opens the objective. The strings are escaped because the
     notification renderer inserts them as HTML. */
  function surfaceNotifications() {
    // The desktop shell has no notification list in every edition; pushing to
    // `GBAlerts` without its panel would mark the alert delivered with nothing
    // on screen. The Goals list/badge below is the guaranteed in-app surface.
    if (!document.getElementById("notificationsList")) return;
    if (!window.GBAlerts || typeof window.GBAlerts.add !== "function") return;
    alerts.filter(isNew).forEach(function (alert) {
      if (notified.has(alert.id)) return;
      notified.add(alert.id);
      const objectiveId = alert.objective_id || "";
      window.GBAlerts.add({
        type: alert.severity === "critical" ? "error" : "warning",
        icon: "bell",
        title: escapeHtml(t("goals-alerts-title", "Alerts")),
        message: escapeHtml(titleOf(alert) + " · " + statusOf(alert)),
        action: objectiveId
          ? function () { openGoal(objectiveId); }
          : undefined,
        actionText: escapeHtml(t("goals-alerts-open", "Open goal")),
      });
    });
  }

  async function load() {
    try {
      const response = await fetch("/api/goals/alerts?limit=50");
      if (!response.ok) return;
      const rows = await response.json();
      alerts = (Array.isArray(rows) ? rows : []).filter(isLive);
      render();
    } catch (error) {
      if (window.gbLogError) window.gbLogError(error, "goals.alerts.load");
    }
  }

  async function markDelivered() {
    try {
      const response = await fetch("/api/goals/alerts/in-app-delivered", { method: "POST" });
      if (!response.ok) return;
      const now = new Date().toISOString();
      alerts = alerts.map(function (alert) {
        if (!isNew(alert)) return alert;
        const payload = Object.assign({}, alert.payload || {});
        payload.in_app_delivered_at = now;
        return Object.assign({}, alert, { payload: payload });
      });
      renderBadge();
    } catch (error) {
      if (window.gbLogError) window.gbLogError(error, "goals.alerts.markDelivered");
    }
  }

  function panel() {
    return document.getElementById("goals-alerts-panel");
  }

  function setOpen(open) {
    const node = panel();
    const button = document.getElementById("goals-alerts-btn");
    if (!node) return;
    node.hidden = !open;
    if (button) button.setAttribute("aria-expanded", open ? "true" : "false");
    if (open) {
      renderList();
      if (alerts.some(isNew)) markDelivered();
    }
  }

  function toggle() {
    const node = panel();
    if (!node) return;
    setOpen(node.hidden);
  }

  function openGoal(objectiveId) {
    if (!objectiveId) return;
    if (typeof window.selectObjective === "function") {
      window.selectObjective(objectiveId);
      setOpen(false);
      return;
    }
    if (window.GBLinks && typeof window.GBLinks.open === "function") {
      window.GBLinks.open("gb://goal/" + objectiveId);
    }
  }

  function init() {
    const button = document.getElementById("goals-alerts-btn");
    const close = document.getElementById("goals-alerts-close");
    const list = document.getElementById("goals-alerts-list");
    if (!button) return;
    button.addEventListener("click", toggle);
    if (close) close.addEventListener("click", function () { setOpen(false); });
    if (list) {
      list.addEventListener("click", function (event) {
        const trigger = event.target && event.target.closest
          ? event.target.closest("[data-goal-alert-open]")
          : null;
        if (trigger) openGoal(trigger.getAttribute("data-goal-alert-open"));
      });
    }
    load();
    startPoll();
  }

  app.alerts = { load, markDelivered, toggle, render, isNew, titleOf, start: startPoll, stop: stopPoll };

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", init);
  } else {
    init();
  }
})(window.__gbGoals = window.__gbGoals || {});
