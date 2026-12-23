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
 * It deliberately keeps ordinary device preferences (theme, locale, layout)
 * because those are not tenant data. A user setting is kept only when its key
 * namespaces the user id (for example `gb_launcher_disabled_apps:org:user`),
 * so a shared profile can never read another account's values.
 */
(function (window) {
  var IDENTITY_KEY = "gb-local-identity";

  // Legacy token names that older suite pages still write. They are secrets,
  // not preferences: a stale one made an account switch keep the old session.
  var AUTH_KEYS = [
    "gb-access-token",
    "gb_access_token",
    "gb-refresh-token",
    "gb-token",
    "gb_token",
    "gb-token-expires",
    "gb-session-id",
    "gb-user",
    "gb-user-data",
    "gb-remember-me",
    "gb-persistent",
    "gb-ws-token",
    "management_token",
    "management_email",
    "management_name",
    "management_is_admin",
    "token",
    "id_token",
    "access_token",
    "refresh_token",
    "gb_oauth_resume",
    "gb-signed-out",
    "gb-session-expired",
  ];

  // Prefixes used by suite apps for per-user/workspace caches, drafts and
  // notification dedupe. Anything under one of these belongs to a scope.
  var SENSITIVE_PREFIXES = [
    "docs2425:",
    "docs2425",
    "meet:draft:",
    "gb-minutes-draft:",
    "gb-offline-draft:",
    "gb-offline-draft",
    "gb-notifications-",
    "gb_chat_",
    "gb-chat",
    "gb.chat.",
    "gb-docs",
    "gb-doc-",
    "gb-sheet",
    "sheet_",
    "gb-slide",
    "slides-",
    "slides_",
    "gb-drive",
    "drive-",
    "gb-vibe",
    "gb_vibe",
    "gb.vibe",
    "gb_mail",
    "gb-mail",
    "gb-calendar",
    "gb-files",
    "gb-current-",
    "gb-active-",
    "gb-workspace-",
    "gb-workspace",
    "gb_selected_bot",
    "currentOrganizationId",
    "gb-sandbox-",
    "gb-unlock:",
    "gb-undo-",
    "gb-media-permission-",
    "gb-clock-stopwatch:",
    "gb:new-conversation",
    "gb-badge-count",
    "gb_sync_",
    "gb-index-",
    // Chat tab state keeps session ids and a scrollback copy of the old
    // account's conversation, so it belongs to the identity scope too.
    "gb.tabs.",
    "gb.multichat.",
    // Un-namespaced legacy user settings (no `:<user id>` segment).
    "gb-user-settings",
    "gb_launcher_disabled_apps",
  ];

  // User settings that are safe to keep *only* when the key embeds a user id.
  // Un-namespaced legacy keys are treated as scope data and removed.
  var USER_SETTING_PREFIXES = [
    "gb-user-settings:",
    "gb_launcher_disabled_apps:",
    "gb-notepad-",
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

  function userIdOf(scope) {
    var parts = String(scope || "").split("|");
    return parts.length > 1 ? parts[parts.length - 1] : "";
  }

  function hasUserSegment(key, userId) {
    if (!userId) return false;
    return String(key).split(":").indexOf(userId) !== -1;
  }

  function isNamespacedSetting(key, userIds) {
    for (var i = 0; i < USER_SETTING_PREFIXES.length; i++) {
      if (key.indexOf(USER_SETTING_PREFIXES[i]) !== 0) continue;
      for (var j = 0; j < userIds.length; j++) {
        if (hasUserSegment(key, userIds[j])) return true;
      }
      return false;
    }
    return false;
  }

  function isSensitive(key, userIds) {
    if (!key) return false;
    if (isNamespacedSetting(key, userIds || [])) return false;
    if (AUTH_KEYS.indexOf(key) !== -1) return true;
    for (var i = 0; i < SENSITIVE_PREFIXES.length; i++) {
      if (key.indexOf(SENSITIVE_PREFIXES[i]) === 0) return true;
    }
    // A user-setting prefix without a user id is legacy/shared state: it is
    // removed so the next account cannot inherit it.
    for (var j = 0; j < USER_SETTING_PREFIXES.length; j++) {
      if (key.indexOf(USER_SETTING_PREFIXES[j]) === 0) return true;
    }
    return false;
  }

  function identityOf(user) {
    if (!user || typeof user !== "object") return "";
    var id = user.id || user.user_id || user.sub || user.email || "";
    if (!id) return "";
    var workspace =
      user.workspace_id ||
      user.workspace ||
      user.org_id ||
      user.organization_id ||
      "";
    var branch = user.branch_id || "";
    // #3665 — a branch is a scope boundary of its own. A workspace-only
    // tenant keeps the same workspace/org id across a branch switch, so with
    // the branch folded only as a fallback the marker never moved and the old
    // branch's drafts and tokens stayed readable. The branch is now a segment
    // of the marker whenever it is present, without adding one when it is
    // absent (or it is already the scope), so no-branch tenants keep the
    // exact `workspace|user` marker they had before.
    var scope = workspace || branch;
    var parts = [String(scope)];
    if (branch && String(branch) !== String(scope)) {
      parts.push(String(branch));
    }
    parts.push(String(id));
    return parts.join("|");
  }

  function currentScope() {
    var local = storageOf("local");
    try {
      return local ? local.getItem(IDENTITY_KEY) || "" : "";
    } catch (e) {
      return "";
    }
  }

  var CHAT_SESSION_PREFIX = "gb.chat.session.";
  var CHAT_HISTORY_PREFIX = "gb_chat_history_";

  function chatSessionKey(botName) {
    return CHAT_SESSION_PREFIX + (botName || "default");
  }

  function parseChatSession(raw) {
    if (!raw) return null;
    try {
      var record = JSON.parse(raw);
      if (!record || typeof record.scope !== "string" ||
          typeof record.session_id !== "string" ||
          !record.scope || !record.session_id) {
        return null;
      }
      return record;
    } catch (e) {
      return null;
    }
  }

  function removeChatHistory(local, sessionId) {
    if (!local || !sessionId) return;
    try {
      local.removeItem(CHAT_HISTORY_PREFIX + sessionId);
    } catch (e) {
      /* Blocked storage: nothing to remove. */
    }
  }

  /**
   * Reads the chat session id persisted for a bot. The record carries the
   * same `gb-local-identity` marker #3572 writes, so a different identity
   * (or a marker that no longer matches) gets "" and the stale id plus its
   * cached history are removed. No second marker key is introduced.
   */
  function readChatSession(botName) {
    var local = storageOf("local");
    if (!local) return "";
    var key = chatSessionKey(botName);
    var raw = null;
    try {
      raw = local.getItem(key);
    } catch (e) {
      return "";
    }
    var record = parseChatSession(raw);
    var scope = currentScope();
    if (!record || !scope || record.scope !== scope) {
      try {
        local.removeItem(key);
      } catch (e) {
        /* Blocked storage: the reader still refuses the value below. */
      }
      removeChatHistory(local, record && record.session_id);
      return "";
    }
    return record.session_id;
  }

  /**
   * Persists the current chat session id under the identity marker. An
   * explicit `userId` covers the first boot before the auth refresh has
   * written the marker, so the record is still owned by that account.
   */
  function writeChatSession(botName, sessionId, userId) {
    var local = storageOf("local");
    if (!local || !sessionId) return false;
    var scope = currentScope();
    if (!scope && userId) scope = "|" + String(userId);
    if (!scope) return false;
    try {
      local.setItem(
        chatSessionKey(botName),
        JSON.stringify({ scope: scope, session_id: String(sessionId) }),
      );
      return true;
    } catch (e) {
      return false;
    }
  }

  /** Drops the persisted session for a bot and its cached local history. */
  function forgetChatSession(botName) {
    var local = storageOf("local");
    if (!local) return;
    var key = chatSessionKey(botName);
    var raw = null;
    try {
      raw = local.getItem(key);
    } catch (e) {
      raw = null;
    }
    var record = parseChatSession(raw);
    try {
      local.removeItem(key);
    } catch (e) {
      /* Blocked storage: nothing to remove. */
    }
    removeChatHistory(local, record && record.session_id);
  }

  function chatSessionIdOf(raw) {
    var record = parseChatSession(raw);
    return record ? record.session_id : "";
  }

  /**
   * A queued write may outlive the identity it was created for (a slow timer
   * in a second tab). Writers capture the scope at start and ask this before
   * persisting; a changed scope means the write must be dropped.
   */
  function writeAllowed(capturedScope) {
    var current = currentScope();
    if (!capturedScope || !current) return true;
    return capturedScope === current;
  }

  function clearSensitive(storage, userIds) {
    var cleared = [];
    if (!storage) return cleared;
    keysOf(storage).forEach(function (key) {
      if (isSensitive(key, userIds)) {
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
    var previous = currentScope();
    var changed = !!previous && !!current && previous !== current;
    var cleared = [];
    if (changed) {
      var userIds = [userIdOf(previous), userIdOf(current)];
      cleared = clearSensitive(local, userIds).concat(
        clearSensitive(session, userIds),
      );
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
    var previous = currentScope();
    var userIds = [userIdOf(previous)];
    var cleared = clearSensitive(storageOf("local"), userIds).concat(
      clearSensitive(storageOf("session"), userIds),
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
    USER_SETTING_PREFIXES: USER_SETTING_PREFIXES,
    identityOf: identityOf,
    userIdOf: userIdOf,
    currentScope: currentScope,
    isSensitive: isSensitive,
    writeAllowed: writeAllowed,
    readChatSession: readChatSession,
    writeChatSession: writeChatSession,
    forgetChatSession: forgetChatSession,
    chatSessionIdOf: chatSessionIdOf,
    applyIdentity: applyIdentity,
    clearAll: clearAll,
  };
})(window);
