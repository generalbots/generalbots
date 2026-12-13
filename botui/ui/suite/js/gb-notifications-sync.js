"use strict";
// #3370 — server-backed in-app notifications.
//
// The bell in the desktop shell used to read only localStorage, so a share
// created on another machine never reached the recipient. This module polls the
// authenticated feed, shows each unseen row once through GBToasts (which owns
// the toast, the badge and the notification center) and acknowledges it so the
// same row is not replayed. No user-facing literal lives here: the server
// returns title/body already localized for the recipient.
(function (window) {
  if (!window || window.GBNotificationsSync) return;
  var STORAGE_KEY = "gb-notifications-shown";
  var POLL_MS = 60000;
  var FIRST_DELAY_MS = 4000;
  var seen = {};
  var running = false;

  function logError(err, where) {
    if (window.gbLogError) window.gbLogError(err, where);
    else if (window.console) console.error(where, err);
  }

  function loadSeen() {
    try {
      var raw = localStorage.getItem(STORAGE_KEY);
      var parsed = raw ? JSON.parse(raw) : {};
      if (parsed && typeof parsed === "object") seen = parsed;
    } catch (e) {
      seen = {};
      logError(e, "gb-notifications-sync:load");
    }
  }

  function saveSeen() {
    try {
      var keys = Object.keys(seen);
      if (keys.length > 200) {
        keys.sort(function (a, b) { return (seen[a] || 0) - (seen[b] || 0); });
        keys.slice(0, keys.length - 200).forEach(function (key) { delete seen[key]; });
      }
      localStorage.setItem(STORAGE_KEY, JSON.stringify(seen));
    } catch (e) {
      logError(e, "gb-notifications-sync:save");
    }
  }

  function toasts() {
    return window.GBToasts && typeof window.GBToasts.show === "function"
      ? window.GBToasts
      : null;
  }

  function acknowledge(ids) {
    if (!ids.length) return;
    fetch("/api/notifications/read", {
      method: "POST",
      credentials: "same-origin",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ ids: ids })
    }).catch(function (e) { logError(e, "gb-notifications-sync:read"); });
  }

  function offer(items) {
    var hub = toasts();
    if (!hub) return [];
    var acknowledged = [];
    items.forEach(function (item) {
      if (!item || !item.id || seen[item.id]) return;
      seen[item.id] = Date.now();
      acknowledged.push(item.id);
      hub.show(item.title || "", item.body || "", "info", {
        appId: item.deep_app || null,
        params: item.deep_params || {}
      });
    });
    if (acknowledged.length) saveSeen();
    return acknowledged;
  }

  function poll() {
    if (running) return;
    running = true;
    fetch("/api/notifications?unread=true&limit=20", {
      credentials: "same-origin",
      headers: { "Accept": "application/json" }
    })
      .then(function (res) { return res.ok ? res.json() : null; })
      .then(function (data) {
        if (!data || !Array.isArray(data.items) || !data.items.length) return;
        acknowledge(offer(data.items));
      })
      .catch(function (e) { logError(e, "gb-notifications-sync:poll"); })
      .then(function () { running = false; });
  }

  function start() {
    loadSeen();
    setTimeout(poll, FIRST_DELAY_MS);
    setInterval(poll, POLL_MS);
    document.addEventListener("visibilitychange", function () {
      if (!document.hidden) poll();
    });
  }

  window.GBNotificationsSync = { poll: poll, start: start };
  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", start);
  } else {
    start();
  }
})(window);
