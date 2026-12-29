"use strict";
/*
 * #3710 — protect the Docs editor from whole-document overwrites.
 *
 * The autosave path sends the whole article. Two editors saving at the same
 * time therefore replace each other's body. This guard keeps the last body and
 * version both sides agreed on, checks the server version before a save and
 * three-way merges independent blocks when another editor moved on. A block
 * both sides changed is never silently chosen: both revisions are kept in the
 * body and listed for recovery.
 *
 * A save now carries the base revision as `expected_version`. The server
 * refuses a stale one with `409 doc_save_version_conflict` naming
 * `current_version`/`current_content`; the guard merges that body and retries
 * from the current version. `previous_version` on a success reply is still
 * inspected, for a server that predates the precondition.
 */
(function (window) {
  var NS = (window.DocsConflictGuard = window.DocsConflictGuard || {});
  NS.VERSION = 1;
  NS.MAX_RETRIES = 2;
  NS.enabled = true;

  var states = Object.create(null);

  function tr(key, fallback) {
    if (typeof window.docsT === "function") return window.docsT(key, fallback);
    if (typeof window.gbT === "function") return window.gbT(key, fallback);
    return fallback || key;
  }
  NS.tr = tr;

  function num(value) {
    // #4833 — a missing or empty revision is unknown, not revision 0. An
    // empty `data-version` on an HTMX document view must fall through to the
    // preflight load instead of sending `expected_version: 0`.
    if (value === null || value === undefined) return null;
    if (typeof value === "string" && !value.trim()) return null;
    var parsed = Number(value);
    return isFinite(parsed) && parsed >= 0 ? parsed : null;
  }

  function state(docId) {
    var key = String(docId || "");
    if (!states[key]) {
      states[key] = {
        baseVersion: null,
        baseContent: "",
        conflicts: [],
        lastMerged: false,
        remoteDirty: false,
        saves: 0,
        merges: 0,
        retries: 0
      };
    }
    return states[key];
  }
  NS.state = state;

  /* A live edit frame, reconnect or explicit reload says the server body may
     have moved. Only then is a full preflight read worth its bytes; the normal
     save relies on the version precondition and the 409 recovery path. */
  NS.markRemote = function (docId) {
    state(docId).remoteDirty = true;
    return true;
  };
  NS.isRemoteDirty = function (docId) { return !!state(docId).remoteDirty; };

  function id(seq) {
    return "cf-" + Date.now().toString(36) + "-" + seq;
  }

  function record(docId, detail) {
    var target = state(docId);
    var conflict = {
      id: id(target.conflicts.length + 1),
      docId: String(docId || ""),
      kind: detail.kind || "overlap",
      base: detail.base || "",
      local: detail.local || "",
      remote: detail.remote || "",
      resolved: false,
      resolution: ""
    };
    target.conflicts.push(conflict);
    return conflict;
  }
  NS.record = record;

  NS.conflicts = function (docId) {
    return state(docId).conflicts.slice();
  };

  NS.pending = function (docId) {
    return state(docId).conflicts.filter(function (item) { return !item.resolved; });
  };

  NS.resolve = function (docId, conflictId, choice) {
    var list = state(docId).conflicts;
    var found = null;
    for (var i = 0; i < list.length; i += 1) {
      if (list[i].id === conflictId) { found = list[i]; break; }
    }
    if (!found) return null;
    if (choice !== "local" && choice !== "remote" && choice !== "both") return null;
    found.resolved = true;
    found.resolution = choice;
    if (choice === "both") {
      return '<div data-gb-conflict="both" data-gb-conflict-id="' + found.id + '">' +
        '<div data-gb-conflict-side="local">' + found.local + "</div>" +
        '<div data-gb-conflict-side="remote">' + found.remote + "</div></div>";
    }
    return choice === "local" ? found.local : found.remote;
  };

  NS.adopt = function (article, doc) {
    if (!article || !doc || !doc.id) return false;
    var docId = String(doc.id);
    if (article.dataset && article.dataset.docId &&
        String(article.dataset.docId) !== docId) return false;
    var target = state(docId);
    target.baseVersion = num(doc.version);
    target.baseContent = String(article.innerHTML == null ? "" : article.innerHTML);
    if (article.dataset) {
      if (target.baseVersion !== null) {
        article.dataset.serverVersion = String(target.baseVersion);
        article.dataset.serverBase = "1";
      } else {
        // #4833 — never inherit a previous document's revision into a view
        // whose load did not carry one.
        delete article.dataset.serverVersion;
        delete article.dataset.serverBase;
      }
    }
    return true;
  };

  /* Merge engine lives in docs-conflict-merge.js. The guard owns the server
     revision and records conflicts; the engine stays pure. */
  function engine() { return window.DocsConflictMerge || null; }
  NS.splitHtml = function (html) {
    var impl = engine();
    return impl ? impl.splitHtml(html) : [String(html == null ? "" : html)];
  };
  NS.diff = function (base, changed) {
    var impl = engine();
    return impl ? impl.diff(base, changed) : null;
  };
  NS.merge = function (baseHtml, localHtml, remoteHtml, docId) {
    var impl = engine();
    if (!impl) return { ok: false, html: localHtml, conflicts: [], merged: false };
    return impl.merge(baseHtml, localHtml, remoteHtml, function (kind, base, local, remote) {
      return record(docId, { kind: kind, base: base, local: local, remote: remote });
    });
  };

  function loadDoc(docId, load) {
    if (typeof load !== "function") return Promise.resolve(null);
    return Promise.resolve(load(docId)).then(function (doc) {
      if (!doc) return null;
      if (doc.doc && typeof doc.doc === "object") doc = doc.doc;
      return doc && typeof doc.content === "string" ? doc : null;
    }).catch(function () { return null; });
  }

  function sanitize(html) {
    if (typeof window.docsSanitizeHtml === "function") return window.docsSanitizeHtml(html);
    if (typeof window.docsSanitizeDocHtml === "function") return window.docsSanitizeDocHtml(html);
    return String(html == null ? "" : html);
  }

  function applyRemote(docId, entry, doc) {
    if (!entry) return doc;
    var target = state(docId);
    entry.baseVersion = num(doc.version);
    entry.baseContent = sanitize(doc.content);
    target.baseVersion = entry.baseVersion;
    target.baseContent = entry.baseContent;
    return doc;
  }

  /* Read-merge-write. Called with the body captured for this flush: a later
     keystroke must never be folded into an earlier request. */
  NS.reconcile = function (docId, entry, localBody, load, options) {
    var target = state(docId);
    if (!entry) entry = target;
    if (entry.baseVersion === undefined || entry.baseVersion === null) {
      entry.baseVersion = target.baseVersion;
    }
    if (!entry.baseContent) entry.baseContent = target.baseContent;
    var preflight = options && options.preflight !== undefined
      ? !!options.preflight
      : (target.remoteDirty || entry.baseVersion === null || entry.baseVersion === undefined);
    if (!preflight) {
      return Promise.resolve({
        body: localBody,
        expectedVersion: entry.baseVersion,
        merged: false,
        conflicts: []
      });
    }
    target.remoteDirty = false;
    target.lastMerged = false;
    return loadDoc(docId, load).then(function (doc) {
      if (!doc) {
        return { body: localBody, expectedVersion: entry.baseVersion, merged: false, conflicts: [] };
      }
      var remoteContent = sanitize(doc.content);
      var remoteVersion = num(doc.version);
      if (remoteVersion === null) {
        return { body: localBody, expectedVersion: entry.baseVersion, merged: false, conflicts: [] };
      }
      if (!entry.baseContent) {
        entry.baseVersion = remoteVersion;
        entry.baseContent = remoteContent;
        target.baseVersion = remoteVersion;
        target.baseContent = remoteContent;
        return { body: localBody, expectedVersion: remoteVersion, merged: false, conflicts: [] };
      }
      if (entry.baseVersion === remoteVersion && remoteContent === entry.baseContent) {
        return { body: localBody, expectedVersion: remoteVersion, merged: false, conflicts: [] };
      }
      var result = NS.merge(entry.baseContent, localBody, remoteContent, docId);
      entry.baseVersion = remoteVersion;
      entry.baseContent = remoteContent;
      target.baseVersion = remoteVersion;
      target.baseContent = remoteContent;
      target.merges += 1;
      // A preflight that simply launders a stale baseline or adopts remote
      // content is not "another editor merged changes" (#4203/#4206). Only a
      // real clean merge of independent edits earns that status.
      target.lastMerged = !!result.merged &&
        (!result.conflicts || result.conflicts.length === 0) &&
        remoteContent !== sanitize(localBody);
      return {
        body: result.html,
        expectedVersion: remoteVersion,
        merged: !!result.merged,
        conflicts: result.conflicts
      };
    });
  };

  /* A real conditional write refused the save. Merge the refused local body
     onto the current server body and retry from the version it named. */
  NS.recover = function (docId, entry, localBody, refusal, load) {
    var target = state(docId);
    var currentVersion = refusal && num(refusal.current_version);
    var currentContent = refusal && typeof refusal.current_content === "string"
      ? refusal.current_content : null;
    function useRemote(doc) {
      var remoteContent = currentContent !== null ? sanitize(currentContent) : sanitize(doc.content);
      var remoteVersion = currentVersion !== null ? currentVersion : num(doc.version);
      var base = entry && entry.baseContent ? entry.baseContent : remoteContent;
      var result = NS.merge(base, localBody, remoteContent, docId);
      if (entry) {
        entry.baseVersion = remoteVersion;
        entry.baseContent = remoteContent;
      }
      target.baseVersion = remoteVersion;
      target.baseContent = remoteContent;
      target.retries += 1;
      target.merges += 1;
      target.lastMerged = !!result.merged &&
        (!result.conflicts || result.conflicts.length === 0) &&
        remoteContent !== sanitize(localBody);
      return {
        body: result.html,
        expectedVersion: remoteVersion,
        merged: true,
        conflicts: result.conflicts
      };
    }
    if (currentContent !== null) return Promise.resolve(useRemote({}));
    return loadDoc(docId, load).then(function (doc) {
      if (!doc) {
        return { body: localBody, expectedVersion: entry ? entry.baseVersion : null, merged: false, conflicts: [] };
      }
      return useRemote(doc);
    });
  };

  NS.accept = function (docId, entry, saved, body) {
    var target = state(docId);
    var version = saved && num(saved.new_version);
    if (version === null && entry && entry.baseVersion !== null) version = num(entry.baseVersion) + 1;
    if (entry) {
      entry.baseVersion = version;
      entry.baseContent = body;
    }
    target.baseVersion = version;
    target.baseContent = body;
    target.saves += 1;
    // The accepted write is the current server revision, so any earlier
    // "merged" hint no longer describes the save status (#4203/#4206).
    target.lastMerged = false;
    return version;
  };

  /* The reply names the version it replaced. Without a conditional write this
     is the only proof the server accepted this edit on top of our base. */
  NS.observe = function (docId, expectedVersion, saved) {
    var actual = saved && num(saved.previous_version);
    var expected = num(expectedVersion);
    if (actual === null || expected === null || actual === expected) {
      return { mismatch: false, expected: expected, actual: actual };
    }
    var target = state(docId);
    var conflict = record(docId, {
      kind: "overwritten",
      base: String(expected),
      local: "",
      remote: String(actual)
    });
    target.lastMerged = false;
    return { mismatch: true, expected: expected, actual: actual, conflict: conflict };
  };

  NS.status = function (docId) {
    var target = state(docId);
    if (NS.pending(docId).length) return tr("docs-save-conflict", "Conflict — both versions kept; review the document");
    if (target.lastMerged) return tr("docs-save-merged", "Merged changes from another editor");
    return "";
  };

  /* #4127 — a write that lands on the current revision settles the replaced-
     revision conflicts recorded before it ("another editor saved first"): the
     body just accepted is the current result, so the footer must stop
     reporting a conflict the save already resolved. Merge overlaps keep their
     review hint — both revisions stay embedded in the saved body. */
  NS.settle = function (docId) {
    var target = state(docId);
    var settled = 0;
    for (var i = 0; i < target.conflicts.length; i += 1) {
      if (target.conflicts[i].resolved) continue;
      if (target.conflicts[i].kind !== "overwritten") continue;
      target.conflicts[i].resolved = true;
      target.conflicts[i].resolution = "local";
      settled += 1;
    }
    if (settled > 0) target.lastMerged = false;
    return settled;
  };

  NS.reset = function (docId) { delete states[String(docId || "")]; };
})(typeof window !== "undefined" ? window : globalThis);
