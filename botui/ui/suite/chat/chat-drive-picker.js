"use strict";

// Drive picker overlay shared by the chat composer and the assistant composer
// (#1693, #3290). `open()` with no argument keeps the chat behaviour: the
// picked file is appended to the chat's `#messageFile` input. A shell that has
// its own attachment pipeline passes `open({ apiFetch, scope, onFile })` and
// receives the `File` directly instead.
window.GBDrivePicker = window.GBDrivePicker || (function () {
  var overlay = null;
  var listEl = null;
  var crumbEl = null;
  var statusEl = null;
  var searchEl = null;
  var options = null;
  // Element that opened the dialog: closing puts the caret back on it, so a
  // keyboard user never lands on <body> after Escape or after attaching.
  var opener = null;
  var currentPath = "";
  var currentItems = [];
  var loading = false;
  var loadToken = 0;
  var opening = null;
  var requestController = null;

  function owner() {
    return JSON.stringify([window.GBSession?.credentialVersion?.(), window.__GB_SESSION__?.user_id,
      window.GBSessionIsolation?.currentScope?.(), window.ChatState?.currentUserId,
      window.ChatState?.currentBotId, window.ChatState?.currentSessionId, window.GBTabs?.state?.activeTabId]);
  }

  function current(token) {
    if (!opening || token !== loadToken || !overlay?.isConnected) return false;
    if (opening.owner === owner()) return true;
    close();
    return false;
  }

  function t(key, fallback) {
    return typeof window.gbT === "function" ? window.gbT(key, fallback) : fallback;
  }

  /* #3294 — an opened picker keeps whatever scope it was given, but the plain
     "Attach from Drive" button in the chat composer defaults to the bot tree,
     while a signed-in person's own files live under the user scope (that is what
     the assistant composer passes). Default to the caller's own files when we
     know who they are, and only fall back to the bot tree for anonymous chat. */
  function defaultScope() {
    try {
      if (window.ChatState && window.ChatState.currentUserId) { return "user"; }
    } catch (e) { }
    return "bot";
  }

  function scope() {
    return (options && options.scope) || defaultScope();
  }

  function bucket() {
    return (options && options.bucket) || "";
  }

  function token() {
    try {
      if (typeof window.getChatAccessToken === "function") return window.getChatAccessToken() || "";
      if (window.GBSecurity && typeof window.GBSecurity.getToken === "function") {
        return window.GBSecurity.getToken() || "";
      }
      return "";
    } catch (e) {
      return "";
    }
  }

  function headers(extra) {
    if (window.GBSecurity?.buildAuthHeaders) return window.GBSecurity.buildAuthHeaders(extra || {});
    var value = token();
    var base = extra || {};
    if (value) base.Authorization = "Bearer " + value;
    return base;
  }

  function request(path, init) {
    if (!current(loadToken)) return Promise.reject(new Error("Drive picker closed"));
    init = Object.assign({}, init, {
      cache: "no-store", mode: "same-origin", credentials: "same-origin", redirect: "error",
      signal: requestController?.signal,
    });
    if (options && typeof options.apiFetch === "function") {
      return options.apiFetch(path, init);
    }
    return window.GBSession?.fetch ? window.GBSession.fetch(path, init) : fetch(path, init);
  }

  function formatSize(bytes) {
    var n = Number(bytes) || 0;
    if (n < 1024) return n + " B";
    if (n < 1024 * 1024) return Math.round(n / 1024) + " KB";
    return (n / (1024 * 1024)).toFixed(1) + " MB";
  }

  function close() {
    if (requestController) requestController.abort();
    requestController = null;
    opening = null;
    // Only reclaim the caret when the dialog (or nothing) still owns it: a shell
    // that moves focus while handling `onFile` keeps its own target (#3290).
    var active = typeof document.activeElement !== "undefined" ? document.activeElement : null;
    var ownsFocus = !active || active === document.body ||
      !!(overlay && typeof overlay.contains === "function" && overlay.contains(active));
    if (overlay) overlay.remove();
    document.removeEventListener("keydown", onPickerKey);
    overlay = null;
    listEl = null;
    crumbEl = null;
    statusEl = null;
    searchEl = null;
    options = null;
    currentPath = "";
    currentItems = [];
    loading = false;
    loadToken++;
    var back = opener;
    opener = null;
    if (ownsFocus && back && typeof back.focus === "function") {
      try { back.focus(); } catch (e) {   }
    }
  }

  function onPickerKey(event) {
    if (event.key === "Escape" && overlay) {
      event.preventDefault();
      close();
    }
  }

  function ensureOverlay() {
    if (overlay) return;
    overlay = document.createElement("div");
    overlay.className = "gb-drive-picker-overlay";
    overlay.innerHTML =
      '<div class="gb-drive-picker" role="dialog" aria-modal="true">' +
      '<div class="gb-drive-picker-head">' +
      '<span class="gb-drive-picker-title"></span>' +
      '<input type="search" class="gb-drive-picker-search" />' +
      '<button type="button" class="gb-drive-picker-close"></button>' +
      "</div>" +
      '<div class="gb-drive-picker-crumb"></div>' +
      '<div class="gb-drive-picker-status" role="status" aria-live="polite" aria-atomic="true" hidden></div>' +
      '<div class="gb-drive-picker-list" role="list"></div>' +
      "</div>";

    var title = t("drive-picker-title", "Attach from Drive");
    var dialog = overlay.querySelector(".gb-drive-picker");
    if (dialog) dialog.setAttribute("aria-label", title);
    overlay.querySelector(".gb-drive-picker-title").textContent = title;

    var closeBtn = overlay.querySelector(".gb-drive-picker-close");
    closeBtn.textContent = "\u00d7";
    closeBtn.setAttribute("aria-label", t("action-close", "Close"));

    searchEl = overlay.querySelector(".gb-drive-picker-search");
    if (searchEl) {
      searchEl.placeholder = t("drive-picker-search", "Search this folder");
      searchEl.setAttribute("aria-label", t("drive-picker-search", "Search this folder"));
      searchEl.addEventListener("input", function () {
        if (loading) return;
        renderList(searchEl.value);
      });
    }

    closeBtn.addEventListener("click", close);
    overlay.addEventListener("click", function (event) {
      if (event.target === overlay) close();
    });
    document.addEventListener("keydown", onPickerKey);
    document.body.appendChild(overlay);
    listEl = overlay.querySelector(".gb-drive-picker-list");
    crumbEl = overlay.querySelector(".gb-drive-picker-crumb");
    statusEl = overlay.querySelector(".gb-drive-picker-status");
  }

  function setStatus(text) {
    if (!statusEl) return;
    statusEl.hidden = !text;
    statusEl.textContent = text || "";
  }

  function crumb(path) {
    if (!crumbEl) return;
    crumbEl.innerHTML = "";
    var root = document.createElement("button");
    root.type = "button";
    root.className = "gb-drive-picker-crumb-btn";
    root.textContent = t("chat-drive", "Drive");
    root.addEventListener("click", function () { load(""); });
    crumbEl.appendChild(root);
    var parts = String(path || "").split("/").filter(Boolean);
    var walked = "";
    parts.forEach(function (part) {
      walked += (walked ? "/" : "") + part;
      var next = walked;
      var sep = document.createElement("span");
      sep.className = "gb-drive-picker-sep";
      sep.textContent = "/";
      crumbEl.appendChild(sep);
      var btn = document.createElement("button");
      btn.type = "button";
      btn.className = "gb-drive-picker-crumb-btn";
      btn.textContent = part;
      btn.addEventListener("click", function () { load(next); });
      crumbEl.appendChild(btn);
    });
  }

  function row(item) {
    var el = document.createElement("button");
    el.type = "button";
    el.className = "gb-drive-picker-row" + (item.is_dir ? " is-dir" : "");
    el.setAttribute("role", "listitem");
    var icon = document.createElement("span");
    icon.className = "gb-drive-picker-icon";
    icon.textContent = item.is_dir ? "📁" : "📄";
    el.appendChild(icon);
    var name = document.createElement("span");
    name.className = "gb-drive-picker-name";
    name.textContent = item.name;
    el.appendChild(name);
    var meta = document.createElement("span");
    meta.className = "gb-drive-picker-meta";
    meta.textContent = item.is_dir ? t("drive-picker-folder", "folder") : formatSize(item.size);
    el.appendChild(meta);
    if (!item.is_dir) {
      var attach = document.createElement("span");
      attach.className = "gb-drive-picker-attach";
      attach.textContent = t("chat-attach-label", "Attach");
      el.appendChild(attach);
    }
    el.addEventListener("click", function () {
      if (item.is_dir) load(item.path);
      else attachFile(item);
    });
    return el;
  }

  function renderList(filter) {
    if (!listEl) return;
    var needle = String(filter || "").trim().toLowerCase();
    listEl.innerHTML = "";
    var shown = 0;
    currentItems.forEach(function (item) {
      if (needle && String(item.name).toLowerCase().indexOf(needle) < 0) return;
      listEl.appendChild(row(item));
      shown++;
    });
    if (!currentItems.length) {
      setStatus(t("drive-picker-empty", "This folder is empty."));
    } else if (!shown) {
      setStatus(t("drive-picker-no-match", "No files match your search."));
    } else {
      setStatus("");
    }
  }

  function load(path) {
    ensureOverlay();
    var token = ++loadToken;
    if (!current(token)) return;
    if (requestController) requestController.abort();
    requestController = typeof AbortController === "function" ? new AbortController() : null;
    currentPath = path || "";
    loading = true;
    crumb(currentPath);
    if (searchEl) searchEl.value = "";
    currentItems = [];
    setStatus(t("drive-picker-loading", "Loading…"));
    listEl.innerHTML = "";
    var url = "/api/files/list?scope=" + encodeURIComponent(scope());
    if (bucket()) url += "&bucket=" + encodeURIComponent(bucket());
    url += "&path=" + encodeURIComponent(currentPath);
    request(url, { headers: headers() })
      .then(function (response) {
        if (!response.ok) throw new Error("HTTP " + response.status);
        return response.json();
      })
      .then(function (items) {
        if (!current(token)) return;
        var list = Array.isArray(items) ? items : [];
        currentItems = list
          .filter(function (item) { return item && item.name; })
          .sort(function (a, b) {
            if (!!a.is_dir !== !!b.is_dir) return a.is_dir ? -1 : 1;
            return String(a.name).localeCompare(String(b.name));
          });
        loading = false;
        renderList("");
      })
      .catch(function (error) {
        if (!current(token)) return;
        loading = false;
        setStatus(t("drive-picker-list-error", "Could not list Drive") + ": " +
          (error && error.message ? error.message : error));
      });
  }

  function attachFile(item) {
    var token = loadToken;
    if (!current(token)) return;
    var target = document.getElementById("messageFile");
    var limit = options && options.maxBytes ? options.maxBytes : 0;
    if (limit && Number(item.size) > limit) {
      setStatus(t("drive-picker-too-big", "File too large (50 MB per file limit)") + ": " + item.name);
      return;
    }
    setStatus(t("drive-picker-attaching", "Attaching") + ": " + item.name);
    var body = { path: item.path, scope: scope() };
    if (bucket()) body.bucket = bucket();
    request("/api/files/download-binary", {
      method: "POST",
      headers: headers({ "Content-Type": "application/json" }),
      body: JSON.stringify(body)
    })
      .then(function (response) {
        if (!response.ok) throw new Error("HTTP " + response.status);
        if (!current(token)) return null;
        return response.blob();
      })
      .then(function (blob) {
        if (!current(token) || !blob) return;
        if (limit && blob.size > limit) {
          setStatus(t("drive-picker-too-big", "File too large (50 MB per file limit)") + ": " + item.name);
          return;
        }
        var file = new File([blob], item.name, {
          type: blob.type || "application/octet-stream"
        });
        if (options && typeof options.onFile === "function") {
          options.onFile(file);
          if (current(token)) close();
          return;
        }
        var input = document.getElementById("messageFile");
        if (input !== target) { close(); return; }
        if (!input) throw new Error(t("drive-picker-no-target", "The message box is not available."));
        var transfer = new DataTransfer();
        Array.prototype.slice.call(input.files || []).forEach(function (existing) {
          transfer.items.add(existing);
        });
        transfer.items.add(file);
        input.files = transfer.files;
        input.dispatchEvent(new Event("change", { bubbles: true }));
        close();
        if (typeof notify === "function") {
          notify(t("chat-notify-attached-from-drive", "Attached from Drive: ") + item.name, "success");
        }
      })
      .catch(function (error) {
        if (!current(token)) return;
        setStatus(t("drive-picker-attach-error", "Could not attach") + ": " +
          (error && error.message ? error.message : error));
      });
  }

  // Everything a decorator needs to act on the folder the person is looking at:
  // the scope/bucket the picker was opened with and the path it currently shows.
  function state() {
    return {
      scope: scope(),
      bucket: bucket(),
      path: currentPath,
      items: currentItems.slice(),
      opening: opening,
      generation: loadToken
    };
  }

  // Re-list the folder in place (after an upload), keeping the picker open.
  function reload() {
    if (!overlay) return;
    load(currentPath);
  }

  // POST /api/files/write with this picker's scope, bucket and auth, so a
  // caller (the upload decorator) never guesses where the open folder lives or
  // duplicates the token lookup. The body is the assistant's (#3294):
  // { bucket?, path, content (base64), scope }.
  function write(body) {
    return request("/api/files/write", {
      method: "POST",
      headers: headers({ "Content-Type": "application/json" }),
      body: JSON.stringify(body || {})
    });
  }

  // `opts` is optional. Without it the picker appends the file to the chat
  // composer (`#messageFile`); with `onFile` it hands the `File` to the caller.
  // `apiFetch` lets a shell reuse its own auth/retry wrapper (assistant).
  function open(opts) {
    if (overlay) close();
    options = opts || null;
    opening = { owner: owner() };
    opener = typeof document.activeElement !== "undefined" ? document.activeElement : null;
    ensureOverlay();
    load("");
    if (searchEl) searchEl.focus();
  }

  function injectButton() {
    if (document.getElementById("driveAttachBtn")) return;
    var fileBtn = document.getElementById("fileBtn");
    if (!fileBtn || !fileBtn.parentNode) return;
    var button = document.createElement("button");
    button.type = "button";
    button.id = "driveAttachBtn";
    button.className = "file-btn";
    button.title = t("chat-attach-from-drive", "Attach from Drive");
    button.setAttribute("aria-label", t("chat-attach-from-drive", "Attach from Drive"));
    button.innerHTML =
      '<svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true">' +
      '<path d="M3 7a2 2 0 0 1 2-2h5l2 2h7a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/>' +
      "</svg>";
    button.addEventListener("click", function (event) {
      event.preventDefault();
      open();
    });
    fileBtn.parentNode.insertBefore(button, fileBtn.nextSibling);
  }

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", injectButton);
  } else {
    injectButton();
  }
  document.addEventListener("gb-chat-ready", injectButton);
  ["gb:auth:login", "gb:auth:logout", "gb:session:cleared", "gb-chat-session-changed",
    "gb-tab-focused", "gb-bot-changed", "pagehide"].forEach(function (name) {
    window.addEventListener(name, function () { if (overlay) close(); });
  });
  document.addEventListener("gb-window-close", function (event) {
    if (overlay && (event.detail?.id === "chat" || event.detail?.id === "assistant")) close();
  });

  return { open: open, state: state, reload: reload, write: write };
})();
