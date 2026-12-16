"use strict";
/*
 * #3423 — one announcement path for success/error feedback.
 *
 * The visible toast is presentation, not a live region: it carries no
 * `role="status"`/`role="alert"`. Every message is announced exactly once
 * through `announce()` into the two `sr-only` regions below, so assistive
 * technology never hears the same toast twice. Identical messages inside
 * `DEDUPE_MS` are coalesced (visible count updated, no second announcement).
 * Errors and warnings stay on screen until dismissed and accept a `retry`
 * callback, so a rejected write never depends on a transient toast.
 */
if (typeof window !== "undefined" && window.GBToasts) {
} else {
const GBToasts = (() => {
  const STORAGE_KEY = "gb-notifications";
  const DEDUPE_MS = 4000;
  const ERROR_KINDS = { error: true, warning: true };

  function tr(key, fallback, params) {
    if (window.gbT) return window.gbT(key, fallback, params);
    var text = String(fallback == null ? key : fallback);
    if (params && typeof params === "object") {
      Object.keys(params).forEach((name) => {
        text = text.split("{" + name + "}").join(String(params[name]));
      });
    }
    return text;
  }
  let notifications = [];
  let serverFeed = [];
  let serverUnread = 0;
  let feedActions = null;
  let centerLastFocus = null;
  let centerKeyHandler = null;
  let initialized = false;
  const recent = new Map();
  const recentAnnouncements = new Map();
  const announceQueue = [];
  let announceBusy = false;
  const STYLE_ID = "gb-toast-shared-style";

  function ensureStyle() {
    if (!document || !document.head || document.getElementById(STYLE_ID)) return;
    var style = document.createElement("style");
    style.id = STYLE_ID;
    style.textContent =
      ".gb-toast-body{flex:1;min-width:0;}" +
      ".gb-toast-count{display:block;margin-top:2px;font-size:var(--id-text-xs);color:var(--id-warn-text);}" +
      ".gb-toast-retry{background:transparent;border:1px solid var(--id-line);border-radius:var(--id-radius-sm);" +
      "color:var(--id-ink);font-family:inherit;font-size:var(--id-text-xs);padding:2px 8px;cursor:pointer;}" +
      ".gb-toast-retry:hover{background:var(--id-hover-bg);}" +
      ".gb-toast-retry:focus-visible,.gb-toast-close:focus-visible,.gb-toast-action:focus-visible{outline:none;box-shadow:var(--id-focus);}" +
      ".gb-toast-retry[disabled]{opacity:.55;cursor:default;}";
    document.head.appendChild(style);
  }

  function init() {
    if (initialized) return;
    initialized = true;
    ensureAnnouncers();
    try {
      notifications = gbStoreGet(STORAGE_KEY, []);
    } catch (e) {
      notifications = [];
    }
  }

  function ensureAnnouncers() {
    if (!document || !document.body) return null;
    var polite = document.getElementById("gb-toast-live-polite");
    if (!polite) {
      polite = document.createElement("div");
      polite.id = "gb-toast-live-polite";
      polite.className = "sr-only";
      polite.setAttribute("role", "status");
      polite.setAttribute("aria-live", "polite");
      polite.setAttribute("aria-atomic", "true");
      document.body.appendChild(polite);
    }
    var assertive = document.getElementById("gb-toast-live-assertive");
    if (!assertive) {
      assertive = document.createElement("div");
      assertive.id = "gb-toast-live-assertive";
      assertive.className = "sr-only";
      assertive.setAttribute("role", "alert");
      assertive.setAttribute("aria-live", "assertive");
      assertive.setAttribute("aria-atomic", "true");
      document.body.appendChild(assertive);
    }
    return { polite: polite, assertive: assertive };
  }

  function announce(text, kind) {
    var regions = ensureAnnouncers();
    if (!regions || !text) return false;
    var label = String(text);
    var entryKind = kind === "error" ? "error" : "info";
    var key = entryKind + "\u0001" + label;
    var now = Date.now();
    recentAnnouncements.forEach(function (ts, entry) {
      if (now - ts > DEDUPE_MS) recentAnnouncements.delete(entry);
    });
    // The same message must not be written to the live region twice in a row;
    // callers that want a repeat still get one visible toast via show().
    if (recentAnnouncements.has(key)) return false;
    recentAnnouncements.set(key, now);
    announceQueue.push({ text: label, kind: entryKind });
    if (!announceBusy) pumpAnnouncements(regions);
    return true;
  }

  function pumpAnnouncements(regions) {
    regions = regions || ensureAnnouncers();
    if (!regions) { announceBusy = false; return; }
    var item = announceQueue.shift();
    if (!item) { announceBusy = false; return; }
    announceBusy = true;
    var target = item.kind === "error" ? regions.assertive : regions.polite;
    var other = item.kind === "error" ? regions.polite : regions.assertive;
    other.textContent = "";
    target.textContent = "";
    window.setTimeout(function () {
      target.textContent = item.text;
      window.setTimeout(function () {
        if (target.textContent === item.text) target.textContent = "";
        pumpAnnouncements(regions);
      }, 1200);
    }, 30);
  }

  function messageKey(title, message, kind) {
    return [kind || "info", title || "", message || ""].join("\u0001");
  }

  function remember(key) {
    var now = Date.now();
    recent.forEach(function (ts, entry) {
      if (now - ts > DEDUPE_MS) recent.delete(entry);
    });
    recent.set(key, now);
  }

  function isRecent(key) {
    var ts = recent.get(key);
    return typeof ts === "number" && Date.now() - ts <= DEDUPE_MS;
  }

  function persist() {
    try {
      localStorage.setItem(STORAGE_KEY, JSON.stringify(notifications.slice(0, 50)));
    } catch (e) { window.gbLogError ? gbLogError(e, "persist") : console.error("persist", e); }
  }

  function findByKey(key) {
    var nodes = document.querySelectorAll(".gb-toast");
    for (var i = nodes.length - 1; i >= 0; i -= 1) {
      if (nodes[i].getAttribute("data-gb-toast-key") === key) return nodes[i];
    }
    return null;
  }

  function bumpToast(toast) {
    if (!toast) return null;
    var count = parseInt(toast.getAttribute("data-gb-toast-count") || "1", 10) + 1;
    toast.setAttribute("data-gb-toast-count", String(count));
    var badge = toast.querySelector(".gb-toast-count");
    if (!badge) {
      badge = document.createElement("span");
      badge.className = "gb-toast-count";
      var body = toast.querySelector(".gb-toast-body");
      if (body) body.appendChild(badge);
    }
    badge.textContent = tr("toast-repeated", "Repeated {count} times", { count: count });
    return toast.id;
  }

  function show(title, message, kind, options) {
    ensureStyle();
    if (!initialized) init();
    kind = kind || "info";
    options = (options && typeof options === "object") ? options : {};
    var key = messageKey(title, message, kind);
    if (isRecent(key)) {
      var duplicate = findByKey(key);
      if (duplicate) return bumpToast(duplicate);
      return null;
    }
    remember(key);
    const appId = options.appId || options.app || null;
    const params = options.params || {};
    const label = options.label || tr("toast-open", "Open");
    const persistent = options.persistent === true || ERROR_KINDS[kind] === true;
    const retry = typeof options.retry === "function" ? options.retry : null;
    const onAction = typeof options.onAction === "function" ? options.onAction : null;
    // A server notification stays in the server feed; the toast is presentation
    // only, so it is not duplicated into the local history.
    const ephemeral = options.ephemeral === true;
    const id = "gb-toast-" + Date.now() + "-" + Math.floor(Math.random() * 1000);
    const toast = document.createElement("div");
    toast.id = id;
    toast.className = "gb-toast gb-toast-" + kind;
    toast.setAttribute("data-gb-toast-key", key);
    toast.setAttribute("data-gb-toast-count", "1");
    toast.setAttribute("data-gb-toast-persistent", persistent ? "true" : "false");
    var actionHtml = "";
    if (appId) {
      actionHtml = '<button class="gb-toast-action" data-app="' + esc(appId) + '">' + esc(label) + "</button>";
    }
    if (retry) {
      actionHtml += '<button class="gb-toast-retry" type="button">' + esc(options.retryLabel || tr("action-retry", "Retry")) + "</button>";
    }
    toast.innerHTML =
      '<div class="gb-toast-icon">' + iconFor(kind) + "</div>" +
      '<div class="gb-toast-body"><div class="gb-toast-title">' + esc(title) + '</div><div class="gb-toast-msg">' + esc(message) + "</div></div>" +
      actionHtml +
      '<button class="gb-toast-close" type="button" aria-label="' + esc(tr("toast-dismiss", "Dismiss")) + '" title="' + esc(tr("toast-dismiss", "Dismiss")) + '">' + (window.GBIcons ? window.GBIcons.html("close", 14) : "") + "</button>";
    document.body.appendChild(toast);
    announce([title, message].filter(Boolean).join(": ").trim(), kind);
    const closeBtn = toast.querySelector(".gb-toast-close");
    if (closeBtn) closeBtn.addEventListener("click", () => dismiss(toast));
    const actionBtn = toast.querySelector(".gb-toast-action");
    if (actionBtn && appId) {
      actionBtn.addEventListener("click", function () {
        if (window.WindowManager && typeof window.WindowManager.openDeepLink === "function") {
          window.WindowManager.openDeepLink(appId, params);
        } else if (typeof window.openDeepLink === "function") {
          window.openDeepLink(appId, params);
        }
        if (onAction) onAction();
        dismiss(toast);
      });
    }
    const retryBtn = toast.querySelector(".gb-toast-retry");
    if (retryBtn && retry) {
      retryBtn.addEventListener("click", function () {
        if (retryBtn.disabled) return;
        retryBtn.disabled = true;
        retryBtn.setAttribute("aria-busy", "true");
        var release = function (error) {
          if (error) {
            window.gbLogError ? gbLogError(error, "retry toast") : console.error("retry toast", error);
          }
          // A rejected attempt stays recoverable: the toast remains, the
          // button is usable again and no aria-busy flag is left behind.
          retryBtn.disabled = false;
          retryBtn.removeAttribute("aria-busy");
        };
        var outcome;
        try {
          outcome = retry();
        } catch (error) {
          release(error);
          return;
        }
        Promise.resolve(outcome).then(function (ok) {
          if (ok === false) { release(null); return; }
          retryBtn.removeAttribute("aria-busy");
          dismiss(toast);
        }).catch(release);
      });
    }
    if (!persistent) setTimeout(() => dismiss(toast), 6000);

    if (!ephemeral) {
      var previous = notifications[0];
      if (previous && previous.title === title && previous.message === message && previous.kind === kind
          && Date.now() - previous.ts <= DEDUPE_MS) {
        previous.ts = Date.now();
        previous.count = (previous.count || 1) + 1;
      } else {
        notifications.unshift({
          id: id, title: title, message: message, kind: kind, ts: Date.now(),
          appId: appId, params: params, label: label, retry: !!retry, count: 1,
        });
      }
      persist();
      updateBadge();
    }
    return id;
  }

  // #4154 — presentation only: a session hint must never enter the local
  // history, otherwise it survives the reauthentication that made it wrong.
  function showEphemeral(title, message, kind) {
    return show(title, message, kind, { ephemeral: true });
  }

  // #4154 — retire exactly the local entries the caller names. The server feed
  // is untouched, so a genuine unread alert is never dismissed with it.
  function retireLocal(match) {
    if (typeof match !== "function") return 0;
    if (!initialized) init();
    var before = notifications.length;
    notifications = notifications.filter(function (entry) { return !match(entry); });
    var removed = before - notifications.length;
    if (!removed) return 0;
    persist();
    updateBadge();
    var center = document.getElementById("gb-notification-center");
    if (center) renderCenter(center);
    return removed;
  }

  function dismiss(toast) {
    if (toast && toast.parentNode) {
      toast.classList.add("gb-toast-out");
      setTimeout(() => toast.remove(), 250);
    }
  }

  function iconFor(kind) {
    var name = kind === "success" ? "check"
      : kind === "warning" ? "alert"
      : kind === "error" ? "close"
      : "bell";
    return window.GBIcons ? window.GBIcons.html(name, 16) : "";
  }

  function esc(s) {
    return String(s).replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");
  }

  function updateBadge() {
    const badge = document.getElementById("trayNotificationsBadge");
    if (!badge) return;
    const localUnread = notifications.filter((n) => !n.read).length;
    const unread = localUnread + serverUnread;
    if (unread > 0) {
      badge.textContent = unread > 9 ? "9+" : String(unread);
      badge.style.display = "inline-flex";
    } else {
      badge.style.display = "none";
    }
  }

  // ── Server feed (#3603): delivered / seen / acted ──────────────────────

  function serverKey(item) {
    if (item.key) return String(item.key);
    return [item.kind || "", item.resource_type || "", item.resource_id || ""].join(":");
  }

  // One row per item from the server; keep the newest if a group is repeated.
  function groupServerItems(items) {
    var groups = {};
    (items || []).forEach(function (item) {
      if (!item || !item.id) return;
      var key = serverKey(item);
      var previous = groups[key];
      var stamp = String(item.delivered_at || item.created_at || "");
      var previousStamp = previous ? String(previous.delivered_at || previous.created_at || "") : "";
      if (!previous || stamp >= previousStamp) groups[key] = item;
    });
    return Object.keys(groups).map(function (key) { return groups[key]; });
  }

  function stateLabel(state) {
    if (state === "acted") return tr("notifications-state-acted", "Done");
    if (state === "seen") return tr("notifications-state-seen", "Seen");
    return tr("notifications-state-delivered", "New");
  }

  function serverItemModel(item) {
    var state = item.state || "delivered";
    var actions = [];
    if (state === "delivered") {
      actions.push({ action: "seen", label: tr("notification-action-mark-read", "Mark as read") });
    } else if (state === "seen") {
      actions.push({ action: "unseen", label: tr("notifications-mark-unread", "Mark as unread") });
      actions.push({ action: "clear", label: tr("notifications-clear-item", "Clear") });
    } else {
      actions.push({ action: "clear", label: tr("notifications-clear-item", "Clear") });
    }
    return {
      id: item.id,
      kind: item.kind,
      title: item.title,
      body: item.body,
      state: state,
      stateLabel: stateLabel(state),
      time: gbFormatTime(new Date(item.delivered_at || item.created_at || Date.now())),
      appId: item.deep_app || null,
      params: item.deep_params || {},
      openLabel: tr("toast-open", "Open"),
      actions: actions,
    };
  }

  function localItemModel(n) {
    var state = n.read ? "seen" : "delivered";
    return {
      id: n.id,
      kind: n.kind,
      title: n.title,
      body: n.message,
      state: state,
      stateLabel: stateLabel(state),
      time: gbFormatTime(new Date(n.ts)),
      appId: n.appId || null,
      params: n.params || {},
      openLabel: n.label || tr("toast-open", "Open"),
      actions: [],
    };
  }

  function centerModel() {
    var items = serverFeed.map(serverItemModel).concat(notifications.slice(0, 30).map(localItemModel));
    return {
      title: tr("notifications-title", "Notifications"),
      clearLabel: tr("notifications-clear-read", "Clear read"),
      empty: tr("notifications-empty", "No notifications"),
      items: items,
      onOpen: centerOpen,
      onAction: centerAction,
      onClear: clearCenter,
    };
  }

  function renderCenter(center) {
    if (!center || !window.GBNotificationCenter) return;
    window.GBNotificationCenter.render(center, centerModel());
  }

  function setFeed(items, actions, unread) {
    feedActions = actions || feedActions;
    serverFeed = groupServerItems(items);
    serverUnread = typeof unread === "number"
      ? unread
      : serverFeed.filter(function (item) { return (item.state || "delivered") === "delivered"; }).length;
    var center = document.getElementById("gb-notification-center");
    if (center) renderCenter(center);
    updateBadge();
  }

  function setUnread(count) {
    if (typeof count !== "number") return;
    serverUnread = Math.max(0, count);
    updateBadge();
  }

  function findServerItem(id) {
    for (var i = 0; i < serverFeed.length; i += 1) {
      if (serverFeed[i].id === id) return serverFeed[i];
    }
    return null;
  }

  function applyServerState(ids, state) {
    (ids || []).forEach(function (id) {
      var item = findServerItem(id);
      if (!item) return;
      if (state === "delivered" && item.acted) return;
      item.state = state;
      item.seen = state !== "delivered";
      item.acted = state === "acted";
    });
    serverUnread = serverFeed.filter(function (item) { return (item.state || "delivered") === "delivered"; }).length;
    var center = document.getElementById("gb-notification-center");
    if (center) renderCenter(center);
    updateBadge();
  }

  function removeServerItems(ids) {
    var drop = {};
    (ids || []).forEach(function (id) { drop[id] = true; });
    serverFeed = serverFeed.filter(function (item) { return !drop[item.id]; });
    serverUnread = serverFeed.filter(function (item) { return (item.state || "delivered") === "delivered"; }).length;
    var center = document.getElementById("gb-notification-center");
    if (center) renderCenter(center);
    updateBadge();
  }

  function clearReadServerItems() {
    serverFeed = serverFeed.filter(function (item) { return (item.state || "delivered") === "delivered"; });
    serverUnread = serverFeed.length;
    updateBadge();
  }

  function openDeep(appId, params) {
    if (window.WindowManager && typeof window.WindowManager.openDeepLink === "function") {
      window.WindowManager.openDeepLink(appId, params);
    } else if (typeof window.openDeepLink === "function") {
      window.openDeepLink(appId, params);
    }
  }

  function centerAction(id, action) {
    var item = findServerItem(id);
    if (!item || !feedActions) return;
    if (action === "seen") {
      applyServerState([id], "seen");
      if (typeof feedActions.markRead === "function") feedActions.markRead(id);
    } else if (action === "unseen") {
      applyServerState([id], "delivered");
      if (typeof feedActions.markUnread === "function") feedActions.markUnread(id);
    } else if (action === "clear") {
      removeServerItems([id]);
      if (typeof feedActions.clear === "function") feedActions.clear(id);
    }
  }

  function centerOpen(id, appId, params) {
    var item = findServerItem(id) || notifications.filter(function (n) { return n.id === id; })[0];
    if (item && serverFeed.indexOf(item) >= 0 && item.state !== "acted") {
      applyServerState([id], "acted");
      if (feedActions && typeof feedActions.markActed === "function") feedActions.markActed(id);
    }
    if (appId) openDeep(appId, params || {});
  }

  function clearCenter() {
    notifications = [];
    persist();
    if (feedActions && typeof feedActions.clearRead === "function") feedActions.clearRead();
    clearReadServerItems();
    var center = document.getElementById("gb-notification-center");
    if (center) renderCenter(center);
    updateBadge();
  }

  function closeCenter(center) {
    if (!center || !center.parentNode) return;
    center.remove();
    if (centerKeyHandler) {
      document.removeEventListener("keydown", centerKeyHandler);
      centerKeyHandler = null;
    }
    if (centerLastFocus && typeof centerLastFocus.focus === "function") centerLastFocus.focus();
    centerLastFocus = null;
  }

  function toggleCenter() {
    const existing = document.getElementById("gb-notification-center");
    if (existing) { closeCenter(existing); return; }
    if (!window.GBNotificationCenter) return;
    centerLastFocus = document.activeElement;
    const center = document.createElement("div");
    center.id = "gb-notification-center";
    center.className = "gb-notification-center";
    document.body.appendChild(center);
    renderCenter(center);
    window.GBNotificationCenter.bind(center, centerModel());
    centerKeyHandler = function (event) {
      if (event.key === "Escape") {
        closeCenter(center);
        event.preventDefault();
      }
    };
    document.addEventListener("keydown", centerKeyHandler);
    window.GBNotificationCenter.focusFirst(center);
    const dismissCenter = (e) => {
      if (!center.contains(e.target)) closeCenter(center);
    };
    setTimeout(() => document.addEventListener("click", dismissCenter, { once: true }), 0);
  }

  window.addEventListener("localeChanged", function () {
    const center = document.getElementById("gb-notification-center");
    if (center) renderCenter(center);
    document.querySelectorAll(".gb-toast-count").forEach(function (badge) {
      var toast = badge.closest(".gb-toast");
      var count = toast ? parseInt(toast.getAttribute("data-gb-toast-count") || "1", 10) : 1;
      badge.textContent = tr("toast-repeated", "Repeated {count} times", { count: count });
    });
  });

  return {
    init,
    show,
    showEphemeral,
    retireLocal,
    announce,
    toggleCenter,
    list: () => notifications.slice(),
    setFeed,
    setUnread,
    applyServerState,
    removeServerItems,
    clearReadServerItems,
    serverFeed: () => serverFeed.slice()
  };
})();

window.GBToasts = GBToasts;
}
