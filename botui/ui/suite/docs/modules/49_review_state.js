"use strict";
(function (window) {
  var NS = (window.DocsReview = window.DocsReview || {});
  var PREFIX = "docs2425:";
  NS.PREFIX = PREFIX;

  function substitute(text, params) {
    var out = String(text == null ? "" : text);
    if (!params || typeof params !== "object") return out;
    Object.keys(params).forEach(function (name) {
      var re = new RegExp("\\{\\s*\\$?" + name + "\\s*\\}", "g");
      out = out.replace(re, String(params[name]));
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
      try { tail = window.crypto.randomUUID().slice(0, 8); } catch (error) { tail = ""; }
    }
    if (!tail) tail = Date.now().toString(36) + Math.random().toString(36).slice(2, 7);
    return (prefix || "id") + "-" + tail;
  }
  NS.uid = uid;

  function article() {
    if (typeof getActiveArticle === "function") {
      var a = getActiveArticle();
      if (a) return a;
    }
    return document.querySelector ? document.querySelector("article[contenteditable]") : null;
  }
  NS.getArticle = article;

  function docId() {
    var a = article();
    if (a && a.dataset && a.dataset.docId) return a.dataset.docId;
    var title = document.getElementById ? document.getElementById("docTitle") : null;
    if (title && title.value) return title.value;
    return "current";
  }
  NS.docId = docId;

  // Server review state exists only for a saved document. `docId()` falls back
  // to the title of an unsaved blank document, which 404s on
  // `GET /api/docs/:id/collab`; only the article's own id may reach the server.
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

  function docKey(name) { return PREFIX + docId() + ":" + name; }
  NS.docKey = docKey;

  function readStore(name, fallback) {
    try {
      var raw = window.localStorage.getItem(docKey(name));
      if (raw == null) return fallback;
      var parsed = JSON.parse(raw);
      return parsed == null ? fallback : parsed;
    } catch (error) { return fallback; }
  }
  NS.readStore = readStore;

  function writeStore(name, value) {
    try {
      window.localStorage.setItem(docKey(name), JSON.stringify(value));
      return true;
    } catch (error) { return false; }
  }
  NS.writeStore = writeStore;

  function defaultState() {
    return {
      changes: [],
      threads: [],
      redlines: [],
      viewMode: "all",
      suggestionMode: false,
      protectMode: false,
      signOff: "pending",
      reviewStartedAt: Date.now(),
      role: "editor",
      currentUser: "You",
      undoStack: []
    };
  }
  NS.defaultState = defaultState;
  NS.state = defaultState();

  NS.VIEW_MODES = ["all", "simple", "none", "original", "final"];
  NS.ROLES = ["owner", "editor", "commenter", "viewer"];
  NS.ME = "You";

  function loadState() {
    var fresh = defaultState();
    var stored = readStore("state", null) || {};
    NS.state = {
      changes: Array.isArray(stored.changes) ? stored.changes : fresh.changes,
      threads: Array.isArray(stored.threads) ? stored.threads : fresh.threads,
      redlines: Array.isArray(stored.redlines) ? stored.redlines : fresh.redlines,
      viewMode: NS.VIEW_MODES.indexOf(stored.viewMode) >= 0 ? stored.viewMode : fresh.viewMode,
      suggestionMode: stored.suggestionMode === true,
      protectMode: stored.protectMode === true,
      signOff: typeof stored.signOff === "string" ? stored.signOff : fresh.signOff,
      reviewStartedAt: typeof stored.reviewStartedAt === "number" ? stored.reviewStartedAt : fresh.reviewStartedAt,
      role: NS.ROLES.indexOf(stored.role) >= 0 ? stored.role : fresh.role,
      currentUser: typeof stored.currentUser === "string" && stored.currentUser
        ? stored.currentUser : fresh.currentUser,
      undoStack: Array.isArray(stored.undoStack) ? stored.undoStack.slice(-20) : []
    };
    return NS.state;
  }
  NS.loadState = loadState;

  function persist() {
    return writeStore("state", NS.state);
  }
  NS.persist = persist;

  // #3209 — the review workflow state the server owns: the status string, its
  // version and who moved it. The rest of this module (changes, threads,
  // redlines) stays a local editing session; the status is what a second
  // machine must see.
  NS.serverStatus = "draft";
  NS.serverVersion = 0;

  function signOffFromStatus(reviewStatus) {
    if (reviewStatus === "changes_requested") return "changes";
    if (reviewStatus === "approved" || reviewStatus === "signed_off") return "approved";
    return "pending";
  }

  function applyServerReview(review) {
    if (!review || typeof review !== "object") return false;
    NS.serverStatus = typeof review.status === "string" ? review.status : "draft";
    NS.serverVersion = typeof review.version === "number" ? review.version : 0;
    NS.state.signOff = signOffFromStatus(NS.serverStatus);
    if (typeof review.reviewer === "string" && review.reviewer) {
      NS.state.currentUser = review.reviewer;
    }
    writeStore("state", NS.state);
    status(tr("docs-collab-synced", "Synced with the server"));
    return true;
  }
  NS.applyServerReview = applyServerReview;

  function postTransition(to, comment) {
    var targetId = serverDocId();
    if (!targetId || !window.DocsCollab) {
      return Promise.resolve(false);
    }
    return window.DocsCollab.postReview(
      targetId, NS.serverStatus, to, NS.serverVersion, comment
    )
      .then(function (data) {
        applyServerReview(data);
        return true;
      })
      .catch(function (error) {
        if (error && typeof error.currentVersion === "number") {
          NS.serverVersion = error.currentVersion;
        }
        // #3210 — a transport failure (no HTTP status) or a gateway error is not
        // a verdict on the decision: keep it queued and replay it on reconnect.
        // A 4xx is the server's real answer and stays a refusal.
        var retryable = !error || !error.status || error.status >= 500;
        if (retryable && window.DocsOffline && window.DocsOffline.enqueue(targetId, to, comment)) {
          // `50_review_model.setSignOff` writes the sign-off optimistically; while
          // the decision is only queued, the panel must show the status the
          // server really has instead of claiming the approval landed.
          NS.state.signOff = signOffFromStatus(NS.serverStatus);
          persist();
          status(tr("docs-review-queued-offline",
            "Review saved offline — it will sync when the connection returns"));
          // "true" keeps `transitionTo`'s chain going, so a two-step decision
          // (in_review, then approved) is queued in order rather than half lost.
          return true;
        }
        status(error && error.status === 400
          ? tr("docs-review-transition-invalid",
              "That review change is not allowed from the current status")
          : tr("docs-collab-sync-failed", "Could not sync with the server"));
        return false;
      });
  }

  // Moves through the allowed-transition table one step at a time: choosing
  // "Approved" on a draft means submit it for review first.
  function transitionTo(to, comment) {
    var chain = [];
    if ((to === "approved" || to === "changes_requested") &&
        (NS.serverStatus === "draft" || NS.serverStatus === "changes_requested")) {
      chain.push("in_review");
    }
    chain.push(to);
    return chain.reduce(function (promise, next) {
      return promise.then(function (ok) {
        if (ok === false) return false;
        return postTransition(next, comment);
      });
    }, Promise.resolve(true));
  }
  NS.transitionTo = transitionTo;

  NS.syncSignOff = function (signOff, comment) {
    var target = signOff === "approved"
      ? "approved"
      : (signOff === "changes" ? "changes_requested" : "");
    if (!target) return Promise.resolve(false);
    return transitionTo(target, comment);
  };

  // #3210 — replays decisions this editor took while offline. Returns
  // `{applied, refused, remaining}`; `message()` in 49b turns it into text.
  function replayOffline(id) {
    var targetId = serverDocId(id);
    if (!targetId || !window.DocsOffline) {
      return Promise.resolve({ applied: 0, refused: 0, remaining: 0, code: "" });
    }
    return window.DocsOffline.replay(targetId).then(function (result) {
      var text = window.DocsOffline.message(result);
      if (text) status(text);
      return result;
    });
  }
  NS.replayOffline = replayOffline;
  NS.pendingOffline = function (id) {
    var targetId = serverDocId(id);
    if (!targetId || !window.DocsOffline) return 0;
    return window.DocsOffline.count(targetId);
  };
  // Escape hatch for an intent the server will never accept (the document was
  // signed off while the reviewer was away). Dropping it is an explicit act,
  // never something the replay does on its own.
  NS.discardOffline = function (id) {
    var targetId = serverDocId(id);
    if (!targetId || !window.DocsOffline) return false;
    return window.DocsOffline.clear(targetId);
  };

  function syncFromServer(id) {
    var targetId = serverDocId(id);
    if (!targetId || !window.DocsCollab) return Promise.resolve(false);
    return window.DocsCollab.getState(targetId)
      .then(function (data) {
        var applied = data && data.review ? applyServerReview(data.review) : false;
        // A reload or reconnect is exactly when a queued decision must be
        // replayed: the panel is about to trust the server's status again.
        if (window.DocsOffline && window.DocsOffline.count(targetId) > 0) {
          replayOffline(targetId);
        }
        return applied;
      })
      .catch(function () {
        return false;
      });
  }
  NS.syncFromServer = syncFromServer;

  function setCurrentUser(name) {
    NS.state.currentUser = name || NS.ME;
    persist();
  }
  NS.setCurrentUser = setCurrentUser;

  function me() { return NS.state.currentUser || NS.ME; }
  NS.me = me;

  function status(message) {
    var host = document.getElementById ? document.getElementById("docs-review-status") : null;
    if (host) { host.textContent = message; }
  }
  NS.status = status;
  NS.statusKey = function (key, fallback, params) { status(tr(key, fallback, params)); };

  function focusMove(keys, current, event) {
    var ev = event || {};
    if (ev.key === "Escape") return { action: "close" };
    if (ev.key !== "Tab" || !keys || !keys.length) return { action: "none" };
    var index = keys.indexOf(current);
    if (index < 0) index = 0;
    var next = ev.shiftKey
      ? (index - 1 + keys.length) % keys.length
      : (index + 1) % keys.length;
    return { action: "focus", index: next, key: keys[next] };
  }
  NS.focusMove = focusMove;
})(window);
