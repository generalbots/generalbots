"use strict";

/* #4010 — reusable photo albums (model + store).
 *
 * An album is persisted membership only: it stores stable references to the
 * user's Drive paths. Creating, renaming, reopening or removing a member never
 * writes, copies, moves or deletes a source file — the gallery listing is the
 * only Drive call. The store is injectable so the offline regression can use a
 * mock and prove zero source-file writes. Rendering lives in
 * `08_album_panel.js`. */
(function (window) {
  if (window.GBPhotosAlbums) return;

  var STORE_PREFIX = "gb-photos-albums:";
  var SAMPLE_USER_ID = "70000000-0000-0000-0000-000000000010";
  var SAMPLE_ALBUM_ID = "sample-photo-album-v1";
  var injectedStore = null;
  var injectedUser = "";
  var albums = [];
  var activeId = "";
  var loadedScope;
  var undoStack = [];
  var listeners = [];
  var status = { key: "", fallback: "", params: null, error: false };

  function logError(error, where) {
    if (window.gbLogError) window.gbLogError(error, where);
    else if (window.console && console.error) console.error(where, error);
  }

  function userScope() {
    if (injectedUser) return injectedUser;
    if (window.__GB_SESSION__?.is_authenticated && window.__GB_SESSION__.user_id) {
      return String(window.__GB_SESSION__.user_id);
    }
    // The no-security desktop profile serves one local owner.
    return window.productConfig?.no_security === true ? "anonymous" : "";
  }

  function storage() { return injectedStore || window.localStorage; }
  function storageKey() {
    var id = userScope();
    return id ? STORE_PREFIX + id : "";
  }

  function memberOf(ref) {
    if (!ref) return null;
    var id = String(ref.path || ref.id || "");
    if (!id) return null;
    return { id: id, path: String(ref.path || id), name: String(ref.name || id) };
  }

  function normalizeAlbum(album) {
    if (!album || !album.id || !album.name) return null;
    var members = Array.isArray(album.members) ? album.members.map(memberOf).filter(Boolean) : [];
    return {
      id: String(album.id),
      name: String(album.name),
      createdAt: String(album.createdAt || ""),
      updatedAt: String(album.updatedAt || ""),
      members: members,
    };
  }

  function readAll(scope) {
    if (!scope) return [];
    try {
      var raw = storage().getItem(scope);
      if (!raw) return [];
      var parsed = JSON.parse(raw);
      var list = parsed && Array.isArray(parsed.albums) ? parsed.albums : (Array.isArray(parsed) ? parsed : []);
      return list.map(normalizeAlbum).filter(Boolean);
    } catch (error) {
      logError(error, "photos-albums-read");
      return [];
    }
  }

  function writeAll(next) {
    if (!loadedScope || loadedScope !== storageKey()) return false;
    try {
      storage().setItem(loadedScope, JSON.stringify({ albums: next, updatedAt: new Date().toISOString() }));
      return true;
    } catch (error) {
      logError(error, "photos-albums-write");
      return false;
    }
  }

  function setStatus(key, fallback, params, isError) {
    status = { key: key, fallback: fallback, params: params || null, error: !!isError };
    notify();
  }

  function statusInfo() {
    return { key: status.key, fallback: status.fallback, params: status.params, error: status.error };
  }

  function notify() {
    listeners.slice().forEach(function (fn) {
      try { fn(); } catch (error) { logError(error, "photos-albums-listener"); }
    });
  }

  function onChange(fn) {
    if (typeof fn !== "function") return function () {};
    listeners.push(fn);
    return function () {
      listeners = listeners.filter(function (registered) { return registered !== fn; });
    };
  }

  function newId() {
    return "album-" + Date.now().toString(36) + "-" + Math.random().toString(36).slice(2, 8);
  }

  function find(id) {
    return albums.filter(function (album) { return album.id === id; })[0] || null;
  }

  function listAlbums() {
    return albums.map(function (album) {
      return {
        id: album.id, name: album.name, createdAt: album.createdAt,
        updatedAt: album.updatedAt,
        members: album.members.map(function (member) {
          return { id: member.id, path: member.path, name: member.name };
        }),
      };
    });
  }

  function createAlbum(name, refs) {
    var clean = String(name || "").trim();
    if (!clean) {
      setStatus("photos-album-name-required", "Enter a name for the album.", null, true);
      return null;
    }
    var seen = {};
    var members = (Array.isArray(refs) ? refs : []).map(memberOf).filter(function (member) {
      if (!member || seen[member.id]) return false;
      seen[member.id] = true;
      return true;
    });
    if (!members.length) {
      setStatus("photos-selection-empty", "No photos selected.", null, true);
      return null;
    }
    var now = new Date().toISOString();
    var album = { id: newId(), name: clean, createdAt: now, updatedAt: now, members: members };
    var next = [album].concat(albums);
    if (!writeAll(next)) {
      setStatus("photos-album-save-error", "Could not save the album on this device.", null, true);
      return null;
    }
    albums = next;
    setStatus("photos-album-saved", "Album \"{ $name }\" saved with { $count } photos.",
      { name: clean, count: members.length }, false);
    return listAlbums().filter(function (item) { return item.id === album.id; })[0] || null;
  }

  function seedSampleAlbum(refs) {
    if (userScope() !== SAMPLE_USER_ID || !loadedScope || !Array.isArray(refs)) return false;
    if (find(SAMPLE_ALBUM_ID)) return false;
    var members = refs.filter(function (ref) {
      return ref && /^Photos\//.test(String(ref.path || ""));
    }).slice(0, 3).map(memberOf).filter(Boolean);
    if (!members.length) return false;
    var album = {
      id: SAMPLE_ALBUM_ID,
      name: window.gbT ? window.gbT("photos-album-fixture-name", "Sample highlights") : "Sample highlights",
      createdAt: "2026-01-01T00:00:00.000Z",
      updatedAt: "2026-01-01T00:00:00.000Z",
      members: members,
    };
    var next = [album].concat(albums);
    if (!writeAll(next)) {
      setStatus("photos-album-save-error", "Could not save the album on this device.", null, true);
      return false;
    }
    albums = next;
    notify();
    return true;
  }

  function seedFixture(fixture) {
    if (!fixture || !fixture.id || !fixture.name || !Array.isArray(fixture.members) ||
        !loadedScope || find(String(fixture.id))) return false;
    var members = fixture.members.map(memberOf).filter(Boolean);
    if (!members.length) return false;
    var album = {
      id: String(fixture.id),
      name: String(fixture.name).trim(),
      createdAt: String(fixture.createdAt || ""),
      updatedAt: String(fixture.updatedAt || ""),
      members: members,
    };
    var next = [album].concat(albums);
    if (!writeAll(next)) {
      setStatus("photos-album-save-error", "Could not save the album on this device.", null, true);
      return false;
    }
    albums = next;
    notify();
    return true;
  }

  function renameAlbum(id, name) {
    var clean = String(name || "").trim();
    if (!clean) {
      setStatus("photos-album-name-required", "Enter a name for the album.", null, true);
      return false;
    }
    if (!find(id)) {
      setStatus("photos-album-not-found", "This album is no longer available. Refresh the album list and try again.", null, true);
      return false;
    }
    var next = albums.map(function (album) {
      if (album.id !== id) return album;
      return Object.assign({}, album, { name: clean, updatedAt: new Date().toISOString() });
    });
    if (!writeAll(next)) {
      setStatus("photos-album-save-error", "Could not save the album on this device.", null, true);
      return false;
    }
    albums = next;
    setStatus("photos-album-renamed", "Album renamed to \"{ $name }\".", { name: clean }, false);
    return true;
  }

  function removeMember(albumId, memberId) {
    var album = find(albumId);
    if (!album) return false;
    var index = album.members.findIndex(function (member) { return member.id === memberId; });
    if (index === -1) return false;
    var next = albums.map(function (item) {
      if (item.id !== albumId) return item;
      return Object.assign({}, item, {
        members: item.members.filter(function (member) { return member.id !== memberId; }),
        updatedAt: new Date().toISOString(),
      });
    });
    if (!writeAll(next)) {
      setStatus("photos-album-save-error", "Could not save the album on this device.", null, true);
      return false;
    }
    var removed = album.members[index];
    undoStack = [{ albumId: albumId, member: removed, index: index }];
    albums = next;
    setStatus("photos-album-member-removed", "{ $name } removed from \"{ $album }\".",
      { name: removed.name, album: album.name }, false);
    return true;
  }

  function hasUndo(albumId) {
    return !!undoStack.length && (!albumId || undoStack[undoStack.length - 1].albumId === albumId);
  }

  function undo() {
    if (!undoStack.length) return false;
    var record = undoStack[undoStack.length - 1];
    var album = find(record.albumId);
    if (!album) {
      undoStack = [];
      notify();
      return false;
    }
    var next = albums.map(function (item) {
      if (item.id !== record.albumId) return item;
      var members = item.members.slice();
      members.splice(Math.min(record.index, members.length), 0, record.member);
      return Object.assign({}, item, { members: members, updatedAt: new Date().toISOString() });
    });
    if (!writeAll(next)) {
      setStatus("photos-album-save-error", "Could not save the album on this device.", null, true);
      return false;
    }
    undoStack = [];
    albums = next;
    setStatus("photos-album-undone", "{ $name } restored to \"{ $album }\".",
      { name: record.member.name, album: album.name }, false);
    return true;
  }

  function availableIds() {
    var gallery = window.GBPhotos;
    if (!gallery || typeof gallery.images !== "function" ||
        typeof gallery.imagesLoaded !== "function" || !gallery.imagesLoaded()) return null;
    var images = gallery.images();
    var set = new Set();
    images.forEach(function (file) { set.add(String(file.path || file.id || "")); });
    return set;
  }

  function missingMembers(album) {
    var known = availableIds();
    if (!known) return [];
    return album.members.filter(function (member) { return !known.has(member.id); });
  }

  function open(id) {
    activeId = find(id) ? id : "";
    notify();
    return !!activeId;
  }

  function close() {
    activeId = "";
    notify();
  }

  function active() {
    var album = find(activeId);
    return album ? normalizeAlbum(album) : null;
  }

  function load() {
    loadedScope = storageKey();
    albums = readAll(loadedScope);
    activeId = "";
    undoStack = [];
    status = { key: "", fallback: "", params: null, error: false };
    notify();
  }

  function configure(options) {
    if (!options) return;
    if (options.store) injectedStore = options.store;
    if (options.user) injectedUser = String(options.user);
    load();
  }

  function init() {
    if (init.bound) return;
    init.bound = true;
    ["gb:session:ready", "gb:session:cleared"].forEach(function (event) {
      window.addEventListener(event, function () {
        if (loadedScope !== storageKey()) load();
      });
    });
    load();
  }

  window.GBPhotosAlbums = {
    init: init,
    configure: configure,
    createAlbum: createAlbum,
    seedSampleAlbum: seedSampleAlbum,
    seedFixture: seedFixture,
    renameAlbum: renameAlbum,
    removeMember: removeMember,
    hasUndo: hasUndo,
    undo: undo,
    open: open,
    close: close,
    active: active,
    list: listAlbums,
    missing: function (albumId) {
      var album = find(albumId);
      return album ? missingMembers(normalizeAlbum(album)).map(function (member) { return member.id; }) : [];
    },
    onChange: onChange,
    statusInfo: statusInfo,
    storageKey: storageKey,
  };
})(window);
