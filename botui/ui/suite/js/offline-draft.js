"use strict";
(function (window) {
  var PREFIX = "gb-offline-draft:";
  var MAX_BYTES = 4 * 1024 * 1024;
  // #3723 — a local draft is a copy of tenant data. It belongs to exactly one
  // verified identity/workspace and expires on its own so a shared device does
  // not keep it forever when nobody signs back in. The window is deliberately
  // longer than a normal work session but short enough to bound exposure.
  var RECORD_VERSION = 2;
  var DEFAULT_TTL_MS = 7 * 24 * 60 * 60 * 1000;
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

  // Reads use the scope this tab adopted. If another tab switches the shared
  // marker, this tab must not start reading the new account's drafts; only a
  // reload adopts the new scope (the same rule writers already follow).
  function readerScope() {
    if (!capturedScope) capturedScope = identityScope();
    return capturedScope;
  }

  function ttlMs() {
    var configured = Number(window.GB_OFFLINE_DRAFT_TTL_MS);
    if (isFinite(configured) && configured > 0) return configured;
    return DEFAULT_TTL_MS;
  }

  function expiryOf(record) {
    var written = Number(record && record.t);
    if (!isFinite(written) || written <= 0) return 0;
    return written + ttlMs();
  }

  // An older release stored `{t,c}` with no scope. It cannot be attributed to
  // an identity, so it is never restored. The record stays until it expires or
  // is cleared so the UI can explain why it is unavailable instead of silently
  // handing one user's draft to the next user of the device.
  function legacyUnscoped(record) {
    return !record || typeof record.s !== "string" || !record.s;
  }

  function removeQuietly(s, k) {
    try { s.removeItem(key(k)); } catch (_) { /* blocked storage */ }
  }

  /**
   * Classifies a stored draft without returning its content unless it belongs
   * to the current verified scope. States: missing, ok, other-user, legacy,
   * expired, corrupt, newer, unavailable.
   */
  function stateOf(k) {
    var s = store();
    if (!s) return { state: "unavailable" };
    var raw = null;
    try { raw = s.getItem(key(k)); } catch (_) { return { state: "unavailable" }; }
    if (!raw) return { state: "missing" };
    var record = null;
    try { record = JSON.parse(raw); } catch (_) {
      removeQuietly(s, k);
      return { state: "corrupt" };
    }
    if (!record || typeof record.c !== "string") {
      removeQuietly(s, k);
      return { state: "corrupt" };
    }
    var expiry = expiryOf(record);
    if (expiry && Date.now() > expiry) {
      removeQuietly(s, k);
      return { state: "expired" };
    }
    if (legacyUnscoped(record)) return { state: "legacy" };
    if (typeof record.v === "number" && record.v > RECORD_VERSION) {
      return { state: "newer" };
    }
    if (record.s !== readerScope()) return { state: "other-user" };
    return { state: "ok", draft: record };
  }

  function save(k, content, meta) {
    var s = store();
    if (!s) return false;
    if (typeof content !== "string" || content.length > MAX_BYTES) return false;
    if (!scopeIsCurrent()) return false;
    // A draft with no verified owner must not be written: it would be readable
    // by whoever signs in next on the same profile.
    if (!capturedScope) return false;
    var record = {
      v: RECORD_VERSION,
      t: Date.now(),
      c: content,
      s: capturedScope,
    };
    // #3769 — callers may keep a pending rename in the same record. It lives
    // under the same identity-scoped key, so a body can never be restored
    // without the title that was pending with it.
    if (meta && typeof meta.title === "string") record.title = meta.title;
    if (meta && typeof meta.baseTitle === "string") record.baseTitle = meta.baseTitle;
    // Editor recovery metadata is deliberately a small allow-list. Keeping
    // the base snapshot and caret beside the draft lets recovery compare and
    // restore without treating a local copy as an acknowledged server write.
    ["baseRevision", "baseContent", "path", "project", "selectionStart",
      "selectionEnd", "scrollTop"].forEach(function (field) {
      if (meta && (typeof meta[field] === "string" || typeof meta[field] === "number")) {
        record[field] = meta[field];
      }
    });
    try {
      s.setItem(key(k), JSON.stringify(record));
      sweepExpired();
      return true;
    } catch (_) { return false; }
  }

  function loadState(k) { return stateOf(k); }

  function load(k) {
    var result = stateOf(k);
    return result.state === "ok" ? result.draft : null;
  }

  function clear(k) {
    var s = store();
    if (!s) return;
    try { s.removeItem(key(k)); } catch (_) { window.gbLogError ? gbLogError(_, "clear") : console.error("clear", _); }
  }

  function has(k) { return load(k) !== null; }

  function list(prefix) {
    var s = store();
    if (!s) return { state: "unavailable", drafts: [] };
    var drafts = [];
    var wanted = String(prefix || "");
    var names = [];
    try {
      for (var i = 0; i < s.length; i++) {
        var stored = s.key(i);
        if (stored && stored.indexOf(PREFIX) === 0 && stored.slice(PREFIX.length).indexOf(wanted) === 0) {
          names.push(stored.slice(PREFIX.length));
        }
      }
    } catch (_) { return { state: "unavailable", drafts: [] }; }
    names.forEach(function (name) {
      var result = stateOf(name);
      if (result.state === "ok" && result.draft) drafts.push(result.draft);
    });
    drafts.sort(function (a, b) { return Number(b.t || 0) - Number(a.t || 0); });
    return { state: "ok", drafts: drafts };
  }

  // Policy expiry. Keeps every live record that belongs to any identity (so a
  // sign-out purge is the only thing that discards authorized work early) but
  // removes expired, corrupt and unreadable drafts across the whole prefix.
  function sweepExpired() {
    var s = store();
    var removed = 0;
    if (!s) return removed;
    var keys = [];
    try {
      for (var i = 0; i < s.length; i++) {
        var k = s.key(i);
        if (k && k.indexOf(PREFIX) === 0) keys.push(k.slice(PREFIX.length));
      }
    } catch (_) { return removed; }
    keys.forEach(function (name) {
      var result = stateOf(name);
      if (result.state === "expired" || result.state === "corrupt") removed += 1;
    });
    return removed;
  }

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
      "align-items:center;justify-content:center;gap:10px;flex-wrap:wrap;text-align:center;" +
      "max-width:calc(100vw - 24px);box-sizing:border-box;white-space:normal;overflow-wrap:anywhere;";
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
      btn.setAttribute("type", "button");
      btn.textContent = o.actionLabel;
      btn.style.cssText =
        "background:#fdba74;color:#7c2d12;border:none;border-radius:999px;padding:6px 12px;" +
        "font-size:12px;font-weight:700;cursor:pointer;max-width:100%;white-space:normal;" +
        "overflow-wrap:anywhere;min-height:32px;";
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
    RECORD_VERSION: RECORD_VERSION,
    ttlMs: ttlMs,
    save: save,
    load: load,
    loadState: loadState,
    list: list,
    clear: clear,
    has: has,
    sweepExpired: sweepExpired,
    isOnline: isOnline,
    onReconnect: onReconnect,
    showBanner: showBanner,
    hideBanner: hideBanner
  };
})(window);
