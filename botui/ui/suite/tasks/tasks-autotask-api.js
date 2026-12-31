"use strict";
(function () {
  var LIST_TIMEOUT_MS = 15000;
  var latestRequest = 0;

  function authHeaders() {
    var session = window.GBSessionCompat;
    return session ? session.headers(null, { management: true }) : {};
  }

  function esc(s) {
    return String(s == null ? "" : s).replace(/&/g, "&amp;")
      .replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");
  }

  function message(key, fallback) {
    return esc(typeof window.gbT === "function" ? window.gbT(key, fallback) : fallback);
  }

  function textMessage(key, fallback) {
    return typeof window.gbT === "function" ? window.gbT(key, fallback) : fallback;
  }

  function showState(target, status) {
    var text = status === 200
      ? message("tasks-auto-empty", "No AutoTask items yet — create one above.")
      : message("tasks-auto-unavailable", "Could not load AutoTask items.");
    if (status === 403) text += " " + message("error-permission-denied", "Access denied.");
    if (status === 401) text += " " + message("tasks-sign-in-to-load", "Sign in to load tasks.");
    target.innerHTML = '<div class="autotask-items-empty">' + text + '</div>';
  }

  function listEl() {
    return document.getElementById("autotask-items-list");
  }

  function resolveBotId() {
    return (
      window.__INITIAL_BOT_ID__ ||
      (window.GBSecurity && window.GBSecurity.botId) ||
      null
    );
  }

  function formatCreatedAt(value) {
    if (!value) return "";
    var date = new Date(value);
    if (isNaN(date.getTime())) return "";
    try {
      if (typeof window.gbFormatDateTime === "function") return window.gbFormatDateTime(date);
    } catch (error) {
      // Use the browser locale when a shared formatter is absent or fails.
    }
    return date.toLocaleString();
  }

  function botQuery(bot) {
    return bot ? "?bot_id=" + encodeURIComponent(bot) : "";
  }

  async function createAutoTaskForReview() {
    var input = document.getElementById("quick-intent-input");
    var result = document.getElementById("intent-result");
    var button = document.getElementById("quick-intent-review-btn");
    var intent = input ? String(input.value || "").trim() : "";
    if (!intent) {
      if (result) result.textContent = textMessage("tasks-create-review-empty", "Describe the automation to save for review.");
      return;
    }
    if (button) button.disabled = true;
    if (result) result.textContent = textMessage("tasks-create-review-saving", "Saving for manual review…");
    try {
      var response = await fetch("/api/autotask/tasks/review" + botQuery(resolveBotId()), {
        method: "POST",
        headers: Object.assign({ "Content-Type": "application/json" }, authHeaders()),
        body: JSON.stringify({ intent: intent })
      });
      var body = await response.json().catch(function () { return null; });
      if (body && body.error === "csrf_validation_failed") {
        if (result) result.textContent = textMessage("tasks-create-review-failed", "Could not save the review request.");
        return null;
      }
      if (!response.ok || !body || body.success !== true || !body.task || body.task.status !== "waiting_approval") {
        throw response;
      }
      if (result) result.textContent = textMessage("tasks-create-review-success", "Saved and awaiting approval. Nothing was run.");
      document.dispatchEvent(new CustomEvent("taskCreated"));
      loadItems();
      return body.task;
    } catch (error) {
      if (result) result.textContent = error && error.status === 403
        ? textMessage("tasks-create-review-denied", "You do not have access to create this review request.")
        : textMessage("tasks-create-review-failed", "Could not save the review request.");
      return null;
    } finally {
      if (button) button.disabled = false;
    }
  }
  window.createAutoTaskForReview = createAutoTaskForReview;

  function loadStats(bot, request) {
    var target = document.getElementById("autotask-stats");
    if (!target) return;
    target.textContent = "";
    function current() {
      return request === latestRequest && bot === resolveBotId() && target.isConnected;
    }
    var expired = false;
    function unavailable() {
      if (current()) target.innerHTML = message("tasks-auto-stats-error", "Statistics unavailable");
    }
    var timer = window.setTimeout(function () { expired = true; unavailable(); }, LIST_TIMEOUT_MS);
    fetch("/api/autotask/stats" + botQuery(bot), { headers: authHeaders() })
      .then(function (response) {
        if (!response.ok) throw response;
        return response.json();
      })
      .then(function (stats) {
        if (expired || !current()) return;
        var labels = [
          ["total", "tasks-auto-total", "Total"],
          ["pending", "tasks-detail-status-pending", "Pending"],
          ["running", "tasks-auto-running", "Running"],
          ["pending_approval", "tasks-auto-waiting", "Awaiting approval"],
          ["completed", "tasks-auto-completed", "Completed"],
          ["failed", "tasks-reminder-status-failed", "Failed"],
          ["cancelled", "tasks-auto-cancelled", "Cancelled"]
        ];
        target.innerHTML = labels.map(function (entry) {
          var count = stats[entry[0]];
          if (!Number.isSafeInteger(count) || count < 0) throw new Error();
          return message(entry[1], entry[2]) + " " + count;
        }).join(" · ");
      })
      .catch(unavailable)
      .finally(function () { window.clearTimeout(timer); });
  }

  function controls(row) {
    if (row.can_manage !== true || !row.bot_id ||
        !["waiting_approval", "pending", "ready", "running", "paused"].includes(row.status)) return "";
    function button(action, text) {
      return '<button type="button" data-auto-action="' + action + '" data-auto-bot="' +
        esc(row.bot_id) + '" data-auto-id="' + esc(row.id) + '">' + text + '</button>';
    }
    return (row.status === "waiting_approval" && row.can_approve === true ? button("approve", message("tasks-auto-approve", "Approve")) : "") +
      button("cancel", message("common-cancel", "Cancel"));
  }

  async function act(btn, bot, request) {
    if (btn.disabled || request !== latestRequest || bot !== resolveBotId()) return;
    var result = document.getElementById("autotask-action-result");
    var buttons = btn.parentElement.querySelectorAll("[data-auto-action]");
    buttons.forEach(function (button) { button.disabled = true; });
    if (result) result.textContent = "";
    var timer;
    try {
      var path = "/api/autotask/tasks/" + encodeURIComponent(btn.dataset.autoId) + "/" +
        btn.dataset.autoAction + botQuery(btn.dataset.autoBot);
      var operation = fetch(path, { method: "POST", headers: authHeaders() }).then(async function (response) {
        if (!response.ok) throw response;
        if ((await response.json()).success !== true) throw new Error();
      });
      await Promise.race([operation, new Promise(function (_, reject) {
        timer = window.setTimeout(reject, LIST_TIMEOUT_MS);
      })]);
      if (request === latestRequest && bot === resolveBotId()) loadItems();
    } catch (error) {
      if (request !== latestRequest || bot !== resolveBotId()) return;
      var status = error && error.status;
      if (result) result.innerHTML = status === 403 ? message("error-permission-denied", "Access denied.") :
        status === 401 ? message("tasks-sign-in-to-load", "Sign in to load tasks.") :
        message("tasks-decision-failed", "Failed to apply decision");
      if (status === 409 || !status) loadItems();
    } finally {
      window.clearTimeout(timer);
      buttons.forEach(function (button) { button.disabled = false; });
    }
  }

  function loadItems() {
    var list = listEl();
    if (!list) return;
    var botId = resolveBotId();
    var url = "/api/autotask/tasks" + botQuery(botId);
    var request = ++latestRequest;
    loadStats(botId, request);
    var timedOut = false;
    var scheduleTimeout = typeof window.setTimeout === "function" ? window.setTimeout : setTimeout;
    var cancelTimeout = typeof window.clearTimeout === "function"
      ? window.clearTimeout
      : (typeof clearTimeout === "function" ? clearTimeout : function () {});
    var timeoutId = scheduleTimeout(function () {
      if (request !== latestRequest) return;
      timedOut = true;
      var target = listEl();
      if (target && target.isConnected) {
        showState(target);
      }
    }, LIST_TIMEOUT_MS);
    return fetch(url, { headers: authHeaders() })
      .then(function (r) {
        if (!r.ok) throw r;
        return r.json();
      })
      .then(function (rows) {
        if (timedOut || request !== latestRequest || botId !== resolveBotId()) return;
        var target = listEl();
        if (!target || !target.isConnected) return;
        if (!Array.isArray(rows) || rows.some(function (row) { return !row || !row.id; })) {
          showState(target);
          return;
        }
        if (!rows.length) {
          showState(target, 200);
          return;
        }
        target.innerHTML = rows
          .map(function (row) {
            var title = row.title || "automation";
            var status = row.status || "pending";
            var label = esc(status);
            if (status === "running") label = message("tasks-auto-running", "Running");
            if (status === "completed") label = message("tasks-auto-completed", "Completed");
            if (status === "cancelled") label = message("tasks-auto-cancelled", "Cancelled");
            if (status === "ready") label = message("tasks-auto-ready", "Ready");
            if (status === "paused") label = message("tasks-auto-paused", "Paused");
            if (status === "waiting_approval") label = message("tasks-auto-waiting", "Awaiting approval");
            if (status === "failed") label = message("tasks-reminder-status-failed", "Failed");
            if (status === "pending") label = message("tasks-detail-status-pending", "Pending");
            var when = formatCreatedAt(row.created_at);
            return (
              '<div class="autotask-item" data-item-id="' + esc(row.id) + '">' +
              '<span class="autotask-item-status st-' + esc(status) + '">' + label + "</span>" +
              '<span class="autotask-item-title" title="' + esc(row.intent || "") + '">' + esc(title) + "</span>" +
              '<span class="autotask-item-date">' + esc(when) + "</span>" +
              controls(row) +
              (typeof row.script_path === "string" && row.script_path.trim()
                ? '<button type="button" class="autotask-item-edit" title="' +
                  message("tasks-auto-edit-source", "Edit source") + '" data-item-edit="' +
                  esc(row.id) + '">' + (window.GBIcons ? window.GBIcons.html("pencil", 14) :
                    message("tasks-auto-edit-source", "Edit source")) + '</button>'
                : "") +
              "</div>"
            );
          })
          .join("");
        target.querySelectorAll("[data-auto-action]").forEach(function (btn) {
          btn.addEventListener("click", function () { return act(btn, botId, request); });
        });
        target.querySelectorAll("[data-item-edit]").forEach(function (btn) {
          btn.addEventListener("click", function () {
            editItemSource(btn.getAttribute("data-item-edit"));
          });
        });
      })
      .catch(function (error) {
        if (timedOut || request !== latestRequest || botId !== resolveBotId()) return;
        var target = listEl();
        if (target && target.isConnected) {
          showState(target, error && error.status);
        }
      })
      .then(function () {
        cancelTimeout(timeoutId);
      });
  }

  function editItemSource(itemId) {
    fetch("/api/autotask/items/" + encodeURIComponent(itemId) + "/source", { headers: authHeaders() })
      .then(function (r) { return r.json(); })
      .then(function (data) {
        if (!data || !data.success) {
          if (typeof gbAlert === "function") gbAlert((data && data.message) || "Could not resolve this item's source.");
          else if (typeof showToast === "function") showToast((data && data.message) || "Could not resolve this item's source.", "error");
          return;
        }
        if (!window.WindowManager || !data.project_id) {
          if (typeof gbAlert === "function") gbAlert("Editing needs the bot's project (no git project found).");
          else if (typeof showToast === "function") showToast("Editing needs the bot's project (no git project found).", "warning");
          return;
        }
        var ts = Date.now();
        window.__gbAppParams__ = Object.assign({}, window.__gbAppParams__ || {}, { project: data.project_id });
        window.__EDITOR_VIBE_PATH = ".gbdialog/" + data.name;
        window.WindowManager.open("editor-" + ts, data.name, "");
        fetch("/suite/editor.html")
          .then(function (r) { return r.text(); })
          .then(function (html) {
            window.WindowManager._injectBodyContent("editor-" + ts, html);
          })
          .catch(function (fetchError) {
            window.gbLogError ? gbLogError(fetchError, "editItemSource")
                                : console.error("if", fetchError);
          });
      })
      .catch(function () {
        if (typeof gbAlert === "function") gbAlert("Could not load this item's source.");
        else if (typeof showToast === "function") showToast("Could not load this item's source.", "error");
      });
  }

  // The desktop shell can inject Tasks repeatedly after DOMContentLoaded.
  if (!window.gbTasksLoadAutoTaskItems) {
    window.gbTasksLoadAutoTaskItems = loadItems;
    document.addEventListener("taskCreated", function () {
      if (listEl()) setTimeout(loadItems, 1500);
    });
    if (document.readyState === "loading") {
      document.addEventListener("DOMContentLoaded", loadItems, { once: true });
    }
  }
  if (document.readyState !== "loading") window.gbTasksLoadAutoTaskItems();
})();
