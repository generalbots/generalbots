"use strict";
/*
 * Sticky Notes project groups (#4030, #4660).
 * A named project is personal account state persisted through
 * /api/notes/groups and /api/notes/:id/group; the session provides the offline
 * cache. Filtering only hides cards: placement is computed for every note, so
 * switching groups never moves a card. Older notes without a membership are
 * Ungrouped.
 */
(function () {
  if (!window.GBNotes) return;
  var KEY = "gb-sticky-notes-groups";
  var ALL = "all";
  var NONE = "ungrouped";
  var MAX_NAME = 40;
  var seq = 0;
  var lastFailed = null;
  var pendingOp = null;
  var statusTimer = null;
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
    var node = document.getElementById("notesGroupsStatus");
    if (!node) return;
    node.textContent = t(key, fallback, params);
    node.hidden = false;
    if (typeof clearTimeout === "function") clearTimeout(statusTimer);
    if (typeof setTimeout === "function") {
      statusTimer = setTimeout(function () { node.hidden = true; }, 6000);
    }
  }
  function retryButton() {
    return document.getElementById("notesGroupsRetry");
  }
  function showRetry(show) {
    var button = retryButton();
    if (button) button.hidden = !show;
  }
  function snapshot(state) {
    return {
      groups: state.groups.map(function (group) { return { id: group.id, name: group.name }; }),
      members: Object.assign({}, state.members),
      selected: state.selected,
    };
  }
  function normalize(raw) {
    var out = { groups: [], members: {}, selected: ALL };
    if (!raw || typeof raw !== "object") return out;
    var seen = {};
    (Array.isArray(raw.groups) ? raw.groups : []).forEach(function (group) {
      if (!group || typeof group.id !== "string" || !group.id) return;
      if (typeof group.name !== "string") return;
      var name = group.name.trim().slice(0, MAX_NAME);
      if (!name || seen[group.id]) return;
      seen[group.id] = true;
      out.groups.push({ id: group.id, name: name });
    });
    var members = raw.members && typeof raw.members === "object" ? raw.members : {};
    Object.keys(members).forEach(function (key) {
      var id = members[key];
      if (typeof id === "string" && seen[id]) out.members[key] = id;
    });
    if (raw.selected === ALL || raw.selected === NONE || seen[raw.selected]) out.selected = raw.selected;
    return out;
  }
  function read() {
    try {
      return normalize(JSON.parse((window.GBNotesCore?.cache || window.GBNotesPreferences || localStorage).getItem(KEY) || "null"));
    } catch (err) {
      return normalize(null);
    }
  }
  function write(state) {
    try {
      (window.GBNotesCore?.cache || window.GBNotesPreferences || localStorage).setItem(KEY, JSON.stringify(state));
      lastFailed = null;
      showRetry(false);
      return true;
    } catch (err) {
      lastFailed = state;
      showRetry(true);
      warn("group preference not saved", err);
      announce("notes-groups-failed", "Could not save the group in this browser.");
      return false;
    }
  }
  function failedServer(before, retry, key, fallback) {
    write(normalize(before));
    pendingOp = retry || null;
    showRetry(!!pendingOp);
    announce(key || "notes-groups-save-failed", fallback || "Could not save the group on the server.");
    refresh();
    redraw();
  }
  function retry() {
    if (pendingOp) {
      var op = pendingOp;
      pendingOp = null;
      showRetry(false);
      op();
      return true;
    }
    if (!lastFailed) return false;
    var state = lastFailed;
    lastFailed = null;
    if (!write(state)) return false;
    announce("notes-groups-saved", "Group preference saved.");
    refresh();
    redraw();
    return true;
  }
  function groups() {
    return read().groups.slice();
  }
  function selected() {
    return read().selected;
  }
  function noteKey(value) {
    if (value && typeof value === "object") return String(window.GBNotes.keyOf(value));
    if (value === undefined || value === null) return "";
    return String(value);
  }
  function keyOf(note) {
    return String(window.GBNotes.keyOf(note));
  }
  function memberOf(state, key, ts) {
    var k = String(key);
    if (state.members[k]) return state.members[k];
    var bare = k.indexOf("pending-") === 0 ? k.slice("pending-".length) : k;
    if (state.members[bare]) return state.members[bare];
    if (state.members["pending-" + bare]) return state.members["pending-" + bare];
    if (ts !== undefined && ts !== null && state.members[String(ts)]) return state.members[String(ts)];
    return null;
  }
  function groupOf(value) {
    var ts = value && typeof value === "object" ? value.ts : undefined;
    return memberOf(read(), noteKey(value), ts);
  }
  function groupById(state, id) {
    for (var i = 0; i < state.groups.length; i += 1) {
      if (state.groups[i].id === id) return state.groups[i];
    }
    return null;
  }
  // The acceptance contract: filtering never rewrites coordinates or text.
  function matches(note, selectedKey, memberMap) {
    var key = noteKey(note);
    var group = null;
    if (memberMap) {
      group = memberMap[key] || (note && note.ts !== undefined ? memberMap[String(note.ts)] : null) || null;
    } else {
      group = groupOf(note);
    }
    var sel = selectedKey === undefined ? selected() : selectedKey;
    if (sel === ALL) return true;
    return sel === NONE ? !group : group === sel;
  }
  function filter(items) {
    var state = read();
    var sel = state.selected;
    return (items || []).filter(function (note) { return matches(note, sel, state.members); });
  }
  function count(items) {
    var state = read();
    var out = { all: (items || []).length, ungrouped: 0, groups: {} };
    state.groups.forEach(function (group) { out.groups[group.id] = 0; });
    (items || []).forEach(function (note) {
      var id = memberOf(state, keyOf(note), note.ts);
      if (id && Object.prototype.hasOwnProperty.call(out.groups, id)) out.groups[id] += 1;
      else out.ungrouped += 1;
    });
    return out;
  }
  function redraw() {
    if (window.GBNotes && typeof window.GBNotes.render === "function") window.GBNotes.render();
  }
  function record(entry) {
    if (window.GBNotes && typeof window.GBNotes.recordUndo === "function") window.GBNotes.recordUndo(entry);
  }
  function syncCall(name, args) {
    var sync = window.GBNotesGroupsSync;
    if (sync && typeof sync[name] === "function") sync[name].apply(sync, args);
  }
  function setSelected(key) {
    var state = read();
    var next = key;
    if (next !== ALL && next !== NONE && !groupById(state, next)) next = ALL;
    if (state.selected === next) return true;
    var before = snapshot(state);
    state.selected = next;
    if (!write(state)) return false;
    refresh();
    redraw();
    syncCall("setSelected", [next, before, function () { setSelected(next); }]);
    return true;
  }
  // Move one note between groups. Only the personal mapping changes: the note
  // text, colour and coordinates are never touched.
  function move(value, groupId) {
    var key = noteKey(value);
    if (!key) return false;
    var state = read();
    var note = null;
    (window.GBNotes.list() || []).forEach(function (item) {
      if (String(window.GBNotes.keyOf(item)) === key) note = item;
    });
    var ts = note && note.ts !== undefined ? String(note.ts) : "";
    var next = groupId ? String(groupId) : "";
    if (next && !groupById(state, next)) return false;
    if (memberOf(state, key, ts) === (next || null)) return true;
    var before = snapshot(state);
    var members = Object.assign({}, state.members);
    delete members[key];
    delete members[ts];
    var bare = key.indexOf("pending-") === 0 ? key.slice("pending-".length) : key;
    delete members[bare];
    delete members["pending-" + bare];
    if (next) members[key] = next;
    state.members = members;
    if (!write(state)) return false;
    record({ kind: "groups", before: before, after: snapshot(state) });
    var group = next ? groupById(state, next) : null;
    announce("notes-groups-moved", "Note moved to {name}.", {
      name: group ? group.name : t("notes-groups-ungrouped", "Ungrouped"),
    });
    refresh();
    redraw();
    syncCall("move", [key, next || null, before, function () { move(key, next || null); }]);
    return true;
  }
  function assignNew(value) {
    var sel = selected();
    if (!sel || sel === ALL || sel === NONE) return false;
    return move(value, sel);
  }
  function duplicate(state, name, exceptId) {
    var wanted = name.toLowerCase();
    return state.groups.some(function (group) {
      return group.id !== exceptId && group.name.toLowerCase() === wanted;
    });
  }
  function cleanName(value) {
    return String(value === undefined || value === null ? "" : value).trim().slice(0, MAX_NAME);
  }
  function newId() {
    seq += 1;
    return "g:" + Date.now().toString(36) + ":" + seq.toString(36);
  }
  function create(name) {
    var clean = cleanName(name);
    if (!clean) {
      announce("notes-groups-invalid", "Give the group a name.");
      return null;
    }
    var state = read();
    if (duplicate(state, clean, "")) {
      announce("notes-groups-duplicate", "A group with that name already exists.");
      return null;
    }
    var before = snapshot(state);
    var group = { id: newId(), name: clean };
    state.groups.push(group);
    state.selected = group.id;
    if (!write(state)) return null;
    announce("notes-groups-created", "Group created.");
    refresh();
    redraw();
    syncCall("create", [group.id, clean, before, function () { create(clean); }]);
    return group;
  }
  function rename(id, name) {
    var clean = cleanName(name);
    var state = read();
    var group = groupById(state, id);
    if (!group) return false;
    if (!clean) {
      announce("notes-groups-invalid", "Give the group a name.");
      return false;
    }
    if (duplicate(state, clean, id)) {
      announce("notes-groups-duplicate", "A group with that name already exists.");
      return false;
    }
    var before = snapshot(state);
    group.name = clean;
    if (!write(state)) return false;
    record({ kind: "groups", before: before, after: snapshot(state) });
    announce("notes-groups-renamed", "Group renamed.");
    refresh();
    redraw();
    syncCall("rename", [id, clean, before, function () { rename(id, clean); }]);
    return true;
  }
  // Dissolve removes only the group and its memberships. Every note survives,
  // moves to Ungrouped, and keeps its coordinates.
  function dissolve(id) {
    var state = read();
    if (!groupById(state, id)) return false;
    var before = snapshot(state);
    state.groups = state.groups.filter(function (group) { return group.id !== id; });
    var members = {};
    Object.keys(state.members).forEach(function (key) {
      if (state.members[key] !== id) members[key] = state.members[key];
    });
    state.members = members;
    if (state.selected === id) state.selected = NONE;
    if (!write(state)) return false;
    record({ kind: "groups", before: before, after: snapshot(state) });
    announce("notes-groups-dissolved", "Group dissolved. Its notes are Ungrouped.");
    refresh();
    redraw();
    syncCall("dissolve", [id, before, function () { dissolve(id); }]);
    return true;
  }
  // Undo of move/rename/dissolve restores the exact personal snapshot.
  function restore(snapshotValue) {
    if (!snapshotValue) return false;
    var state = normalize({
      groups: snapshotValue.groups,
      members: snapshotValue.members,
      selected: snapshotValue.selected,
    });
    if (!write(state)) return false;
    refresh();
    redraw();
    return true;
  }
  function refresh() {
    if (window.GBNotesGroupEditor && typeof window.GBNotesGroupEditor.refresh === "function") {
      window.GBNotesGroupEditor.refresh();
    }
  }
  function selectMarkup(value, label) {
    if (window.GBNotesGroupEditor && typeof window.GBNotesGroupEditor.selectMarkup === "function") {
      return window.GBNotesGroupEditor.selectMarkup(value, label);
    }
    return "";
  }
  function applyServer(data) {
    var sync = window.GBNotesGroupsSync;
    return sync && typeof sync.applyServer === "function" ? sync.applyServer(data) : read();
  }
  function remapKey(oldKey, newKey) {
    var sync = window.GBNotesGroupsSync;
    return !!(sync && typeof sync.remapKey === "function" && sync.remapKey(oldKey, newKey));
  }
  function bindSwitcher() {
    var select = document.getElementById("notesGroupFilter");
    if (select && !select.__gbGroupsFilterBound) {
      select.__gbGroupsFilterBound = true;
      select.addEventListener("change", function () { setSelected(select.value); });
    }
    var retryNode = retryButton();
    if (retryNode && !retryNode.__gbGroupsRetryBound) {
      retryNode.__gbGroupsRetryBound = true;
      retryNode.addEventListener("click", retry);
    }
  }
  function init() {
    bindSwitcher();
    showRetry(!!lastFailed || !!pendingOp);
    refresh();
  }
  window.GBNotesGroupsInternals = {
    read: read,
    write: write,
    normalize: normalize,
    snapshot: snapshot,
    failed: failedServer,
    refresh: refresh,
    redraw: redraw,
  };
  window.GBNotesGroups = {
    all: ALL,
    ungrouped: NONE,
    list: groups,
    selected: selected,
    groupOf: groupOf,
    matches: matches,
    filter: filter,
    count: count,
    setSelected: setSelected,
    move: move,
    assignNew: assignNew,
    create: create,
    rename: rename,
    dissolve: dissolve,
    restore: restore,
    retry: retry,
    selectMarkup: selectMarkup,
    refresh: refresh,
    keyOf: noteKey,
    applyServer: applyServer,
    remapKey: remapKey,
  };
  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", init, { once: true });
  } else {
    init();
  }
})();
