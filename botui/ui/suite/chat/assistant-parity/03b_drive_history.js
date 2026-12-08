"use strict";
(function () {
  // Version history and share link for the chat Drive picker. Same endpoints
  // and request shape as the Drive app (suite/drive/modules/98_actions_versions.js
  // and 98_actions_extra.js) and as 03_drive_actions.js next to this file:
  // POST /api/files/versions/list    {path, scope}
  // POST /api/files/versions/restore {path, version, scope}
  // POST /api/files/share-link       {path, scope} -> {token, url, ...}
  // `bucket` is omitted on purpose: the picker is bot-scoped and the server
  // resolves the bucket from the scope (as the sibling rename/delete calls do).
  var P = (window.GBChatAssistantParity = window.GBChatAssistantParity || {});
  var STYLE_ID = "gb-parity-drive-history-styles";
  var MODAL = "gb-parity-drive-versions";
  var ANNOUNCE = "gb-parity-drive-announce";
  var dialogEl = null;
  var announceTimer = null;
  var keyHandler = null;

  function t(key, fallback) {
    return typeof window.gbT === "function" ? window.gbT(key, fallback) : fallback;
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
  function injectStyles() {
    if (document.getElementById(STYLE_ID)) return;
    var style = document.createElement("style");
    style.id = STYLE_ID;
    style.textContent =
      "." + MODAL + "{position:fixed;inset:0;z-index:var(--z-top,4000);display:flex;align-items:center;justify-content:center;padding:var(--id-space-4);background:color-mix(in srgb, var(--id-overlay) 60%, transparent)}" +
      "." + MODAL + "-box{display:flex;flex-direction:column;width:min(560px,100%);max-height:min(80vh,640px);background:var(--gb-panel,var(--id-surface-solid));color:var(--gb-text,var(--id-ink));border:1px solid color-mix(in srgb, var(--id-line) 40%, transparent);border-radius:var(--id-radius-sm);box-shadow:0 10px 30px var(--id-overlay);overflow:hidden}" +
      "." + MODAL + "-head{display:flex;align-items:center;gap:var(--id-space-3);padding:var(--id-space-4);border-bottom:1px solid color-mix(in srgb, var(--id-line) 40%, transparent)}" +
      "." + MODAL + "-title{flex:1;min-width:0;margin:0;font-size:var(--id-text-md);font-weight:600;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}" +
      "." + MODAL + "-close{flex:0 0 auto;width:28px;height:28px;border:0;border-radius:var(--id-radius-sm);background:transparent;color:inherit;font-size:var(--id-text-xl);line-height:1;cursor:pointer}" +
      "." + MODAL + "-close:hover{background:color-mix(in srgb, var(--id-fill) 15%, transparent)}" +
      "." + MODAL + "-close:focus-visible{box-shadow:var(--id-focus)}" +
      "." + MODAL + "-body{flex:1;overflow-y:auto;padding:0 var(--id-space-4) var(--id-space-4);display:flex;flex-direction:column;gap:var(--id-space-2)}" +
      "." + MODAL + "-empty{margin:0;padding:var(--id-space-4) 0;text-align:center;font-size:var(--id-text-sm);color:var(--gb-muted,var(--id-muted));line-height:1.6}" +
      "." + MODAL + "-status{padding:0 var(--id-space-4);font-size:var(--id-text-xs);color:var(--gb-muted,var(--id-muted))}" +
      "." + MODAL + "-status:not(:empty){padding-bottom:var(--id-space-3)}" +
      "." + MODAL + "-row{display:flex;align-items:center;gap:var(--id-space-3);padding:var(--id-space-2) var(--id-space-3);border:1px solid color-mix(in srgb, var(--id-line) 40%, transparent);border-radius:var(--id-radius-sm)}" +
      "." + MODAL + "-when{display:block;font-size:var(--id-text-sm)}" +
      "." + MODAL + "-meta{display:block;font-size:var(--id-text-xs);color:var(--gb-muted,var(--id-muted))}" +
      "." + MODAL + "-info{flex:1;min-width:0}" +
      "." + ANNOUNCE + "{position:fixed;left:50%;bottom:24px;transform:translateX(-50%);z-index:var(--z-top,4000);max-width:min(460px,calc(100vw - 48px));padding:var(--id-space-2) var(--id-space-4);border:1px solid color-mix(in srgb, var(--id-line) 40%, transparent);border-radius:var(--id-radius-sm);background:var(--gb-panel,var(--id-surface-solid));color:var(--gb-text,var(--id-ink));box-shadow:0 6px 18px color-mix(in srgb, var(--id-overlay) 20%, transparent);font-size:var(--id-text-sm);text-align:center}" +
      "." + ANNOUNCE + ":empty{display:none}" +
      "." + ANNOUNCE + "-error{border-color:var(--id-danger-line);color:var(--id-danger-text,var(--id-danger))}";
    (document.head || document.body).appendChild(style);
  }
  function announce(message, isError) {
    var el = document.getElementById(ANNOUNCE);
    if (!el) {
      el = document.createElement("div");
      el.id = ANNOUNCE;
      el.className = ANNOUNCE;
      el.setAttribute("role", "status");
      el.setAttribute("aria-live", "polite");
      el.setAttribute("aria-atomic", "true");
      document.body.appendChild(el);
    }
    el.textContent = message || "";
    el.className = ANNOUNCE + (isError ? " " + ANNOUNCE + "-error" : "");
    if (announceTimer) clearTimeout(announceTimer);
    announceTimer = setTimeout(function () { el.textContent = ""; }, isError ? 8000 : 4000);
  }
  function copyText(value) {
    if (typeof window.gbCopyText === "function") {
      return Promise.resolve(window.gbCopyText(value));
    }
    var area = document.createElement("textarea");
    area.value = value;
    area.setAttribute("readonly", "readonly");
    area.setAttribute("aria-hidden", "true");
    area.style.cssText = "position:fixed;left:-9999px;top:0;opacity:0;";
    document.body.appendChild(area);
    area.select();
    var copied = false;
    try { copied = document.execCommand("copy"); } catch (error) { copied = false; }
    if (area.parentNode) area.parentNode.removeChild(area);
    return Promise.resolve(!!copied);
  }
  function stampLabel(stamp) {
    var parts = /^(\d{4})(\d{2})(\d{2})T(\d{2})(\d{2})(\d{2})(\d{3})Z$/.exec(stamp || "");
    if (!parts) return stamp || "";
    var when = new Date(parts[1] + "-" + parts[2] + "-" + parts[3] + "T" +
      parts[4] + ":" + parts[5] + ":" + parts[6] + "." + parts[7] + "Z");
    if (isNaN(when.getTime())) return stamp || "";
    try { return when.toLocaleString(undefined, { dateStyle: "short", timeStyle: "short" }); }
    catch (error) { return when.toLocaleString(); }
  }
  function send(path, body) {
    if (typeof window.fetch !== "function") {
      return Promise.reject(new Error(t("chat-drive-parity-unavailable",
        "This action is unavailable in this deployment.")));
    }
    var payload = Object.assign({}, body || {}, { bot: botName() });
    var headers = { "Content-Type": "application/json" };
    var value = token();
    if (value) headers.Authorization = "Bearer " + value;
    return window.fetch(path, {
      method: "POST", headers: headers, body: JSON.stringify(payload)
    }).then(function (response) {
      if (response.status === 403) {
        var denied = new Error("HTTP 403");
        denied.status = 403;
        throw denied;
      }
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
    });
  }
  function sizeLabel(bytes) {
    var value = Number(bytes) || 0;
    if (value <= 0) return "";
    if (value < 1024) return value + " B";
    if (value < 1024 * 1024) return (value / 1024).toFixed(1) + " KB";
    return (value / (1024 * 1024)).toFixed(1) + " MB";
  }
  function refreshPicker() {
    var overlay = document.querySelector(".gb-drive-picker-overlay");
    if (!overlay) return;
    var crumbs = overlay.querySelectorAll(".gb-drive-picker-crumb-btn");
    var last = crumbs.length ? crumbs[crumbs.length - 1] : null;
    if (last && typeof last.click === "function") last.click();
  }
  function closeDialog(restoreFocus) {
    if (!dialogEl) return;
    var target = dialogEl.__gbReturnFocus;
    if (keyHandler) {
      document.removeEventListener("keydown", keyHandler, true);
      keyHandler = null;
    }
    if (dialogEl.parentNode) dialogEl.parentNode.removeChild(dialogEl);
    dialogEl = null;
    if (restoreFocus === false) return;
    /* A restore rebuilds the picker rows, so the button that opened the dialog
       may be gone: fall back to the first row menu of the picker. */
    if (!target || !target.isConnected) {
      var overlay = document.querySelector(".gb-drive-picker-overlay");
      target = overlay ? overlay.querySelector(".gb-parity-drive-more") : null;
    }
    if (target && target.isConnected && typeof target.focus === "function") target.focus();
  }
  function openDialog(title, returnFocus) {
    injectStyles();
    closeDialog(false);
    dialogEl = document.createElement("div");
    dialogEl.className = MODAL;
    dialogEl.setAttribute("role", "dialog");
    dialogEl.setAttribute("aria-modal", "true");
    dialogEl.setAttribute("aria-labelledby", MODAL + "-title");
    dialogEl.__gbReturnFocus = returnFocus || null;
    var box = document.createElement("div");
    box.className = MODAL + "-box";
    var head = document.createElement("div");
    head.className = MODAL + "-head";
    var heading = document.createElement("h3");
    heading.className = MODAL + "-title";
    heading.id = MODAL + "-title";
    heading.textContent = title;
    var close = document.createElement("button");
    close.type = "button";
    close.className = MODAL + "-close";
    close.setAttribute("aria-label", t("chat-drive-parity-close", "Close"));
    close.textContent = "\u00d7";
    close.addEventListener("click", function () { closeDialog(true); });
    head.appendChild(heading);
    head.appendChild(close);
    var body = document.createElement("div");
    body.className = MODAL + "-body";
    var status = document.createElement("div");
    status.className = MODAL + "-status";
    status.setAttribute("role", "status");
    status.setAttribute("aria-live", "polite");
    status.setAttribute("aria-atomic", "true");
    box.appendChild(head);
    box.appendChild(body);
    box.appendChild(status);
    dialogEl.appendChild(box);
    dialogEl.addEventListener("click", function (event) {
      if (event.target === dialogEl) closeDialog(true);
    });
    document.body.appendChild(dialogEl);
    keyHandler = function (event) {
      if (event.key !== "Escape") return;
      event.preventDefault();
      event.stopPropagation();
      closeDialog(true);
    };
    document.addEventListener("keydown", keyHandler, true);
    close.focus();
    return { body: body, status: status, close: close };
  }
  function stateText(view, message) {
    view.body.textContent = "";
    var paragraph = document.createElement("p");
    paragraph.className = MODAL + "-empty";
    paragraph.textContent = message;
    view.body.appendChild(paragraph);
  }
  function renderList(view, versions, path) {
    view.body.textContent = "";
    if (!versions.length) {
      stateText(view, t("chat-drive-parity-versions-empty",
        "No previous versions recorded. Versions are saved when you overwrite a file."));
      return;
    }
    versions.forEach(function (version) {
      var row = document.createElement("div");
      row.className = MODAL + "-row";
      var info = document.createElement("div");
      info.className = MODAL + "-info";
      var when = document.createElement("span");
      when.className = MODAL + "-when";
      when.textContent = stampLabel(version.stamp) || String(version.version || "");
      var meta = document.createElement("span");
      meta.className = MODAL + "-meta";
      meta.textContent = sizeLabel(version.size);
      info.appendChild(when);
      info.appendChild(meta);
      var restore = document.createElement("button");
      restore.type = "button";
      restore.className = "gb-parity-drive-btn gb-parity-drive-btn-primary";
      restore.textContent = t("chat-drive-parity-versions-restore", "Restore");
      restore.addEventListener("click", function () {
        restore.disabled = true;
        restoreVersion(view, path, version.version);
      });
      row.appendChild(info);
      row.appendChild(restore);
      view.body.appendChild(row);
    });
  }
  function load(view, path, notice) {
    stateText(view, t("chat-drive-parity-versions-loading", "Loading versions..."));
    view.status.textContent = "";
    send("/api/files/versions/list", { path: path, scope: "bot" })
      .then(function (payload) {
        renderList(view, (payload && payload.versions) || [], path);
        if (notice) view.status.textContent = notice;
      }).catch(function (error) {
        if (error && !error.status) logError(error, "list");
        stateText(view, error && error.status === 403
          ? t("chat-drive-parity-versions-denied", "You do not have permission to see this file's history.")
          : error && error.unavailable ? error.message
            : t("chat-drive-parity-versions-failed", "Could not load the version history."));
      });
  }
  function restoreVersion(view, path, version) {
    view.status.textContent = "";
    send("/api/files/versions/restore", { path: path, version: version, scope: "bot" })
      .then(function () {
        refreshPicker();
        load(view, path, t("chat-drive-parity-versions-restored", "Version restored"));
      }).catch(function (error) {
        if (error && !error.status) logError(error, "restore");
        view.status.textContent = error && (error.status === 403)
          ? t("chat-drive-parity-versions-restore-denied", "You do not have permission to restore this version.")
          : t("chat-drive-parity-versions-restore-failed", "Could not restore this version.");
      });
  }
  function focusTarget(data) {
    if (!data || !data.row) return null;
    return data.row.querySelector(".gb-parity-drive-more") || data.row;
  }
  P.driveHistory = {
    versions: function (data) {
      if (!data || !data.path) return;
      var view = openDialog(t("chat-drive-parity-versions", "Version history") + ": " + data.name,
        focusTarget(data));
      load(view, data.path, "");
    },
    share: function (data) {
      if (!data || !data.path) return;
      injectStyles();
      announce(t("chat-drive-parity-link-creating", "Creating link..."), false);
      send("/api/files/share-link", { path: data.path, scope: "bot" })
        .then(function (link) {
          var raw = String((link && link.url) || "");
          if (!raw) throw new Error("share-link returned no url");
          var url = /^https?:\/\//i.test(raw) ? raw : window.location.origin + raw;
          return copyText(url).then(function (copied) {
            if (!copied) {
              announce(t("chat-drive-parity-copy-failed", "Could not copy the link to the clipboard."), true);
              return;
            }
            announce(t("chat-drive-parity-link-copied", "Link copied to clipboard"), false);
          });
        }).catch(function (error) {
          if (error && !error.status) logError(error, "share");
          if (error && error.status === 403) {
            announce(t("chat-drive-parity-link-denied", "You do not have permission to share this file."), true);
            return;
          }
          announce(error && error.unavailable ? error.message
            : t("chat-drive-parity-link-failed", "Could not create the share link."), true);
        });
    }
  };
})();
