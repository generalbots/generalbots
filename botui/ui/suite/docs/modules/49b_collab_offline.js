"use strict";
(function (window) {
  // #3210 — the offline half of the Docs review workflow.
  //
  // `DocsReview.transitionTo` used to post a review decision once and forget
  // it: a reviewer who lost the connection lost the decision. This module
  // keeps those decisions in `localStorage` and replays them on reconnect
  // through `/api/docs/:id/review/replay`, which rebases the queued intent onto
  // the status the document is in *now* instead of replacing it with a stale
  // `from`/`base_version` pair.
  //
  // What stays local is only the intent (target status + note). The merge
  // policy lives on the server (`botdocs::collab_state::replay`): an intent the
  // current status can no longer reach is refused, the queue keeps it, and the
  // editor says so instead of silently overwriting a peer.
  var NS = (window.DocsOffline = window.DocsOffline || {});
  var PREFIX = "docs2425:";
  var MAX_QUEUE = 20;
  var MAX_COMMENT = 4000;

  function tr(key, fallback) {
    if (typeof window.docsT === "function") return window.docsT(key, fallback);
    if (typeof window.gbT === "function") return window.gbT(key, fallback);
    return fallback || key;
  }

  function store() {
    try { return window.localStorage || null; } catch (error) { return null; }
  }

  function queueKey(docId) {
    return PREFIX + docId + ":offline-review";
  }

  function usable(docId) {
    return typeof docId === "string" && docId.length > 0 && docId !== "current";
  }

  function read(docId) {
    if (!usable(docId)) return [];
    var s = store();
    if (!s) return [];
    var raw = null;
    try { raw = s.getItem(queueKey(docId)); } catch (error) { return []; }
    if (!raw) return [];
    var parsed = null;
    try { parsed = JSON.parse(raw); } catch (error) { return []; }
    if (!Array.isArray(parsed)) return [];
    return parsed.filter(function (item) {
      return item && typeof item.to === "string" && item.to.length > 0;
    }).map(function (item) {
      return {
        to: item.to,
        comment: typeof item.comment === "string" ? item.comment : "",
        queuedAt: typeof item.queuedAt === "number" ? item.queuedAt : 0
      };
    });
  }

  function write(docId, items) {
    if (!usable(docId)) return false;
    var s = store();
    if (!s) return false;
    try {
      if (!items.length) s.removeItem(queueKey(docId));
      else s.setItem(queueKey(docId), JSON.stringify(items));
      return true;
    } catch (error) {
      return false;
    }
  }

  NS.queueKey = queueKey;
  NS.pending = read;
  NS.count = function (docId) { return read(docId).length; };

  // Queues one decision. A repeated target status updates that entry's note
  // instead of stacking duplicates: two "approved" decisions are one intent.
  NS.enqueue = function (docId, to, comment) {
    if (!usable(docId) || typeof to !== "string" || !to) return false;
    var note = comment == null ? "" : String(comment);
    if (note.length > MAX_COMMENT) note = note.slice(0, MAX_COMMENT);
    var items = read(docId);
    var seen = false;
    items.forEach(function (item) {
      if (item.to !== to) return;
      item.comment = note;
      item.queuedAt = Date.now();
      seen = true;
    });
    if (!seen) {
      // A full queue refuses the new decision instead of dropping the oldest
      // one: `enqueue` answering false is what makes the caller show the
      // failure, and intent is never lost behind the user's back.
      if (items.length >= MAX_QUEUE) return false;
      items.push({ to: to, comment: note, queuedAt: Date.now() });
    }
    return write(docId, items);
  };

  NS.clear = function (docId) { return write(docId, []); };

  function online() {
    try { return window.navigator && window.navigator.onLine === false ? false : true; }
    catch (error) { return true; }
  }
  NS.online = online;

  // Removes the first queued decision and folds the server answer into the
  // review panel. `settled` covers both "applied now" and "already true on the
  // server" (a retry of a replay whose response was lost).
  function settle(target, data, result) {
    var items = read(target);
    items.shift();
    write(target, items);
    result.applied += 1;
    result.remaining = items.length;
    if (window.DocsReview && typeof window.DocsReview.applyServerReview === "function") {
      window.DocsReview.applyServerReview(data);
    }
  }

  function step(target, result) {
    var items = read(target);
    if (!items.length) return Promise.resolve(result);
    var head = items[0];
    return window.DocsCollab.replayReview(target, head.to, head.comment).then(function (data) {
      if (data && (data.applied === true || data.code === "already_applied")) {
        settle(target, data, result);
        return step(target, result);
      }
      // Refused by the merge policy (or an unexpected answer): keep the intent
      // queued, stop the chain so the order of decisions is preserved, and let
      // the caller report it. Nothing is written to the document.
      result.refused += 1;
      result.code = data && typeof data.code === "string" ? data.code : "refused";
      result.remaining = read(target).length;
      result.status = data && typeof data.status === "string" ? data.status : "";
      return result;
    }, function () {
      // Transport failure: the queue is intact and the next reconnect retries.
      result.remaining = read(target).length;
      result.code = "offline";
      return result;
    });
  }

  // Replays the queue for one document, oldest decision first.
  NS.replay = function (docId) {
    var target = docId || "";
    var result = { applied: 0, refused: 0, remaining: 0, code: "", status: "" };
    if (!usable(target)) return Promise.resolve(result);
    result.remaining = read(target).length;
    if (!result.remaining) return Promise.resolve(result);
    if (!online()) { result.code = "offline"; return Promise.resolve(result); }
    if (!window.DocsCollab || typeof window.DocsCollab.replayReview !== "function") {
      result.code = "unsupported";
      return Promise.resolve(result);
    }
    return step(target, result);
  };

  // Message for a replay result, so every caller says the same thing.
  NS.message = function (result) {
    if (!result) return "";
    if (result.refused > 0) {
      return tr("docs-review-replay-refused",
        "Your offline review could not be applied: the document moved to another status");
    }
    if (result.applied > 0) return tr("docs-review-replay-applied", "Offline review synced");
    return "";
  };

  // Reconnect trigger. The document id is read at event time: the user may have
  // switched documents while the connection was down.
  if (typeof window.addEventListener === "function") {
    window.addEventListener("online", function () {
      var id = "";
      try {
        id = window.DocsReview && typeof window.DocsReview.docId === "function"
          ? window.DocsReview.docId() : "";
      } catch (error) { id = ""; }
      if (!usable(id)) return;
      NS.replay(id).then(function (result) {
        var text = NS.message(result);
        if (text && window.DocsReview && typeof window.DocsReview.status === "function") {
          window.DocsReview.status(text);
        }
      });
    });
  }
})(typeof window !== "undefined" ? window : globalThis);
