"use strict";

/*
 * Sticky Notes legacy localStorage migration (#4660).
 * Before PostgreSQL became authoritative, notes, reminders, groups, pins and
 * view preferences lived in browser-local keys. On the first authenticated
 * load this module merges them once per browser id through /api/notes/import.
 * Only after the server acknowledges the import are the legacy keys cleared;
 * a failed import keeps every local copy for a later retry.
 */
(function () {
  if (!window.GBNotes) return;

  var NOTES_KEY = "gb-sticky-notes";
  var REMINDERS_KEY = "gb-sticky-notes-reminders";
  var GROUPS_KEY = "gb-sticky-notes-groups";
  var PIN_KEY = "gb-notes-pinned";
  var LIST_KEY = "gb-sticky-notes-list";
  var HIDDEN_KEY = "gb-sticky-notes-hidden";
  var CLIENT_KEY = "gb-sticky-notes-client-id";
  var MIGRATED_KEY = "gb-sticky-notes-migrated";

  function safeGet(key) {
    try { return localStorage.getItem(key); } catch (err) { return null; }
  }

  function safeSet(key, value) {
    try { localStorage.setItem(key, value); return true; } catch (err) { return false; }
  }

  function safeRemove(key) {
    try { localStorage.removeItem(key); } catch (err) { /* storage blocked */ }
  }

  function parseJson(raw, fallback) {
    if (raw === null || raw === "") return fallback;
    try {
      var parsed = JSON.parse(raw);
      return parsed === null ? fallback : parsed;
    } catch (err) {
      return fallback;
    }
  }

  function clientId() {
    var existing = safeGet(CLIENT_KEY);
    if (existing && /^[A-Za-z0-9._:-]{1,128}$/.test(existing)) return existing;
    var generated = "";
    try {
      if (window.crypto && typeof window.crypto.randomUUID === "function") {
        generated = "browser-" + window.crypto.randomUUID();
      }
    } catch (err) {
      generated = "";
    }
    if (!generated) {
      generated = "browser-" + Date.now().toString(36) + "-" + Math.random().toString(36).slice(2, 10);
    }
    safeSet(CLIENT_KEY, generated);
    return generated;
  }

  function migrated() {
    return safeGet(MIGRATED_KEY) === "1";
  }

  function markMigrated() {
    safeSet(MIGRATED_KEY, "1");
  }

  function legacyKeyOf(note) {
    if (note && note.ts !== undefined && note.ts !== null) return String(note.ts);
    if (note && note.id !== undefined && note.id !== null) return String(note.id);
    return "";
  }

  function clientKeyOf(legacyKey) {
    var cleaned = String(legacyKey).replace(/[^A-Za-z0-9._:-]/g, "").slice(0, 110);
    return "legacy-" + cleaned;
  }

  function collect() {
    var rawNotes = parseJson(safeGet(NOTES_KEY), []);
    var notes = Array.isArray(rawNotes) ? rawNotes.filter(function (note) {
      return note && typeof note === "object" && legacyKeyOf(note);
    }) : [];
    var groupsRaw = parseJson(safeGet(GROUPS_KEY), null);
    var groups = groupsRaw && typeof groupsRaw === "object" ? {
      groups: Array.isArray(groupsRaw.groups) ? groupsRaw.groups : [],
      members: groupsRaw.members && typeof groupsRaw.members === "object" ? groupsRaw.members : {},
      selected: typeof groupsRaw.selected === "string" ? groupsRaw.selected : "all",
    } : null;
    var remindersRaw = parseJson(safeGet(REMINDERS_KEY), {});
    var reminders = remindersRaw && typeof remindersRaw === "object" && !Array.isArray(remindersRaw) ? remindersRaw : {};
    var pinnedRaw = parseJson(safeGet(PIN_KEY), []);
    var pinned = Array.isArray(pinnedRaw) ? pinnedRaw.map(String) : [];
    var listRaw = safeGet(LIST_KEY);
    var hiddenRaw = safeGet(HIDDEN_KEY);
    var hasGroups = !!(groups && (groups.groups.length || Object.keys(groups.members).length));
    var hasLegacy = notes.length > 0 || hasGroups || Object.keys(reminders).length > 0 ||
      pinned.length > 0 || listRaw !== null || hiddenRaw !== null;
    return {
      hasLegacy: hasLegacy,
      notes: notes,
      groups: groups,
      reminders: reminders,
      pinned: pinned,
      list: listRaw === "1",
      hidden: hiddenRaw === "1",
    };
  }

  function buildPayload(local, client) {
    var notes = local.notes.map(function (note) {
      var legacyKey = legacyKeyOf(note);
      var item = {
        legacy_key: legacyKey,
        client_key: clientKeyOf(legacyKey),
        text: typeof note.text === "string" ? note.text : "",
        color: typeof note.color === "string" ? note.color : "#fef3c7",
      };
      if (typeof note.x === "number") item.x = Math.round(note.x);
      if (typeof note.y === "number") item.y = Math.round(note.y);
      return item;
    });
    var payload = {
      client_id: client,
      notes: notes,
      reminders: local.reminders,
      pinned: local.pinned,
      view: {
        list: local.list,
        hidden: local.hidden,
        selected: local.groups ? local.groups.selected : "all",
      },
    };
    if (local.groups) payload.groups = local.groups;
    return payload;
  }

  function clearLegacy() {
    [NOTES_KEY, REMINDERS_KEY, GROUPS_KEY, PIN_KEY, LIST_KEY, HIDDEN_KEY].forEach(safeRemove);
  }

  // apiFn is notes.js api(); resolves true only when server state changed and
  // the caller should re-read GET /api/notes.
  function migrate(apiFn) {
    if (migrated()) return Promise.resolve(false);
    var local = collect();
    if (!local.hasLegacy) {
      markMigrated();
      return Promise.resolve(false);
    }
    var client = clientId();
    var post = typeof apiFn === "function"
      ? apiFn
      : window.GBNotesCore && window.GBNotesCore.api;
    if (typeof post !== "function") return Promise.resolve(false);
    return post("/api/notes/import", {
      method: "POST",
      body: JSON.stringify(buildPayload(local, client)),
    }).then(function (result) {
      clearLegacy();
      markMigrated();
      var changed = !(result && result.already_migrated === true);
      return changed;
    }).catch(function (err) {
      window.gbLog && window.gbLog.warn
        ? window.gbLog.warn("notes: legacy migration deferred: " + err)
        : null;
      if (window.GBNotesSync) {
        window.GBNotesSync.reportError(err, "notes-migration-failed");
      }
      return false;
    });
  }

  window.GBNotesLegacy = {
    migrate: migrate,
    hasPending: function () { return !migrated() && collect().hasLegacy; },
    clientId: clientId,
  };
})();
