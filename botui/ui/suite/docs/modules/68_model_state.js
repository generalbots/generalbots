"use strict";
(function (window) {
  var NS = (window.DocsModel = window.DocsModel || {});
  var PREFIX = "docs2423:";
  NS.PREFIX = PREFIX;
  NS.SCHEMA_VERSION = 1;

  function substitute(text, params) {
    var out = String(text == null ? "" : text);
    if (!params || typeof params !== "object") return out;
    Object.keys(params).forEach(function (name) {
      out = out.replace(new RegExp("\\{\\s*\\$?" + name + "\\s*\\}", "g"), String(params[name]));
    });
    return out;
  }
  NS.substitute = substitute;

  function tr(key, fallback, params) {
    var value = fallback || key;
    if (typeof docsT === "function") value = docsT(key, fallback, params);
    else if (window.gbT) value = window.gbT(key, fallback, params);
    if (value === fallback && params) value = substitute(fallback, params);
    return value;
  }
  NS.tr = tr;

  function esc(value) {
    return String(value == null ? "" : value)
      .replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;").replace(/'/g, "&#39;");
  }
  NS.esc = esc;
  NS.localNote = function () { return tr("docs-collab-synced", "Synced with the server"); };

  function uid(prefix) {
    var tail = "";
    if (window.crypto && typeof window.crypto.randomUUID === "function") {
      try { tail = window.crypto.randomUUID().replace(/-/g, "").slice(0, 12); } catch (error) { tail = ""; }
    }
    if (!tail) tail = Date.now().toString(36) + Math.random().toString(36).slice(2, 8);
    return (prefix || "id") + "-" + tail;
  }
  NS.uid = uid;

  function article() {
    if (typeof getActiveArticle === "function") {
      var found = getActiveArticle();
      if (found) return found;
    }
    return document.querySelector ? document.querySelector("article[contenteditable]") : null;
  }
  NS.getArticle = article;

  function docId() {
    var active = article();
    if (active && active.dataset && active.dataset.docId) return active.dataset.docId;
    var title = document.getElementById ? document.getElementById("docTitle") : null;
    if (title && title.value) return title.value;
    return "current";
  }
  NS.docId = docId;

  // Server state (model/review/permissions) exists only for a document that
  // was saved to Drive. `docId()` falls back to the title for an unsaved blank
  // document, which made the first sync request
  // `GET /api/docs/Untitled%20Document/collab` and 404. Only the article's
  // persisted id may address the server.
  function serverDocId(id) {
    var target = id || "";
    if (!target) {
      var active = article();
      target = (active && active.dataset && active.dataset.docId) || "";
      if (target && typeof docsIsBlankDocUnsaved === "function" &&
          docsIsBlankDocUnsaved(active)) {
        return "";
      }
    }
    if (!target || target === "current") return "";
    return target;
  }
  NS.serverDocId = serverDocId;

  NS.docKey = function (name) { return PREFIX + docId() + ":" + name; };

  function readStore(name, fallback) {
    try {
      var raw = window.localStorage.getItem(NS.docKey(name));
      if (raw == null) return fallback;
      var parsed = JSON.parse(raw);
      return parsed == null ? fallback : parsed;
    } catch (error) { return fallback; }
  }
  NS.readStore = readStore;

  function writeStore(name, value) {
    try {
      window.localStorage.setItem(NS.docKey(name), JSON.stringify(value));
      return true;
    } catch (error) { return false; }
  }
  NS.writeStore = writeStore;

  function defaultState() {
    return {
      doc: null,
      ops: [],
      undo: {},
      redo: {},
      authors: ["You"],
      currentAuthor: "You",
      selection: { blockId: null, offset: 0 }
    };
  }
  NS.defaultState = defaultState;
  NS.state = defaultState();

  function loadState() {
    var stored = readStore("state", null) || {};
    var fresh = defaultState();
    NS.state = {
      doc: stored.doc && typeof stored.doc === "object" ? stored.doc : fresh.doc,
      ops: Array.isArray(stored.ops) ? stored.ops : fresh.ops,
      undo: stored.undo && typeof stored.undo === "object" ? stored.undo : fresh.undo,
      redo: stored.redo && typeof stored.redo === "object" ? stored.redo : fresh.redo,
      authors: Array.isArray(stored.authors) && stored.authors.length ? stored.authors : fresh.authors,
      currentAuthor: typeof stored.currentAuthor === "string" && stored.currentAuthor
        ? stored.currentAuthor : fresh.currentAuthor,
      selection: stored.selection && typeof stored.selection === "object" ? stored.selection : fresh.selection
    };
    return NS.state;
  }
  NS.loadState = loadState;
  // #3209 — localStorage stays a fast first paint, but the server copy is the
  // source of truth: `version` is the version the next write must base on.
  NS.version = 0;
  NS.syncing = false;

  function serverPayload() {
    return {
      doc: NS.state.doc,
      ops: NS.state.ops,
      authors: NS.state.authors,
      currentAuthor: NS.state.currentAuthor
    };
  }
  NS.serverPayload = serverPayload;

  function applyServerModel(payload) {
    if (!payload || typeof payload !== "object") return false;
    if (payload.doc && typeof payload.doc === "object") NS.state.doc = payload.doc;
    if (Array.isArray(payload.ops)) NS.state.ops = payload.ops;
    if (Array.isArray(payload.authors) && payload.authors.length) {
      NS.state.authors = payload.authors;
    }
    if (typeof payload.currentAuthor === "string" && payload.currentAuthor) {
      NS.state.currentAuthor = payload.currentAuthor;
    }
    writeStore("state", NS.state);
    return true;
  }
  NS.applyServerModel = applyServerModel;

  function pushModel(id) {
    var targetId = serverDocId(id);
    if (!targetId || !window.DocsCollab) return Promise.resolve(false);
    NS.syncing = true;
    return window.DocsCollab.putModel(targetId, NS.version, serverPayload())
      .then(function (data) {
        NS.syncing = false;
        NS.version = data && typeof data.version === "number" ? data.version : NS.version + 1;
        NS.status(NS.tr("docs-collab-synced", "Synced with the server"));
        return true;
      })
      .catch(function (error) {
        NS.syncing = false;
        // A stale write is not lost locally: adopt the server version so the
        // next edit is accepted, and report the failure instead of pretending.
        if (error && error.code === "stale_version" &&
            typeof error.currentVersion === "number") {
          NS.version = error.currentVersion;
        }
        NS.status(NS.tr("docs-collab-sync-failed", "Could not sync with the server"));
        return false;
      });
  }
  NS.pushModel = pushModel;

  function syncFromServer(id) {
    var targetId = serverDocId(id);
    if (!targetId || !window.DocsCollab) return Promise.resolve(false);
    return window.DocsCollab.getState(targetId)
      .then(function (data) {
        var model = data && data.model ? data.model : null;
        NS.version = model && typeof model.version === "number" ? model.version : 0;
        if (model && model.model && typeof model.model === "object") {
          applyServerModel(model.model);
          NS.status(NS.tr("docs-collab-synced", "Synced with the server"));
          return true;
        }
        // No server copy yet: publish the local model so an existing browser
        // does not lose its state on the first load after the upgrade.
        return pushModel(targetId);
      })
      .catch(function () {
        NS.status(NS.tr("docs-collab-sync-failed", "Could not sync with the server"));
        return false;
      });
  }
  NS.syncFromServer = syncFromServer;

  var pushTimer = null;
  NS.persist = function () {
    var stored = writeStore("state", NS.state);
    // Offline harnesses (Node vm) have no timers; the local write above is
    // still the contract they rely on.
    if (typeof setTimeout !== "function") return stored;
    if (pushTimer) clearTimeout(pushTimer);
    pushTimer = setTimeout(function () {
      pushTimer = null;
      pushModel(serverDocId());
    }, 800);
    return stored;
  };

  function rememberAuthor(name) {
    var author = name || NS.ME;
    if (NS.state.authors.indexOf(author) < 0) NS.state.authors.push(author);
    if (!NS.state.undo[author]) NS.state.undo[author] = [];
    if (!NS.state.redo[author]) NS.state.redo[author] = [];
    return author;
  }
  NS.ME = "You";
  NS.rememberAuthor = rememberAuthor;
  NS.me = function () { return rememberAuthor(NS.state.currentAuthor); };
  NS.setCurrentAuthor = function (name) { NS.state.currentAuthor = rememberAuthor(name); NS.persist(); };

  NS.status = function (message) {
    var host = document.getElementById ? document.getElementById("docs-model-status") : null;
    if (host) host.textContent = message;
  };
  NS.statusKey = function (key, fallback, params) { NS.status(tr(key, fallback, params)); };

  function focusMove(keys, current, event) {
    var ev = event || {};
    if (ev.key === "Escape") return { action: "close" };
    if (ev.key !== "Tab" || !keys || !keys.length) return { action: "none" };
    var index = keys.indexOf(current);
    if (index < 0) index = 0;
    var next = ev.shiftKey ? (index - 1 + keys.length) % keys.length : (index + 1) % keys.length;
    return { action: "focus", index: next, key: keys[next] };
  }
  NS.focusMove = focusMove;
})(typeof window !== "undefined" ? window : globalThis);
