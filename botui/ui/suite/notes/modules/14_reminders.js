"use strict";
/*
 * Sticky Notes personal reminders (#4031, #4660).
 * A reminder is personal account state attached to a note's stable key, kept
 * apart from the shared note so a small follow-up never becomes a task or a
 * Chat request. When signed in the due instant, time zone and state live in
 * PostgreSQL through /api/notes/:id/reminder; the session provides the offline
 * cache. Reconciliation runs on load, visibility change and focus; an overdue
 * note is listed exactly once until it is recovered, snoozed or cleared.
 */
(function () {
  if (!window.GBNotes) return;
  var KEY = "gb-sticky-notes-reminders";
  var SNOOZE_MS = 10 * 60 * 1000;
  var statusTimer = null;
  var lastBannerCount = 0;
  function t(key, fallback, params) {
    var text = typeof window.gbT === "function" ? window.gbT(key, fallback) : fallback;
    Object.keys(params || {}).forEach(function (name) {
      text = text.split("{" + name + "}").join(String(params[name]));
    });
    return text;
  }
  function warn(message, err) {
    if (window.gbLog && typeof window.gbLog.warn === "function") {
      window.gbLog.warn("notes: " + message + ": " + err);
    }
  }
  function announce(key, fallback, params) {
    var node = document.getElementById("notesReminderStatus");
    if (!node) return;
    node.textContent = t(key, fallback, params);
    node.hidden = false;
    if (typeof clearTimeout === "function") clearTimeout(statusTimer);
    if (typeof setTimeout === "function") {
      statusTimer = setTimeout(function () { node.hidden = true; }, 6000);
    }
  }
  function noteKey(value) {
    if (value && typeof value === "object") return String(window.GBNotes.keyOf(value));
    if (value === undefined || value === null) return "";
    return String(value);
  }
  function read() {
    try {
      var parsed = JSON.parse((window.GBNotesCore?.cache || window.GBNotesPreferences || localStorage).getItem(KEY) || "{}");
      return parsed && typeof parsed === "object" ? parsed : {};
    } catch (err) {
      return {};
    }
  }
  function write(map) {
    try {
      (window.GBNotesCore?.cache || window.GBNotesPreferences || localStorage).setItem(KEY, JSON.stringify(map));
      return true;
    } catch (err) {
      warn("reminder not saved", err);
      announce("notes-reminder-failed", "Could not save the reminder in this browser.");
      return false;
    }
  }
  // A usable reminder is scheduled and has a real due instant.
  function valid(entry) {
    return !!entry && entry.status === "scheduled" &&
      typeof entry.dueAtMs === "number" && isFinite(entry.dueAtMs) && entry.dueAtMs > 0;
  }
  function isServer() {
    return !!(window.GBNotesCore && typeof window.GBNotesCore.isServer === "function" &&
      window.GBNotesCore.isServer());
  }
  function legacyPending() {
    return !!(window.GBNotesLegacy && typeof window.GBNotesLegacy.hasPending === "function" &&
      window.GBNotesLegacy.hasPending());
  }
  function noteFor(key) {
    var items = window.GBNotes.list() || [];
    for (var i = 0; i < items.length; i += 1) {
      if (window.GBNotes.keyOf(items[i]) === String(key)) return items[i];
    }
    return null;
  }
  function entry(key) {
    var map = read();
    var saved = map[noteKey(key)];
    return valid(saved) ? saved : null;
  }
  function format(saved) {
    if (!saved || !isFinite(saved.dueAtMs)) return "";
    try {
      if (typeof window.gbFormatDateTime === "function") {
        return window.gbFormatDateTime(new Date(saved.dueAtMs));
      }
    } catch (err) {
      warn("reminder time not formatted", err);
    }
    try {
      return new Date(saved.dueAtMs).toLocaleString();
    } catch (err) {
      return String(saved.dueAtMs);
    }
  }
  function zoneName() {
    try {
      return Intl.DateTimeFormat().resolvedOptions().timeZone || "UTC";
    } catch (err) {
      return "UTC";
    }
  }
  // Keep the due instant and the zone it was captured in; a later visit in
  // another zone still shows the same instant in the current local time.
  function zone(ms) {
    var date = new Date(ms);
    return { offsetMin: -date.getTimezoneOffset(), name: zoneName() };
  }
  function redraw() {
    if (window.GBNotesRender && typeof window.GBNotesRender.draw === "function") {
      window.GBNotesRender.draw();
    } else {
      refreshBanner();
    }
  }
  function fromServerNote(note) {
    if (!note || !note.reminder_at) return null;
    var state = String(note.reminder_state || "active").toLowerCase();
    if (state !== "active" && state !== "snoozed") return null;
    var due = Date.parse(note.reminder_at);
    if (!isFinite(due) || due <= 0) return null;
    var entryValue = {
      dueAtMs: due,
      tzOffsetMin: -new Date(due).getTimezoneOffset(),
      tzName: note.reminder_zone || "UTC",
      status: "scheduled",
      setAtMs: Date.parse(note.preferences_updated_at || note.reminder_at) || Date.now(),
      serverState: state,
    };
    if (note.reminder_snoozed_from) {
      var from = Date.parse(note.reminder_snoozed_from);
      if (isFinite(from)) entryValue.snoozedFromMs = from;
    }
    return entryValue;
  }
  function restoreEntry(key, previous) {
    var map = read();
    if (previous === undefined) delete map[key];
    else map[key] = previous;
    write(map);
    redraw();
  }
  function pushServer(key, payload, previous) {
    if (!isServer() || !key || key.indexOf("pending-") === 0) return;
    var core = window.GBNotesCore;
    if (!core || typeof core.api !== "function" || !core.note || !core.note(key)) return;
    core.api("/api/notes/" + encodeURIComponent(key) + "/reminder", {
      method: "POST",
      body: JSON.stringify(payload),
    }).then(function (data) {
      if (!data || !data.note) return;
      core.replaceNote(key, data.note);
      var map = read();
      var updated = fromServerNote(data.note);
      if (updated) map[key] = updated;
      else delete map[key];
      write(map);
      refreshBanner();
    }).catch(function (err) {
      restoreEntry(key, previous);
      if (window.GBNotesSync) window.GBNotesSync.reportError(err, "notes-reminder-save-failed");
    });
  }
  function remap(key, when, extra) {
    var k = noteKey(key);
    if (!k || !noteFor(k)) return null;
    var map = read();
    var tz = zone(when);
    map[k] = Object.assign({
      dueAtMs: Math.round(when),
      tzOffsetMin: tz.offsetMin,
      tzName: tz.name,
      status: "scheduled",
      setAtMs: Date.now(),
    }, extra || {});
    return write(map) ? map[k] : null;
  }
  function set(key, dueAtMs) {
    var when = typeof dueAtMs === "number" ? dueAtMs : Number(dueAtMs);
    if (!isFinite(when) || when <= 0) {
      announce("notes-reminder-invalid", "Pick a valid date and time.");
      return false;
    }
    var k = noteKey(key);
    var before = read()[k];
    var saved = remap(key, when);
    if (!saved) return false;
    announce("notes-reminder-set", "Reminder set for {time}.", { time: format(saved) });
    redraw();
    pushServer(k, {
      action: "set",
      at: new Date(saved.dueAtMs).toISOString(),
      zone: saved.tzName || "UTC",
    }, before);
    return true;
  }
  function drop(key, keyName, fallback, params, action) {
    var k = noteKey(key);
    var map = read();
    if (!Object.prototype.hasOwnProperty.call(map, k)) return false;
    var before = map[k];
    delete map[k];
    if (!write(map)) return false;
    announce(keyName, fallback, params);
    redraw();
    pushServer(k, { action: action }, before);
    return true;
  }
  function clear(key) {
    return drop(key, "notes-reminder-cleared", "Reminder cleared. The note stays on the board.", null, "clear");
  }
  function dismiss(key) {
    return drop(key, "notes-reminder-dismissed", "Reminder dismissed. The note stays on the board.", null, "dismiss");
  }
  function snooze(key, ms, now) {
    var base = isFinite(now) ? now : Date.now();
    var span = isFinite(ms) && ms > 0 ? ms : SNOOZE_MS;
    var current = entry(key);
    var k = noteKey(key);
    var before = read()[k];
    var saved = remap(key, base + span, { snoozedFromMs: current ? current.dueAtMs : null });
    if (!saved) return false;
    announce("notes-reminder-snoozed", "Reminder snoozed until {time}.", { time: format(saved) });
    redraw();
    pushServer(k, {
      action: "snooze",
      minutes: Math.max(1, Math.round(span / 60000)),
      zone: saved.tzName || "UTC",
    }, before);
    return true;
  }
  // Recover brings the card forward and clears the occurrence in one step, so
  // choosing the same overdue note twice cannot queue a second occurrence.
  function recover(key) {
    var k = noteKey(key);
    var map = read();
    if (!Object.prototype.hasOwnProperty.call(map, k)) return false;
    var before = map[k];
    delete map[k];
    if (!write(map)) return false;
    announce("notes-reminder-recovered", "Reminder recovered. The note is on the board.");
    if (window.GBNotesRender && typeof window.GBNotesRender.focusOn === "function") {
      window.GBNotesRender.focusOn(k);
    }
    redraw();
    pushServer(k, { action: "recover" }, before);
    return true;
  }
  function overdue(now) {
    var at = isFinite(now) ? now : Date.now();
    var map = read();
    var items = window.GBNotes.list() || [];
    var found = [];
    items.forEach(function (note) {
      var k = window.GBNotes.keyOf(note);
      var saved = map[k];
      if (!valid(saved) || saved.dueAtMs > at) return;
      found.push({ key: String(k), note: note, entry: saved });
    });
    found.sort(function (a, b) { return a.entry.dueAtMs - b.entry.dueAtMs; });
    return found;
  }
  // Removed notes must not leave a phantom reminder behind on the next visit.
  function prune() {
    var map = read();
    var items = window.GBNotes.list() || [];
    // Before the list loads (or with an empty board) we cannot tell a deleted
    // note from one that has not arrived yet, so keep the personal state.
    if (!items.length) return true;
    var known = {};
    items.forEach(function (note) {
      known[window.GBNotes.keyOf(note)] = true;
    });
    var changed = false;
    Object.keys(map).forEach(function (k) {
      if (known[k]) return;
      delete map[k];
      changed = true;
    });
    return changed ? write(map) : true;
  }
  function preview(note) {
    var text = String((note && note.text) || "").replace(/\s+/g, " ").trim();
    if (!text) return t("notes-reminder-untitled", "Untitled note");
    return text.length <= 30 ? text : text.slice(0, 30).trim() + "…";
  }
  function button(host, label, action, key) {
    var node = document.createElement("button");
    node.type = "button";
    node.className = "notes-reminder-action";
    node.textContent = label;
    node.setAttribute("data-reminder-action", action);
    node.dataset.reminderAction = action;
    node.addEventListener("click", function () {
      if (action === "recover") recover(key);
      else if (action === "snooze") snooze(key);
      else if (action === "clear") clear(key);
    });
    host.appendChild(node);
    return node;
  }
  function markCards(items) {
    var board = document.getElementById("notesBoard") || document.getElementById("notes-list");
    if (!board || typeof board.querySelectorAll !== "function") return;
    var due = {};
    (items || []).forEach(function (item) { due[String(item.key)] = true; });
    Array.prototype.slice.call(board.querySelectorAll(".note-card")).forEach(function (card) {
      if (!card || typeof card.getAttribute !== "function") return;
      var key = String(card.getAttribute("data-key"));
      if (due[key]) card.setAttribute("data-remind-due", "1");
      else if (typeof card.removeAttribute === "function") card.removeAttribute("data-remind-due");
    });
  }
  function refreshBanner(now) {
    var banner = document.getElementById("notesReminderBanner");
    if (!banner) return [];
    var items = overdue(now);
    markCards(items);
    // Announce a new overdue occurrence once; silent redraws do not repeat it.
    if (items.length !== lastBannerCount) {
      lastBannerCount = items.length;
      if (items.length) announce("notes-reminder-banner", "Reminders to recover");
    }
    var title = document.getElementById("notesReminderTitle");
    var host = document.getElementById("notesReminderItems");
    if (!items.length) {
      banner.hidden = true;
      if (title) title.textContent = "";
      if (host) host.innerHTML = "";
      return items;
    }
    banner.hidden = false;
    if (title) title.textContent = t("notes-reminder-banner", "Reminders to recover");
    if (!host) return items;
    host.innerHTML = "";
    items.forEach(function (item) {
      var row = document.createElement("li");
      row.className = "notes-reminder-item";
      row.setAttribute("data-reminder-key", item.key);
      var text = document.createElement("span");
      text.className = "notes-reminder-text";
      text.textContent = t("notes-reminder-item", "{title} was due {time}", {
        title: preview(item.note),
        time: format(item.entry),
      });
      row.appendChild(text);
      button(row, t("notes-reminder-recover", "Recover"), "recover", item.key);
      button(row, t("notes-reminder-snooze", "Snooze 10 minutes"), "snooze", item.key);
      button(row, t("notes-reminder-clear", "Clear reminder"), "clear", item.key);
      host.appendChild(row);
    });
    return items;
  }
  function reconcile(now) {
    prune();
    return refreshBanner(now);
  }
  function applyServer(notes) {
    if (legacyPending()) return read();
    var map = {};
    (notes || []).forEach(function (note) {
      if (!note) return;
      var entryValue = fromServerNote(note);
      if (entryValue) map[String(window.GBNotes.keyOf(note))] = entryValue;
    });
    write(map);
    refreshBanner();
    return map;
  }
  function remapKey(oldKey, newKey) {
    var oldId = String(oldKey);
    var bare = oldId.indexOf("pending-") === 0 ? oldId.slice("pending-".length) : oldId;
    var aliases = [oldId, bare, "pending-" + bare];
    var map = read();
    var moved = null;
    aliases.forEach(function (alias) {
      if (map[alias]) { moved = map[alias]; delete map[alias]; }
    });
    if (!moved) return false;
    map[String(newKey)] = moved;
    write(map);
    pushServer(String(newKey), {
      action: "set",
      at: new Date(moved.dueAtMs).toISOString(),
      zone: moved.tzName || "UTC",
    }, undefined);
    return true;
  }
  function resume() {
    reconcile(Date.now());
    if (window.GBNotesRender && typeof window.GBNotesRender.draw === "function") {
      window.GBNotesRender.draw();
    }
  }
  function init() {
    if (!window.__gbNotesReminderEvents) {
      window.__gbNotesReminderEvents = true;
      document.addEventListener("visibilitychange", function () {
        if (!document.hidden) resume();
      });
      if (typeof window.addEventListener === "function") {
        window.addEventListener("focus", resume);
      }
    }
    resume();
  }
  window.GBNotesReminders = {
    set: set,
    clear: clear,
    dismiss: dismiss,
    snooze: snooze,
    recover: recover,
    entry: entry,
    overdue: overdue,
    reconcile: reconcile,
    refreshBanner: refreshBanner,
    format: format,
    keyOf: noteKey,
    snoozeMs: SNOOZE_MS,
    applyServer: applyServer,
    remapKey: remapKey,
  };
  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", init, { once: true });
  } else {
    init();
  }
})();
