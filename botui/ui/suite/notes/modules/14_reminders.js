"use strict";

/*
 * Sticky Notes personal reminders (#4031).
 * A reminder is personal board state attached to a note's stable key, kept
 * apart from the shared note so a small follow-up never becomes a task or a
 * Chat request. The due instant and the time zone it was set in are stored.
 * Reconciliation runs on load, visibility change and focus; an overdue note is
 * listed exactly once until it is recovered, snoozed or cleared.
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
      var parsed = JSON.parse((window.GBNotesPreferences || localStorage).getItem(KEY) || "{}");
      return parsed && typeof parsed === "object" ? parsed : {};
    } catch (err) {
      return {};
    }
  }

  function write(map) {
    try {
      (window.GBNotesPreferences || localStorage).setItem(KEY, JSON.stringify(map));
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

  // Keep the due instant and the zone it was captured in; a later visit in
  // another zone still shows the same instant in the current local time.
  function zone(ms) {
    var date = new Date(ms);
    var name = "";
    try {
      name = Intl.DateTimeFormat().resolvedOptions().timeZone || "";
    } catch (err) {
      name = "";
    }
    return { offsetMin: -date.getTimezoneOffset(), name: name };
  }

  function redraw() {
    if (window.GBNotesRender && typeof window.GBNotesRender.draw === "function") {
      window.GBNotesRender.draw();
    } else {
      refreshBanner();
    }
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
    var saved = remap(key, when);
    if (!saved) return false;
    announce("notes-reminder-set", "Reminder set for {time}.", { time: format(saved) });
    redraw();
    return true;
  }

  function drop(key, keyName, fallback, params) {
    var k = noteKey(key);
    var map = read();
    if (!Object.prototype.hasOwnProperty.call(map, k)) return false;
    delete map[k];
    if (!write(map)) return false;
    announce(keyName, fallback, params);
    redraw();
    return true;
  }

  function clear(key) {
    return drop(key, "notes-reminder-cleared", "Reminder cleared. The note stays on the board.");
  }

  function dismiss(key) {
    return drop(key, "notes-reminder-dismissed", "Reminder dismissed. The note stays on the board.");
  }

  function snooze(key, ms, now) {
    var base = isFinite(now) ? now : Date.now();
    var span = isFinite(ms) && ms > 0 ? ms : SNOOZE_MS;
    var current = entry(key);
    var saved = remap(key, base + span, { snoozedFromMs: current ? current.dueAtMs : null });
    if (!saved) return false;
    announce("notes-reminder-snoozed", "Reminder snoozed until {time}.", { time: format(saved) });
    redraw();
    return true;
  }

  // Recover brings the card forward and clears the occurrence in one step, so
  // choosing the same overdue note twice cannot queue a second occurrence.
  function recover(key) {
    var k = noteKey(key);
    var map = read();
    if (!Object.prototype.hasOwnProperty.call(map, k)) return false;
    delete map[k];
    if (!write(map)) return false;
    announce("notes-reminder-recovered", "Reminder recovered. The note is on the board.");
    if (window.GBNotesRender && typeof window.GBNotesRender.focusOn === "function") {
      window.GBNotesRender.focusOn(k);
    }
    redraw();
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
  };

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", init, { once: true });
  } else {
    init();
  }
})();
