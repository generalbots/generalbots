"use strict";
/**
 * #3572 — local-state isolation when the signed-in identity or workspace
 * changes.
 *
 * A browser profile can outlive a session: a token, a cached chat or a
 * document draft written for user A must not be readable by user B (or by the
 * same user in another workspace) after a switch. This module owns the list of
 * keys that are scoped to an identity and clears them when that scope changes.
 *
 * It deliberately keeps ordinary preferences (theme, locale, layout) because
 * those are device preferences, not tenant data.
 */
(function (window) {
  var IDENTITY_KEY = "gb-local-identity";

  var AUTH_KEYS = [
    "gb-access-token",
    "gb-refresh-token",
    "gb-token-expires",
    "gb-session-id",
    "gb-user-data",
    "gb-remember-me",
    "gb-ws-token",
    "management_token",
    "management_email",
    "management_name",
    "management_is_admin",
    "gb-persistent",
  ];

  // Prefixes used by suite apps for per-user/workspace caches and drafts.
  var SENSITIVE_PREFIXES = [
    "gb_chat_",
    "gb-chat",
    "gb-docs",
    "gb-doc-",
    "gb-sheet",
    "gb-slide",
    "gb-drive",
    "gb-vibe",
    "gb_mail",
    "gb-mail",
    "gb-calendar",
    "gb-files",
    "gb-current-",
    "gb-active-",
  ];

  function storageOf(kind) {
    try {
      return kind === "local" ? window.localStorage : window.sessionStorage;
    } catch (e) {
      return null;
    }
  }

  function keysOf(storage) {
    var keys = [];
    if (!storage) return keys;
    try {
      for (var i = 0; i < storage.length; i++) {
        var key = storage.key(i);
        if (key) keys.push(key);
      }
    } catch (e) {
      /* A blocked storage is treated as empty: nothing to isolate. */
    }
    return keys;
  }

  function isSensitive(key) {
    if (AUTH_KEYS.indexOf(key) !== -1) return true;
    for (var i = 0; i < SENSITIVE_PREFIXES.length; i++) {
      if (key.indexOf(SENSITIVE_PREFIXES[i]) === 0) return true;
    }
    return false;
  }

  function identityOf(user) {
    if (!user || typeof user !== "object") return "";
    var id = user.id || user.user_id || user.sub || user.email || "";
    var workspace =
      user.workspace_id ||
      user.workspace ||
      user.org_id ||
      user.organization_id ||
      user.branch_id ||
      "";
    if (!id) return "";
    return String(workspace) + "|" + String(id);
  }

  function clearSensitive(storage) {
    var cleared = [];
    if (!storage) return cleared;
    keysOf(storage).forEach(function (key) {
      if (isSensitive(key)) {
        storage.removeItem(key);
        cleared.push(key);
      }
    });
    return cleared;
  }

  /**
   * Records the current identity and clears identity-scoped state when it
   * differs from the previous one. Returns `{ changed, previous, current,
   * cleared }` so a caller (and a static test) can assert what happened.
   */
  function applyIdentity(user) {
    var current = identityOf(user);
    var local = storageOf("local");
    var session = storageOf("session");
    var previous = "";
    try {
      previous = local ? local.getItem(IDENTITY_KEY) || "" : "";
    } catch (e) {
      previous = "";
    }
    var changed = !!previous && !!current && previous !== current;
    var cleared = [];
    if (changed) {
      cleared = clearSensitive(local).concat(clearSensitive(session));
    }
    if (current && local) {
      try {
        local.setItem(IDENTITY_KEY, current);
      } catch (e) {
        /* Storage full or blocked: isolation still applies to the next read. */
      }
    }
    return {
      changed: changed,
      previous: previous,
      current: current,
      cleared: cleared,
    };
  }

  /** Removes every identity-scoped key, the marker included. */
  function clearAll() {
    var cleared = clearSensitive(storageOf("local")).concat(
      clearSensitive(storageOf("session")),
    );
    try {
      var local = storageOf("local");
      if (local) local.removeItem(IDENTITY_KEY);
    } catch (e) {
      /* nothing to clear */
    }
    return cleared;
  }

  window.GBSessionIsolation = {
    IDENTITY_KEY: IDENTITY_KEY,
    AUTH_KEYS: AUTH_KEYS,
    SENSITIVE_PREFIXES: SENSITIVE_PREFIXES,
    identityOf: identityOf,
    isSensitive: isSensitive,
    applyIdentity: applyIdentity,
    clearAll: clearAll,
  };
})(window);
