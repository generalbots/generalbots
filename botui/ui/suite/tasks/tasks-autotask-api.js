"use strict";
(function () {
  var LIST_TIMEOUT_MS = 15000;
  var latestRequest = 0;

  function authHeaders() {
    var session = window.GBSessionCompat;
    return session ? session.headers(null, { management: true }) : {};
  }

  function esc(s) {
    var d = document.createElement("div");
    d.textContent = s == null ? "" : String(s);
    return d.innerHTML;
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

  function loadItems() {
    var list = listEl();
    if (!list) return;
    var botId = resolveBotId();
    var url = "/api/autotask/tasks" + (botId ? "?bot_id=" + encodeURIComponent(botId) : "");
    var request = ++latestRequest;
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
        target.innerHTML = '<div class="autotask-items-empty">Could not load AutoTask items.</div>';
      }
    }, LIST_TIMEOUT_MS);
    return fetch(url, { headers: authHeaders() })
      .then(function (r) {
        if (!r.ok) throw new Error("AutoTask list request failed (" + r.status + ")");
        return r.json();
      })
      .then(function (rows) {
        if (timedOut || request !== latestRequest) return;
        var target = listEl();
        if (!target || !target.isConnected) return;
        if (!Array.isArray(rows) || !rows.length) {
          target.innerHTML =
            '<div class="autotask-items-empty">No AutoTask items yet — create one above.</div>';
          return;
        }
        target.innerHTML = rows
          .map(function (row) {
            var title = row.title || "automation";
            var status = row.status || "pending";
            var when = formatCreatedAt(row.created_at);
            return (
              '<div class="autotask-item" data-item-id="' + esc(row.id) + '">' +
              '<span class="autotask-item-status st-' + esc(status) + '">' + esc(status) + "</span>" +
              '<span class="autotask-item-title" title="' + esc(row.intent || "") + '">' + esc(title) + "</span>" +
              '<span class="autotask-item-date">' + esc(when) + "</span>" +
              '<button class="autotask-item-edit" title="Edit the .bas this item produced" data-item-edit="' +
              esc(row.id) + '">' + (window.GBIcons ? window.GBIcons.html("pencil", 14) : "") + '</button>' +
              "</div>"
            );
          })
          .join("");
        target.querySelectorAll("[data-item-edit]").forEach(function (btn) {
          btn.addEventListener("click", function () {
            editItemSource(btn.getAttribute("data-item-edit"));
          });
        });
      })
      .catch(function () {
        if (timedOut || request !== latestRequest) return;
        var target = listEl();
        if (target && target.isConnected) {
          target.innerHTML = '<div class="autotask-items-empty">Could not load AutoTask items.</div>';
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
