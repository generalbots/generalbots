"use strict";
/* Version history and share link for the chat Drive picker (#3291).

   The dialog exists once, in /suite/drive/modules/97_file_actions.js
   (window.GBDriveFileActions); this module keeps P.driveHistory — the export
   03_drive_actions.js calls for the "versions" and "share-link" row actions —
   loads the shared module on first use and supplies the bot-scoped transport.

     POST /api/files/versions/list       {path, scope:"bot", bot}
     POST /api/files/versions/restore    {path, version, scope:"bot", bot}
     POST /api/files/share-link          {path, scope:"bot", bot} -> {token, url}

   `bucket` stays out on purpose: the picker is bot-scoped and the server
   resolves the bucket from the scope, as the sibling rename/delete calls do. */
(function () {
  var P = (window.GBChatAssistantParity = window.GBChatAssistantParity || {});
  var SHARED = "/suite/drive/modules/97_file_actions.js";
  /* The shared module speaks the Drive app's catalogue keys; the picker keeps
     its chat-drive-parity-* keys so the wording does not change. */
  var KEYS = {
    "versions-title": "chat-drive-parity-versions",
    "versions-loading": "chat-drive-parity-versions-loading",
    "versions-empty": "chat-drive-parity-versions-empty",
    "action-restore": "chat-drive-parity-versions-restore",
    "drive-close": "chat-drive-parity-close",
    "drive-creating-secure-link": "chat-drive-parity-link-creating",
    "drive-versions-failed": "chat-drive-parity-versions-failed",
    "drive-versions-restore-failed": "chat-drive-parity-versions-restore-failed",
    "drive-version-restored": "chat-drive-parity-versions-restored",
    "drive-link-copied": "chat-drive-parity-link-copied",
    "drive-copy-failed": "chat-drive-parity-copy-failed",
    "drive-link-failed": "chat-drive-parity-link-failed",
    "drive-share-link-title": "chat-drive-parity-share-link-title",
    "app-copy-link": "chat-drive-parity-copy-link"
  };
  var DENIED = {
    "drive-versions-failed": "chat-drive-parity-versions-denied",
    "drive-versions-restore-failed": "chat-drive-parity-versions-restore-denied",
    "drive-link-failed": "chat-drive-parity-link-denied"
  };
  var FAILURES = ["drive-versions-failed", "drive-versions-restore-failed", "drive-link-failed"];
  var refusal = null;
  var loading = null;
  var instance = null;

  function t(key, fallback) {
    var tr = typeof window.gbT === "function" ? window.gbT : null;
    function say(name) { return tr ? tr(name, fallback) : fallback; }
    if (refusal && FAILURES.indexOf(key) !== -1) {
      if (refusal.unavailable && refusal.message) return refusal.message;
      if (refusal.status === 403 && DENIED[key]) return say(DENIED[key]);
    }
    return say(KEYS[key] || key);
  }
  function logError(error, where) {
    var label = "assistant-parity:drive-history:" + where;
    if (typeof window.gbLogError === "function") window.gbLogError(error, label);
    else if (window.console && console.error) console.error(label, error);
  }
  function token() {
    try {
      if (typeof window.getChatAccessToken === "function") return window.getChatAccessToken() || "";
      if (window.GBSecurity && typeof window.GBSecurity.getToken === "function") {
        return window.GBSecurity.getToken() || "";
      }
      return sessionStorage.getItem("gb-access-token") || "";
    } catch (error) {
      return "";
    }
  }
  function botName() {
    return (window.ChatState && window.ChatState.currentBotName) ||
      window.__INITIAL_BOT_NAME__ || "default";
  }
  function transport(endpoint, payload) {
    refusal = null;
    if (typeof window.fetch !== "function") {
      return Promise.reject(new Error(t("chat-drive-parity-unavailable",
        "This action is unavailable in this deployment.")));
    }
    var body = Object.assign({}, payload || {}, { bot: botName() });
    var headers = { "Content-Type": "application/json" };
    var value = token();
    if (value) headers.Authorization = "Bearer " + value;
    return window.fetch("/api/files" + endpoint, {
      method: "POST", headers: headers, body: JSON.stringify(body)
    }).then(function (response) {
      if (response.status === 404 || response.status === 405) {
        var missing = new Error(t("chat-drive-parity-unavailable",
          "This action is unavailable in this deployment."));
        missing.unavailable = true;
        throw missing;
      }
      if (!response.ok) {
        var failure = new Error("HTTP " + response.status);
        failure.status = response.status;
        throw failure;
      }
      return response.json();
    }).catch(function (error) {
      refusal = error || null;
      if (error && !error.status && !error.unavailable) logError(error, "request");
      throw error;
    });
  }
  function shared() {
    if (window.GBDriveFileActions) return Promise.resolve(window.GBDriveFileActions);
    if (loading) return loading;
    loading = new Promise(function (resolve, reject) {
      var el = document.createElement("script");
      el.src = SHARED;
      el.onload = function () {
        if (window.GBDriveFileActions) resolve(window.GBDriveFileActions);
        else reject(new Error("GBDriveFileActions missing after " + SHARED));
      };
      el.onerror = function () { reject(new Error("could not load " + SHARED)); };
      (document.head || document.body).appendChild(el);
    });
    loading.catch(function () { loading = null; });
    return loading;
  }
  /* A restore rebuilds the picker rows, so the button that opened the dialog
     may be gone: fall back to the first row menu of the picker. */
  function pickerMenu() {
    var overlay = document.querySelector(".gb-drive-picker-overlay");
    return overlay ? overlay.querySelector(".gb-parity-drive-more") : null;
  }
  function refreshPicker() {
    var overlay = document.querySelector(".gb-drive-picker-overlay");
    if (!overlay) return;
    var crumbs = overlay.querySelectorAll(".gb-drive-picker-crumb-btn");
    var last = crumbs.length ? crumbs[crumbs.length - 1] : null;
    if (last && typeof last.click === "function") last.click();
  }
  function actions() {
    if (instance) return instance;
    instance = window.GBDriveFileActions.create({
      req: transport,
      t: t,
      scope: function () { return "bot"; },
      onRestored: refreshPicker,
      focusFallback: pickerMenu
    });
    return instance;
  }
  /* Only reached when the shared module itself cannot load: show it where the
     picker already reports status, and keep the console trail. */
  function report(message, error) {
    logError(error || new Error(message), "load");
    var overlay = document.querySelector(".gb-drive-picker-overlay");
    var status = overlay ? overlay.querySelector(".gb-parity-drive-status") : null;
    if (!status) return;
    status.hidden = false;
    status.textContent = message;
  }
  function focusTarget(data) {
    if (!data || !data.row) return null;
    return data.row.querySelector(".gb-parity-drive-more") || data.row;
  }
  var UNAVAILABLE = "This action is unavailable in this deployment.";

  P.driveHistory = {
    versions: function (data) {
      if (!data || !data.path) return;
      shared().then(function () {
        actions().versions({
          path: data.path,
          name: data.name,
          returnFocus: focusTarget(data)
        });
      }).catch(function (error) {
        report(t("chat-drive-parity-unavailable", UNAVAILABLE), error);
      });
    },
    share: function (data) {
      if (!data || !data.path) return;
      shared().then(function () {
        actions().share({ path: data.path });
      }).catch(function (error) {
        report(t("chat-drive-parity-unavailable", UNAVAILABLE), error);
      });
    }
  };
})();
