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
  let initialized = false;
  const recent = new Map();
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
    announceQueue.push({ text: String(text), kind: kind === "error" ? "error" : "info" });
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
        dismiss(toast);
      });
    }
    const retryBtn = toast.querySelector(".gb-toast-retry");
    if (retryBtn && retry) {
      retryBtn.addEventListener("click", function () {
        retryBtn.disabled = true;
        var outcome = retry();
        Promise.resolve(outcome).then(function (ok) {
          if (ok === false) { retryBtn.disabled = false; return; }
          dismiss(toast);
        }).catch(function (error) {
          retryBtn.disabled = false;
          window.gbLogError ? gbLogError(error, "retry toast") : console.error("retry toast", error);
        });
      });
    }
    if (!persistent) setTimeout(() => dismiss(toast), 6000);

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
    return id;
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
    const unread = notifications.filter((n) => !n.read).length;
    if (unread > 0) {
      badge.textContent = unread > 9 ? "9+" : String(unread);
      badge.style.display = "inline-flex";
    } else {
      badge.style.display = "none";
    }
  }

  function toggleCenter() {
    const existing = document.getElementById("gb-notification-center");
    if (existing) { existing.remove(); return; }
    const center = document.createElement("div");
    center.id = "gb-notification-center";
    center.className = "gb-notification-center";
    center.innerHTML =
      '<div class="gb-nc-header"><h3>' + esc(tr("notifications-title", "Notifications")) + '</h3><button id="gbNcClear" type="button">' + esc(tr("notifications-clear", "Clear all")) + '</button></div>' +
      '<div class="gb-nc-list">' +
      (notifications.length
        ? notifications
            .slice(0, 30)
            .map((n) =>
              '<div class="gb-nc-item gb-nc-' + n.kind + '">' +
              '<div class="gb-nc-title">' + esc(n.title) + "</div>" +
              '<div class="gb-nc-msg">' + esc(n.message) + "</div>" +
              (n.appId ? '<button class="gb-nc-open" data-app="' + esc(n.appId) + '" data-params="' + esc(JSON.stringify(n.params || {})) + '">' + esc(n.label || tr("toast-open", "Open")) + "</button>" : "") +
              '<div class="gb-nc-time">' + gbFormatTime(new Date(n.ts)) + "</div>" +
              "</div>"
            )
            .join("")
         : '<div class="gb-nc-empty">' + esc(tr("notifications-empty", "No notifications")) + '</div>') +
      "</div>";
    document.body.appendChild(center);
    const clearBtn = document.getElementById("gbNcClear");
    if (clearBtn) {
      clearBtn.addEventListener("click", () => {
        notifications = [];
        persist();
        center.querySelector(".gb-nc-list").innerHTML = '<div class="gb-nc-empty">' + esc(tr("notifications-empty", "No notifications")) + '</div>';
        updateBadge();
      });
    }
    center.addEventListener("click", function (e) {
      var btn = e.target && e.target.closest ? e.target.closest(".gb-nc-open") : null;
      if (!btn) return;
      e.stopPropagation();
      var appId = btn.getAttribute("data-app");
      var params = {};
      try { params = JSON.parse(btn.getAttribute("data-params") || "{}"); } catch (err) { window.gbLogError ? gbLogError(err, "toggleCenter") : console.error("toggleCenter", err); }
      if (window.WindowManager && typeof window.WindowManager.openDeepLink === "function") {
        window.WindowManager.openDeepLink(appId, params);
      }
    });
    const dismissCenter = (e) => {
      if (!center.contains(e.target)) center.remove();
    };
    setTimeout(() => document.addEventListener("click", dismissCenter, { once: true }), 0);
    notifications.forEach((n) => { n.read = true; });
    persist();
    updateBadge();
  }

  window.addEventListener("localeChanged", function () {
    const center = document.getElementById("gb-notification-center");
    if (!center) return;
    const heading = center.querySelector("h3");
    const clear = document.getElementById("gbNcClear");
    if (heading) heading.textContent = tr("notifications-title", "Notifications");
    if (clear) clear.textContent = tr("notifications-clear", "Clear all");
    const empty = center.querySelector(".gb-nc-empty");
    if (empty) empty.textContent = tr("notifications-empty", "No notifications");
    document.querySelectorAll(".gb-toast-count").forEach(function (badge) {
      var toast = badge.closest(".gb-toast");
      var count = toast ? parseInt(toast.getAttribute("data-gb-toast-count") || "1", 10) : 1;
      badge.textContent = tr("toast-repeated", "Repeated {count} times", { count: count });
    });
  });

  return { init, show, announce, toggleCenter, list: () => notifications.slice() };
})();

window.GBToasts = GBToasts;
}
