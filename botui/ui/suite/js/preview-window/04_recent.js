"use strict";
/* #4016 — Recent previews scoped to account/workspace, with explicit return. */
(function (window, document) {
  var N = document.__gb_mod_preview_window;
  if (!N) return;
  var LIMIT = 8;
  var STORAGE_PREFIX = "gb-preview-recent:v1:";
  var entries = [];
  var activeScope = null;
  var panelTrigger = null;

  function t(key, fallback, params) {
    var text = window.gbT ? window.gbT(key, fallback, params) : fallback;
    text = text == null ? fallback : String(text);
    Object.keys(params || {}).forEach(function (name) {
      text = text.replace(new RegExp("\\{\\s*\\$?" + name + "\\s*\\}", "g"), String(params[name]));
    });
    return text;
  }

  function hash(value) {
    var h = 5381;
    var text = String(value || "");
    for (var i = 0; i < text.length; i += 1) h = ((h << 5) + h + text.charCodeAt(i)) >>> 0;
    return h.toString(36);
  }

  function scopeKey() {
    var session = window.__GB_SESSION__ || {};
    var user = session.user || {};
    var id = session.user_id || session.id || session.sub || user.id || user.user_id || "";
    var workspace = session.workspace_id || session.workspace || session.org_id ||
      session.organization_id || session.organizationId || session.branch_id ||
      window.__GB_ORGANIZATION_ID__ || user.workspace_id || user.org_id ||
      user.organization_id || user.organizationId || "";
    var branch = session.branch_id || user.branch_id || "";
    var bot = session.bot_id || session.bot_name || user.bot_id || "";
    var identity = String(id) + "|" + String(workspace);
    if (branch && String(branch) !== String(workspace)) identity += "|" + String(branch);
    if (bot) identity += "|" + String(bot);
    return STORAGE_PREFIX + hash(identity);
  }

  function storage() {
    try { return window.localStorage; } catch (e) { return null; }
  }

  function ensureScope() {
    var key = scopeKey();
    if (activeScope === key) return;
    activeScope = key;
    entries = [];
    try {
      var raw = storage() && storage().getItem(key);
      var parsed = raw ? JSON.parse(raw) : [];
      if (Array.isArray(parsed)) {
        entries = parsed.map(normalizeStoredEntry).filter(Boolean).slice(0, LIMIT);
      }
    } catch (e) { entries = []; }
  }

  function normalizeStoredEntry(entry) {
    if (!entry || typeof entry.origin !== "string" || typeof entry.fileId !== "string" ||
        typeof entry.path !== "string" || !entry.path.trim() || typeof entry.conversation !== "string") {
      return null;
    }
    var path = entry.path.trim();
    var timestamp = Number(entry.timestamp);
    var zoom = Number(entry.zoom);
    var scrollTop = Number(entry.scrollTop);
    return Object.assign({}, entry, {
      path: path,
      name: typeof entry.name === "string" && entry.name ? entry.name : baseName(path),
      location: typeof entry.location === "string" && entry.location ? entry.location : parentPath(path),
      source: entry.conversation ? "chat" : "drive",
      version: typeof entry.version === "string" ? entry.version : "",
      available: entry.available !== false,
      updated: entry.updated === true,
      timestamp: Number.isFinite(timestamp) && timestamp >= 0 ? timestamp : 0,
      zoom: Number.isFinite(zoom) && zoom > 0 ? zoom : 1,
      fit: entry.fit !== false,
      scrollTop: Number.isFinite(scrollTop) && scrollTop >= 0 ? scrollTop : 0,
      files: Array.isArray(entry.files) ? entry.files.filter(function (file) {
        return typeof file === "string" && !!file;
      }).slice(0, 200) : []
    });
  }

  function save() {
    try {
      var store = storage();
      if (store && typeof store.setItem === "function") store.setItem(scopeKey(), JSON.stringify(entries));
    } catch (e) { /* storage unavailable / private mode */ }
  }

  function originOf(state) {
    var conversation = state && state.conversation ? String(state.conversation) : "";
    return conversation ? "chat:" + conversation : "drive";
  }

  function parentPath(path) {
    var clean = String(path || "").replace(/^\/+/, "");
    var index = clean.lastIndexOf("/");
    return index > 0 ? clean.slice(0, index) : "/";
  }

  function baseName(path) {
    var clean = String(path || "").replace(/\/+$/, "");
    return clean.split("/").pop() || "file";
  }

  function findIndex(origin, fileId) {
    for (var i = 0; i < entries.length; i += 1) {
      if (entries[i].origin === origin && entries[i].fileId === fileId) return i;
    }
    return -1;
  }

  function currentIdentity(state) {
    if (!state || !state.path) return null;
    var origin = originOf(state);
    return { origin: origin, fileId: origin + "::" + state.path };
  }

  function captureView(state, body) {
    ensureScope();
    var identity = currentIdentity(state);
    if (!identity) return;
    var index = findIndex(identity.origin, identity.fileId);
    if (index === -1) return;
    entries[index].zoom = state.zoom || 1;
    entries[index].fit = state.fit !== false;
    entries[index].scrollTop = body ? Number(body.scrollTop) || 0 : 0;
    save();
  }

  function record(state, signature, body) {
    ensureScope();
    var identity = currentIdentity(state);
    if (!identity) return;
    var previousIndex = findIndex(identity.origin, identity.fileId);
    var previous = previousIndex === -1 ? null : entries[previousIndex];
    var version = signature == null ? "" : String(signature);
    var entry = {
      origin: identity.origin,
      fileId: identity.fileId,
      conversation: String(state.conversation || ""),
      path: String(state.path),
      name: baseName(state.path),
      source: state.conversation ? "chat" : "drive",
      location: parentPath(state.path),
      files: Array.isArray(state.files) ? state.files.slice(0, 200) : [],
      version: version,
      available: true,
      updated: !!(previous && previous.version && version && previous.version !== version),
      timestamp: Date.now(),
      zoom: state.zoom || 1,
      fit: state.fit !== false,
      scrollTop: body ? Number(body.scrollTop) || 0 : 0
    };
    entries = [entry].concat(entries.filter(function (item) {
      return item.origin !== identity.origin || item.fileId !== identity.fileId;
    })).slice(0, LIMIT);
    save();
    renderList();
  }

  function prepareOpen(options) {
    var opts = options || {};
    return {
      zoom: Number(opts.zoom) > 0 ? Number(opts.zoom) : 1,
      fit: opts.fit === undefined ? true : opts.fit !== false,
      scrollTop: Number(opts.scrollTop) > 0 ? Number(opts.scrollTop) : 0
    };
  }

  function restoreView(state, body) {
    if (!body || !state) return;
    body.scrollTop = Number(state.restoreScroll) || 0;
    state.restoreScroll = 0;
  }

  function markMissing(state, error) {
    var message = String(error && error.message || "");
    if (!/HTTP 404/.test(message)) return false;
    ensureScope();
    var identity = currentIdentity(state);
    if (!identity) return false;
    var index = findIndex(identity.origin, identity.fileId);
    if (index === -1) return false;
    entries[index].available = false;
    entries[index].updated = false;
    save();
    renderList();
    return true;
  }

  function relativeTime(timestamp) {
    var delta = Math.max(0, Date.now() - Number(timestamp || 0));
    var minutes = Math.floor(delta / 60000);
    if (minutes < 1) return t("preview-recent-just-now", "just now");
    if (minutes < 60) return t("preview-recent-minutes", "{count} min ago", { count: minutes });
    var hours = Math.floor(minutes / 60);
    if (hours < 24) return t("preview-recent-hours", "{count} h ago", { count: hours });
    return t("preview-recent-days", "{count} d ago", { count: Math.floor(hours / 24) });
  }

  function sourceLabel(entry) {
    if (entry.source === "drive") return t("preview-recent-source-drive", "Drive");
    var label = t("preview-recent-source-chat", "Chat");
    return entry.conversation ? label + " · " + entry.conversation : label;
  }

  function currentEntry() {
    var identity = currentIdentity(N.state);
    if (!identity) return false;
    var index = findIndex(identity.origin, identity.fileId);
    return index === -1 ? false : entries[index];
  }

  function setStatus(message) {
    var node = N.byId("gbPreviewRecentStatus");
    if (node) node.textContent = message || "";
  }

  function renderList() {
    ensureScope();
    var list = N.byId("gbPreviewRecentList");
    var toggle = N.byId("gbPreviewRecentToggle");
    if (toggle) {
      var label = t("preview-recent-toggle", "Recent previews");
      var countText = entries.length ? " (" + entries.length + ")" : "";
      toggle.textContent = label + countText;
      toggle.setAttribute("aria-label", label + countText);
    }
    if (!list) return;
    while (list.children.length) list.removeChild(list.children[0]);
    if (!entries.length) {
      var empty = document.createElement("p");
      empty.className = "gb-preview-recent-empty";
      empty.setAttribute("role", "status");
      empty.textContent = t("preview-recent-empty", "No recent previews yet.");
      list.appendChild(empty);
      return;
    }
    var current = currentEntry();
    entries.forEach(function (entry, index) {
      var row = document.createElement("div");
      row.className = "gb-preview-recent-row";
      row.setAttribute("role", "listitem");
      row.setAttribute("data-recent-origin", entry.origin);
      row.setAttribute("data-recent-file-id", entry.fileId);
      var open = document.createElement("button");
      open.type = "button";
      open.className = "gb-preview-recent-open";
      open.setAttribute("data-recent-open", String(index));
      open.setAttribute("aria-label", t("preview-recent-open", "Open {name}", { name: entry.name }));
      if (current === entry) {
        open.classList.add("is-current");
        open.setAttribute("aria-current", "true");
      }
      var name = document.createElement("span");
      name.className = "gb-preview-recent-name";
      name.textContent = entry.name;
      var meta = document.createElement("span");
      meta.className = "gb-preview-recent-meta";
      meta.textContent = [sourceLabel(entry), entry.location || "/", relativeTime(entry.timestamp)].join(" · ");
      open.appendChild(name);
      open.appendChild(meta);
      if (entry.available === false) {
        var missing = document.createElement("span");
        missing.className = "gb-preview-recent-badge is-missing";
        missing.textContent = t("preview-recent-missing", "Missing");
        open.appendChild(missing);
      } else if (entry.updated) {
        var updated = document.createElement("span");
        updated.className = "gb-preview-recent-badge is-updated";
        updated.textContent = t("preview-recent-updated", "Updated version");
        open.appendChild(updated);
      }
      var remove = document.createElement("button");
      remove.type = "button";
      remove.className = "gb-preview-recent-remove";
      remove.setAttribute("data-recent-remove", String(index));
      remove.setAttribute("aria-label", t("preview-recent-remove-label", "Remove {name} from recent previews", { name: entry.name }));
      remove.textContent = t("preview-recent-remove", "Remove");
      row.appendChild(open);
      row.appendChild(remove);
      list.appendChild(row);
    });
  }

  function isPanelOpen() {
    var panel = N.byId("gbPreviewRecentPanel");
    return !!(panel && !panel.hidden);
  }

  function closePanel(restoreFocus) {
    var panel = N.byId("gbPreviewRecentPanel");
    var toggle = N.byId("gbPreviewRecentToggle");
    if (panel) panel.hidden = true;
    if (toggle) toggle.setAttribute("aria-expanded", "false");
    if (restoreFocus && panelTrigger && typeof panelTrigger.focus === "function") panelTrigger.focus();
  }

  function openPanel() {
    ensureScope();
    renderList();
    var panel = N.byId("gbPreviewRecentPanel");
    var toggle = N.byId("gbPreviewRecentToggle");
    if (!panel) return;
    panelTrigger = toggle || document.activeElement;
    panel.hidden = false;
    if (toggle) toggle.setAttribute("aria-expanded", "true");
    var first = panel.querySelector && panel.querySelector("[data-recent-open]");
    if (first && typeof first.focus === "function") first.focus();
    else if (typeof toggle.focus === "function") toggle.focus();
  }

  function openEntry(entry) {
    if (!entry || typeof window.GBPreview.open !== "function") return;
    closePanel(false);
    window.GBPreview.open(entry.conversation, entry.path,
      Array.isArray(entry.files) && entry.files.length ? entry.files : null,
      { zoom: entry.zoom, fit: entry.fit, scrollTop: entry.scrollTop });
    setStatus("");
  }

  function removeAt(index) {
    if (index < 0 || index >= entries.length) return;
    var removed = entries.splice(index, 1)[0];
    save();
    renderList();
    setStatus(t("preview-recent-removed", "Removed from recent previews."));
    var next = N.byId("gbPreviewRecentList") && N.byId("gbPreviewRecentList").querySelector("[data-recent-open]");
    if (next && typeof next.focus === "function") next.focus();
    else {
      var toggle = N.byId("gbPreviewRecentToggle");
      if (toggle && typeof toggle.focus === "function") toggle.focus();
    }
    return removed;
  }

  function clearHistory() {
    ensureScope();
    entries = [];
    save();
    renderList();
    setStatus(t("preview-recent-history-cleared", "Recent previews cleared. Files were not deleted."));
  }

  function moveFocus(delta, absolute) {
    var list = N.byId("gbPreviewRecentList");
    if (!list) return;
    var buttons = list.querySelectorAll("[data-recent-open]");
    if (!buttons.length) return;
    var current = -1;
    for (var i = 0; i < buttons.length; i += 1) if (buttons[i] === document.activeElement) current = i;
    var next = absolute === "first" ? 0 : absolute === "last" ? buttons.length - 1 :
      Math.max(0, Math.min(buttons.length - 1, current === -1 ? 0 : current + delta));
    if (typeof buttons[next].focus === "function") buttons[next].focus();
  }

  function bind() {
    if (N._recentBound) return;
    N._recentBound = true;
    var toggle = N.byId("gbPreviewRecentToggle");
    var panel = N.byId("gbPreviewRecentPanel");
    var list = N.byId("gbPreviewRecentList");
    var clear = N.byId("gbPreviewRecentClear");
    var close = N.byId("gbPreviewRecentClose");
    if (toggle) toggle.addEventListener("click", function (event) {
      if (event && event.preventDefault) event.preventDefault();
      if (isPanelOpen()) closePanel(true); else openPanel();
    });
    if (clear) clear.addEventListener("click", function (event) {
      if (event && event.preventDefault) event.preventDefault();
      clearHistory();
    });
    if (close) close.addEventListener("click", function (event) {
      if (event && event.preventDefault) event.preventDefault();
      closePanel(true);
    });
    if (panel) panel.addEventListener("click", function (event) {
      var target = event.target;
      var openBtn = target && target.closest ? target.closest("[data-recent-open]") : null;
      if (openBtn) {
        if (event.preventDefault) event.preventDefault();
        var index = Number(openBtn.getAttribute("data-recent-open"));
        if (entries[index]) openEntry(entries[index]);
        return;
      }
      var removeBtn = target && target.closest ? target.closest("[data-recent-remove]") : null;
      if (removeBtn) {
        if (event.preventDefault) event.preventDefault();
        removeAt(Number(removeBtn.getAttribute("data-recent-remove")));
      }
    });
    if (list) list.addEventListener("keydown", function (event) {
      if (!event) return;
      if (event.key === "ArrowDown") { event.preventDefault(); moveFocus(1); }
      else if (event.key === "ArrowUp") { event.preventDefault(); moveFocus(-1); }
      else if (event.key === "Home") { event.preventDefault(); moveFocus(0, "first"); }
      else if (event.key === "End") { event.preventDefault(); moveFocus(0, "last"); }
    });
    document.addEventListener("gb:session:ready", function () { activeScope = null; ensureScope(); renderList(); });
    ensureScope();
    renderList();
  }

  N.recents = {
    record: record,
    captureView: captureView,
    prepareOpen: prepareOpen,
    restoreView: restoreView,
    markMissing: markMissing,
    isPanelOpen: isPanelOpen,
    closePanel: closePanel,
    openPanel: openPanel,
    clearHistory: clearHistory,
    removeAt: removeAt,
    entries: function () { ensureScope(); return entries.slice(); },
    scopeKey: scopeKey,
    storageKey: scopeKey
  };
  window.GBPreviewRecents = N.recents;
  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", bind);
  else bind();
})(window, document);
