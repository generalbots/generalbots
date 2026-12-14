"use strict";
(function (window) {
  var PREFIX = "gb-offline-draft:";
  var MAX_BYTES = 4 * 1024 * 1024;
  var banner = null;
  var bannerTimer = null;
  // #3572 — the scope this tab loaded under. A write queued before a switch
  // (a second tab changing the account) must not run under the new identity.
  var capturedScope = identityScope();

  function store() {
    try { return window.localStorage; } catch (_) { return null; }
  }
  function key(k) { return PREFIX + k; }

  function identityScope() {
    try {
      if (window.GBSessionIsolation &&
          typeof window.GBSessionIsolation.currentScope === "function") {
        return window.GBSessionIsolation.currentScope();
      }
      return window.localStorage.getItem("gb-local-identity") || "";
    } catch (_) { return ""; }
  }

  // Adopts the first established scope; after that a change poisons the tab
  // until it reloads, so a late write cannot recreate the old draft.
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

  function save(k, content, meta) {
    var s = store();
    if (!s) return false;
    if (typeof content !== "string" || content.length > MAX_BYTES) return false;
    if (!scopeIsCurrent()) return false;
    var record = {
      t: Date.now(),
      c: content,
      s: capturedScope || "",
    };
    // #3769 — callers may keep a pending rename in the same record. It lives
    // under the same identity-scoped key, so a body can never be restored
    // without the title that was pending with it.
    if (meta && typeof meta.title === "string") record.title = meta.title;
    if (meta && typeof meta.baseTitle === "string") record.baseTitle = meta.baseTitle;
    try {
      s.setItem(key(k), JSON.stringify(record));
      return true;
    } catch (_) { return false; }
  }

  function load(k) {
    var s = store();
    if (!s) return null;
    try {
      var raw = s.getItem(key(k));
      if (!raw) return null;
      var obj = JSON.parse(raw);
      if (!obj || typeof obj.c !== "string") return null;
      var scope = identityScope();
      if (obj.s && obj.s !== scope) return null;
      return obj;
    } catch (_) { return null; }
  }

  function clear(k) {
    var s = store();
    if (!s) return;
    try { s.removeItem(key(k)); } catch (_) { window.gbLogError ? gbLogError(_, "clear") : console.error("clear", _); }
  }

  function has(k) { return load(k) !== null; }

  function isOnline() {
    try { return navigator.onLine !== false; } catch (_) { return true; }
  }

  function onReconnect(cb) {
    if (typeof cb !== "function") return;
    window.addEventListener("online", function handler() {
      window.removeEventListener("online", handler);
      cb();
    });
  }

  function ensureBanner() {
    if (banner && banner.parentNode) return banner;
    banner = document.createElement("div");
    banner.id = "gb-offline-banner";
    banner.setAttribute("role", "status");
    banner.style.cssText =
      "position:fixed;left:50%;bottom:18px;transform:translateX(-50%);z-index:var(--z-blocker);" +
      "background:#7c2d12;color:#fdba74;border:1px solid #9a3412;border-radius:999px;" +
      "padding:8px 18px;font-size:13px;font-weight:600;box-shadow:0 4px 16px rgba(0,0,0,.45);" +
      "font-family:-apple-system,BlinkMacSystemFont,'Segoe UI',sans-serif;display:none;" +
      "align-items:center;gap:10px;white-space:nowrap;";
    document.body.appendChild(banner);
    return banner;
  }

  function showBanner(text, opts) {
    var o = opts || {};
    var b = ensureBanner();
    b.textContent = "";
    var label = document.createElement("span");
    label.textContent = text;
    b.appendChild(label);
    if (o.actionLabel && typeof o.onAction === "function") {
      var btn = document.createElement("button");
      btn.textContent = o.actionLabel;
      btn.style.cssText =
        "background:#fdba74;color:#7c2d12;border:none;border-radius:999px;padding:4px 12px;" +
        "font-size:12px;font-weight:700;cursor:pointer;";
      btn.addEventListener("click", function () { o.onAction(); });
      b.appendChild(btn);
    }
    b.style.display = "flex";
    if (!o.sticky) {
      clearTimeout(bannerTimer);
      bannerTimer = setTimeout(hideBanner, 4000);
    }
  }

  function hideBanner() {
    if (banner) banner.style.display = "none";
  }

  window.GBOfflineDraft = {
    save: save,
    load: load,
    clear: clear,
    has: has,
    isOnline: isOnline,
    onReconnect: onReconnect,
    showBanner: showBanner,
    hideBanner: hideBanner
  };
})(window);
