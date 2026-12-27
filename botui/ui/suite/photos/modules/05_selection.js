"use strict";

/* #4010 — multi-image selection for the Photos gallery.
 *
 * The selection keeps stable, authorized references (`path` is the identity,
 * never the tile DOM or the thumbnail object URL), so a re-render, a page
 * load or a lightbox preview can never lose, duplicate or hide an addition.
 * Duplicate filenames in different folders stay distinct because the path is
 * the key. The wallpaper strip is not part of this list. */
(function (window) {
  if (window.GBPhotosSelection) return;

  var refs = new Map();
  var listeners = [];
  var anchor = "";

  function logError(error, where) {
    if (window.gbLogError) window.gbLogError(error, where);
    else if (window.console && console.error) console.error(where, error);
  }

  function idOf(file) {
    if (!file) return "";
    return String(file.path || file.id || "");
  }

  function refOf(file) {
    var id = idOf(file);
    if (!id) return null;
    return { id: id, path: String(file.path || id), name: String(file.name || id) };
  }

  function emit(kind, ref) {
    var detail = { kind: kind, id: ref ? ref.id : "", ref: ref || null, count: refs.size };
    listeners.slice().forEach(function (fn) {
      try { fn(detail); } catch (error) { logError(error, "photos-selection-listener"); }
    });
    return detail;
  }

  function has(file) {
    var id = typeof file === "string" ? file : idOf(file);
    return !!id && refs.has(id);
  }

  function add(file, opts) {
    var ref = refOf(file);
    if (!ref) return false;
    if (refs.has(ref.id)) {
      anchor = ref.id;
      return false;
    }
    refs.set(ref.id, ref);
    anchor = ref.id;
    if (!opts || !opts.silent) emit("added", ref);
    return true;
  }

  function addAll(files) {
    if (!Array.isArray(files) || !files.length) return 0;
    var added = 0;
    var lastAdded = null;
    files.forEach(function (file) {
      var ref = refOf(file);
      if (!ref || refs.has(ref.id)) return;
      refs.set(ref.id, ref);
      lastAdded = ref;
      added += 1;
    });
    if (added) {
      anchor = lastAdded.id;
      emit("added", lastAdded);
    }
    return added;
  }

  function remove(file) {
    var id = typeof file === "string" ? file : idOf(file);
    if (!id || !refs.has(id)) return false;
    var ref = refs.get(id);
    refs.delete(id);
    anchor = id;
    emit("removed", ref);
    return true;
  }

  function toggle(file) {
    var id = idOf(file);
    if (!id) return false;
    if (refs.has(id)) return remove(file);
    return add(file);
  }

  /* Shift range: selects every reference between the anchor and the target in
   * gallery order. Returns the number of newly selected references. */
  function range(files, target) {
    if (!Array.isArray(files) || !files.length) return 0;
    var targetId = typeof target === "string" ? target : idOf(target);
    var ids = files.map(idOf);
    var to = ids.indexOf(targetId);
    if (to === -1) return 0;
    var from = ids.indexOf(anchor);
    if (from === -1) {
      if (!add(files[to], { silent: true })) return 0;
      emit("added", refOf(files[to]));
      return 1;
    }
    var start = Math.min(from, to);
    var end = Math.max(from, to);
    var added = 0;
    for (var i = start; i <= end; i += 1) {
      if (add(files[i], { silent: true })) added += 1;
    }
    anchor = targetId;
    if (added) emit("added", refOf(files[to]));
    return added;
  }

  function removeAll(files) {
    if (!Array.isArray(files)) return 0;
    var removed = 0;
    files.forEach(function (file) {
      var ref = refOf(file);
      if (!ref || !refs.has(ref.id)) return;
      refs.delete(ref.id);
      removed += 1;
    });
    if (removed) emit("removed", null);
    return removed;
  }

  function clear() {
    if (!refs.size) return false;
    refs.clear();
    anchor = "";
    emit("cleared", null);
    return true;
  }

  function list() {
    return Array.from(refs.values()).map(function (ref) {
      return { id: ref.id, path: ref.path, name: ref.name };
    });
  }

  function ids() { return Array.from(refs.keys()); }

  function size() { return refs.size; }

  /* Drops references that no longer exist in the supplied listing. Used by
   * explicit album recovery actions only — a refresh keeps the selection. */
  function retain(files) {
    if (!Array.isArray(files)) return 0;
    var alive = new Set(files.map(idOf));
    var removed = 0;
    Array.from(refs.keys()).forEach(function (id) {
      if (alive.has(id)) return;
      refs.delete(id);
      removed += 1;
    });
    if (anchor && !alive.has(anchor)) anchor = "";
    if (removed) emit("removed", null);
    return removed;
  }

  function onChange(fn) {
    if (typeof fn !== "function") return function () {};
    listeners.push(fn);
    return function () {
      listeners = listeners.filter(function (registered) { return registered !== fn; });
    };
  }

  window.GBPhotosSelection = {
    add: add,
    addAll: addAll,
    remove: remove,
    removeAll: removeAll,
    toggle: toggle,
    range: range,
    clear: clear,
    has: has,
    list: list,
    ids: ids,
    size: size,
    retain: retain,
    onChange: onChange,
  };
})(window);
