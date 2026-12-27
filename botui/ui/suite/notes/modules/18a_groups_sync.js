"use strict";

/*
 * Sticky Notes group server sync (#4660).
 * Keeps the optimistic local cache of 18_groups.js in step with PostgreSQL:
 * create/rename/dissolve groups, assign notes, persist the selected filter,
 * and apply server snapshots without overwriting a pending legacy import.
 */
(function () {
  if (!window.GBNotesGroups) return;

  function internals() {
    return window.GBNotesGroupsInternals || {};
  }

  function isServer() {
    return !!(window.GBNotesCore && typeof window.GBNotesCore.isServer === "function" &&
      window.GBNotesCore.isServer());
  }

  function legacyPending() {
    return !!(window.GBNotesLegacy && typeof window.GBNotesLegacy.hasPending === "function" &&
      window.GBNotesLegacy.hasPending());
  }

  function serverApi() {
    var core = window.GBNotesCore;
    if (!isServer() || !core || typeof core.api !== "function") return null;
    return core;
  }

  function isServerId(value) {
    return /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i.test(String(value || ""));
  }

  function report(err) {
    if (window.GBNotesSync) window.GBNotesSync.reportError(err, "notes-groups-save-failed");
  }

  function failed(before, retry) {
    internals().failed(before, retry, "notes-groups-save-failed");
  }

  function create(tempId, name, before, retry) {
    var core = serverApi();
    if (!core) return;
    core.api("/api/notes/groups", {
      method: "POST",
      body: JSON.stringify({ name: name }),
    }).then(function (data) {
      var created = data && data.group;
      if (!created || !created.id) return;
      var current = internals().read();
      var mapped = {};
      Object.keys(current.members).forEach(function (key) {
        mapped[key] = current.members[key] === tempId ? created.id : current.members[key];
      });
      current.members = mapped;
      current.groups = current.groups.map(function (item) {
        return item.id === tempId ? { id: created.id, name: created.name || name } : item;
      });
      if (current.selected === tempId) current.selected = created.id;
      internals().write(current);
      internals().refresh();
      internals().redraw();
    }).catch(function (err) {
      failed(before, retry);
      report(err);
    });
  }

  function rename(id, name, before, retry) {
    var core = serverApi();
    if (!core || !isServerId(id)) return;
    core.api("/api/notes/groups/" + encodeURIComponent(id), {
      method: "PATCH",
      body: JSON.stringify({ name: name }),
    }).catch(function (err) {
      failed(before, retry);
      report(err);
    });
  }

  function dissolve(id, before, retry) {
    var core = serverApi();
    if (!core || !isServerId(id)) return;
    core.api("/api/notes/groups/" + encodeURIComponent(id), { method: "DELETE" })
      .catch(function (err) {
        failed(before, retry);
        report(err);
      });
  }

  function move(key, next, before, retry) {
    var core = serverApi();
    if (!core || !isServerId(key) || (next && !isServerId(next))) return;
    if (typeof core.note !== "function" || !core.note(key)) return;
    core.api("/api/notes/" + encodeURIComponent(key) + "/group", {
      method: "PUT",
      body: JSON.stringify({ group_id: next || null }),
    }).then(function (data) {
      if (data && data.note && typeof core.replaceNote === "function") core.replaceNote(key, data.note);
    }).catch(function (err) {
      failed(before, retry);
      report(err);
    });
  }

  function setSelected(next, before, retry) {
    var core = serverApi();
    if (!core) return;
    core.api("/api/notes/preferences", {
      method: "PATCH",
      body: JSON.stringify({ selected_group_id: next }),
    }).catch(function (err) {
      failed(before, retry);
      report(err);
    });
  }

  function applyServer(data) {
    if (legacyPending()) return internals().read();
    var groupsIn = Array.isArray(data.groups) ? data.groups : [];
    var members = {};
    var known = {};
    groupsIn.forEach(function (group) {
      if (group && typeof group.id === "string") known[group.id] = true;
    });
    (data.notes || []).forEach(function (note) {
      if (!note || !note.group_id || !known[note.group_id]) return;
      var key = String(window.GBNotes.keyOf(note));
      members[key] = note.group_id;
      if (note.ts !== undefined && note.ts !== null) members[String(note.ts)] = note.group_id;
    });
    var selectedPref = data.preferences && typeof data.preferences.selected_group_id === "string"
      ? data.preferences.selected_group_id : "all";
    var state = internals().normalize({ groups: groupsIn, members: members, selected: selectedPref });
    internals().write(state);
    internals().refresh();
    return state;
  }

  function remapKey(oldKey, newKey) {
    var oldId = String(oldKey);
    var bare = oldId.indexOf("pending-") === 0 ? oldId.slice("pending-".length) : oldId;
    var aliases = [oldId, bare, "pending-" + bare];
    var state = internals().read();
    var found = "";
    aliases.forEach(function (alias) {
      if (state.members[alias]) { found = state.members[alias]; delete state.members[alias]; }
    });
    if (!found) return false;
    state.members[String(newKey)] = found;
    internals().write(state);
    var core = serverApi();
    if (core && isServerId(newKey) && isServerId(found) &&
        typeof core.note === "function" && core.note(String(newKey))) {
      core.api("/api/notes/" + encodeURIComponent(String(newKey)) + "/group", {
        method: "PUT",
        body: JSON.stringify({ group_id: found }),
      }).then(function (data) {
        if (data && data.note && typeof core.replaceNote === "function") {
          core.replaceNote(String(newKey), data.note);
        }
      }).catch(function (err) {
        report(err);
      });
    }
    return true;
  }

  window.GBNotesGroupsSync = {
    create: create,
    rename: rename,
    dissolve: dissolve,
    move: move,
    setSelected: setSelected,
    applyServer: applyServer,
    remapKey: remapKey,
  };
})();
