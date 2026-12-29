"use strict";
// #3370 / #3603 — server-backed in-app notifications.
//
// The bell used to read only localStorage, so a share created on another
// machine never reached the recipient. This module polls the authenticated
// feed and hands it to GBToasts, which owns the toast, the badge and the
// notification center.
//
// A transient toast is presentation, not evidence of review:
//   delivered -> shown once (deduplicated by row id in localStorage)
//   seen      -> explicit mark-read from the center
//   acted     -> the recipient followed the item's deep link/action
// Dismissing a toast never calls the server, so an important unreviewed row
// stays in the center and in the badge count. The server keeps one row per
// (kind, resource), so grouped repeated activity renders once with its latest
// state. No user-facing literal lives here: GBToasts translates labels.
(function (window) {
  if (!window || window.GBNotificationsSync) return;
  var STORAGE_KEY = "gb-notifications-delivered";
  var POLL_MS = 60000;
  var FIRST_DELAY_MS = 4000;
  var MAX_REMEMBERED = 300;
  var delivered = {};
  var running = false;
  var refreshTimer = null;
  // #3572 — delivery dedupe is per identity. A poll queued before an account
  // switch must not write the previous user's row ids back into the new scope.
  var capturedScope = identityScope();

  function logError(err, where) {
    if (window.gbLogError) window.gbLogError(err, where);
    else if (window.console) console.error(where, err);
  }

  function identityScope() {
    try {
      if (window.GBSessionIsolation &&
          typeof window.GBSessionIsolation.currentScope === "function") {
        return window.GBSessionIsolation.currentScope();
      }
      return window.localStorage.getItem("gb-local-identity") || "";
    } catch (_) { return ""; }
  }

  function scopeIsCurrent() {
    var scope = identityScope();
    if (!capturedScope) { capturedScope = scope; return true; }
    if (!scope) return false;
    if (window.GBSessionIsolation &&
        typeof window.GBSessionIsolation.writeAllowed === "function") {
      return window.GBSessionIsolation.writeAllowed(capturedScope);
    }
    return capturedScope === scope;
  }

  function loadDelivered() {
    try {
      if (!scopeIsCurrent()) {
        delivered = {};
        return;
      }
      var raw = localStorage.getItem(STORAGE_KEY);
      var parsed = raw ? JSON.parse(raw) : {};
      if (parsed && typeof parsed === "object") delivered = parsed;
    } catch (e) {
      delivered = {};
      logError(e, "gb-notifications-sync:load");
    }
  }

  function saveDelivered() {
    if (!scopeIsCurrent()) return;
    try {
      var keys = Object.keys(delivered);
      if (keys.length > MAX_REMEMBERED) {
        keys.sort(function (a, b) { return (delivered[a] || 0) - (delivered[b] || 0); });
        keys.slice(0, keys.length - MAX_REMEMBERED).forEach(function (key) { delete delivered[key]; });
      }
      localStorage.setItem(STORAGE_KEY, JSON.stringify(delivered));
    } catch (e) {
      logError(e, "gb-notifications-sync:save");
    }
  }

  function toasts() {
    return window.GBToasts && typeof window.GBToasts.show === "function"
      ? window.GBToasts
      : null;
  }

  function api(path, options) {
    var fetchImpl = window.GBSession && typeof window.GBSession.fetch === "function"
      ? window.GBSession.fetch.bind(window.GBSession)
      : window.fetch;
    if (typeof fetchImpl !== "function") return Promise.reject(new Error("fetch unavailable"));
    return fetchImpl(path, options);
  }

  function json(path, body) {
    var options = {
      method: body === null ? "GET" : "POST",
      credentials: "same-origin",
      headers: { "Accept": "application/json" }
    };
    if (body !== null) {
      options.headers["Content-Type"] = "application/json";
      options.body = JSON.stringify(body);
    }
    return api(path, options).then(function (res) {
      if (!res.ok) {
        var error = new Error("notification request failed: " + res.status);
        error.status = res.status;
        throw error;
      }
      return res.json();
    });
  }

  function isDelivered(item) {
    return !!item && item.state === "delivered" && !item.seen && !item.acted;
  }

  function idsOf(value) {
    if (Array.isArray(value)) return value.filter(Boolean).map(String);
    return value ? [String(value)] : [];
  }

  function applyState(ids, state) {
    var hub = toasts();
    if (hub && typeof hub.applyServerState === "function") hub.applyServerState(ids, state);
  }

  function removeItems(ids) {
    var hub = toasts();
    if (hub && typeof hub.removeServerItems === "function") hub.removeServerItems(ids);
  }

  function afterChange(data) {
    var hub = toasts();
    if (hub && typeof hub.setUnread === "function" && data && typeof data.unread === "number") {
      hub.setUnread(data.unread);
    }
  }

  // Optimistic: the center updates immediately, then the server answer is the
  // authority on the badge and on what was actually changed.
  function markState(path, value, state) {
    var ids = idsOf(value);
    if (!ids.length) return Promise.resolve(null);
    applyState(ids, state);
    return json(path, { ids: ids }).then(function (data) {
      afterChange(data);
      scheduleRefresh(600);
      return data;
    }).catch(function (e) {
      logError(e, "gb-notifications-sync:" + state);
      scheduleRefresh(600);
      return null;
    });
  }

  function markRead(value) {
    return markState("/api/notifications/read", value, "seen");
  }

  function markUnread(value) {
    return markState("/api/notifications/unread", value, "delivered");
  }

  function markActed(value) {
    return markState("/api/notifications/acted", value, "acted");
  }

  function clear(value) {
    var ids = idsOf(value);
    if (!ids.length) return Promise.resolve(null);
    removeItems(ids);
    return json("/api/notifications/clear", { ids: ids }).then(function (data) {
      afterChange(data);
      scheduleRefresh(600);
      return data;
    }).catch(function (e) {
      logError(e, "gb-notifications-sync:clear");
      scheduleRefresh(600);
      return null;
    });
  }

  function clearRead() {
    var hub = toasts();
    if (hub && typeof hub.clearReadServerItems === "function") hub.clearReadServerItems();
    return json("/api/notifications/clear", { all: true }).then(function (data) {
      afterChange(data);
      scheduleRefresh(600);
      return data;
    }).catch(function (e) {
      logError(e, "gb-notifications-sync:clear-all");
      scheduleRefresh(600);
      return null;
    });
  }

  function actions() {
    return {
      markRead: markRead,
      markUnread: markUnread,
      markActed: markActed,
      clear: clear,
      clearRead: clearRead,
      refresh: poll
    };
  }

  function announce(items) {
    var hub = toasts();
    if (!hub) return;
    var fresh = items.filter(function (item) {
      return item && item.id && isDelivered(item) && !delivered[item.id];
    });
    if (!fresh.length) return;
    fresh.forEach(function (item) { delivered[item.id] = Date.now(); });
    saveDelivered();
    fresh.forEach(function (item) {
      hub.show(item.title || "", item.body || "", "info", {
        appId: item.deep_app || null,
        params: item.deep_params || {},
        ephemeral: true,
        serverId: item.id,
        onAction: function () { markActed(item.id); }
      });
    });
  }

  function scheduleRefresh(delay) {
    if (refreshTimer) return;
    refreshTimer = window.setTimeout(function () {
      refreshTimer = null;
      poll();
    }, delay || 300);
  }

  function poll() {
    if (running) return Promise.resolve(null);
    running = true;
    return json("/api/notifications?limit=50", null)
      .then(function (data) {
        if (!data || !Array.isArray(data.items)) return null;
        var hub = toasts();
        if (hub && typeof hub.setFeed === "function") {
          hub.setFeed(data.items, actions(), typeof data.unread === "number" ? data.unread : 0);
        }
        announce(data.items);
        return data;
      })
      .catch(function (e) {
        // A gateway redeploy answers 502/503/504 briefly; polling is best
        // effort and must not become a page error or client-error report.
        var transient = e && (e.status === 502 || e.status === 503 || e.status === 504);
        if (!transient) logError(e, "gb-notifications-sync:poll");
        return null;
      })
      .then(function (data) {
        running = false;
        return data;
      });
  }

  function start() {
    loadDelivered();
    window.setTimeout(poll, FIRST_DELAY_MS);
    window.setInterval(poll, POLL_MS);
    document.addEventListener("visibilitychange", function () {
      if (!document.hidden) poll();
    });
  }

  window.GBNotificationsSync = {
    poll: poll,
    refresh: poll,
    start: start,
    markRead: markRead,
    markUnread: markUnread,
    markActed: markActed,
    clear: clear,
    clearRead: clearRead
  };
  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", start);
  } else {
    start();
  }
})(window);
