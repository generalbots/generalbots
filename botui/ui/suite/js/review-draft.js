"use strict";
/*
 * #3612 — shared review-queue drafts.
 *
 * Approvals, support, HR, fraud and verification all ask an operator to write
 * something before a consequential action. The words mean different things:
 *
 *   - private  working note, never sent and never shown to the subject;
 *   - decision required reason recorded with the decision;
 *   - outward  message the subject will read.
 *
 * A draft belongs to one case revision. Switching cases keeps each case's own
 * draft, while a changed revision never reuses stale text. Storage is scoped
 * to sessionStorage: it disappears with the tab and is never a shared cache.
 */
(function (window) {
  if (!window || window.GBReviewDraft) return;

  var PREFIX = "gb-review-draft:";

  var AUDIENCES = {
    private: {
      id: "private",
      labelKey: "review-audience-private",
      label: "Private working note",
      hintKey: "review-audience-private-hint",
      hint: "Only you can see this note. It is not part of the decision.",
    },
    decision: {
      id: "decision",
      labelKey: "review-audience-decision",
      label: "Decision reason",
      hintKey: "review-audience-decision-hint",
      hint: "Recorded with the decision and visible in the audit history.",
    },
    outward: {
      id: "outward",
      labelKey: "review-audience-outward",
      label: "Message to the requester",
      hintKey: "review-audience-outward-hint",
      hint: "The person who opened this request will read this message.",
    },
  };

  function T(key, fallback) {
    if (typeof window.gbT === "function") return window.gbT(key, fallback);
    return fallback || key;
  }

  function storage() {
    try {
      return window.sessionStorage || null;
    } catch (error) {
      return null;
    }
  }

  function keyFor(caseId, revision) {
    return PREFIX + String(caseId || "case") + ":" + String(revision == null ? "" : revision);
  }

  function read(caseId, revision) {
    var store = storage();
    if (!store) return null;
    try {
      var raw = store.getItem(keyFor(caseId, revision));
      var parsed = raw ? JSON.parse(raw) : null;
      return parsed && typeof parsed === "object" ? parsed : null;
    } catch (error) {
      return null;
    }
  }

  function write(caseId, revision, value) {
    var store = storage();
    if (!store) return false;
    try {
      if (!value || !String(value.text || "").trim()) {
        store.removeItem(keyFor(caseId, revision));
      } else {
        store.setItem(keyFor(caseId, revision), JSON.stringify(value));
      }
      return true;
    } catch (error) {
      return false;
    }
  }

  function remove(caseId, revision) {
    var store = storage();
    if (!store) return;
    try {
      store.removeItem(keyFor(caseId, revision));
    } catch (error) {
      /* a private-mode store may refuse; the visible draft is still cleared */
    }
  }

  function audiences() {
    return Object.keys(AUDIENCES).map(function (id) { return AUDIENCES[id]; });
  }

  function audience(id) {
    return AUDIENCES[id] || AUDIENCES.private;
  }

  function create(options) {
    var opts = options || {};
    var state = {
      caseId: opts.caseId || "",
      revision: opts.revision == null ? "" : String(opts.revision),
      audience: audience(opts.audience).id,
      text: "",
      savedAt: null,
      locked: false,
    };

    function persist() {
      state.savedAt = new Date().toISOString();
      write(state.caseId, state.revision, {
        audience: state.audience,
        text: state.text,
        revision: state.revision,
        savedAt: state.savedAt,
      });
    }

    function restore() {
      var saved = read(state.caseId, state.revision);
      state.text = saved && typeof saved.text === "string" ? saved.text : "";
      state.audience = saved && AUDIENCES[saved.audience] ? saved.audience : "private";
      state.savedAt = saved ? saved.savedAt || null : null;
      return state.text;
    }

    function setAudience(id) {
      state.audience = audience(id).id;
      persist();
      return AUDIENCES[state.audience];
    }

    function update(text) {
      state.text = String(text == null ? "" : text);
      persist();
      return state.text;
    }

    function clear() {
      state.text = "";
      state.savedAt = null;
      remove(state.caseId, state.revision);
    }

    function switchCase(caseId, revision, accessChanged) {
      if (String(caseId || "") === state.caseId && String(revision) === state.revision) {
        return snapshot();
      }
      if (accessChanged) clear();
      state.caseId = caseId || "";
      state.revision = revision == null ? "" : String(revision);
      state.text = "";
      state.savedAt = null;
      restore();
      return snapshot();
    }

    function reloadRevision(revision, accessChanged) {
      if (String(revision) === state.revision) return snapshot();
      if (accessChanged) clear();
      state.revision = revision == null ? "" : String(revision);
      state.text = "";
      state.savedAt = null;
      restore();
      return snapshot();
    }

    function snapshot() {
      return {
        caseId: state.caseId,
        revision: state.revision,
        audience: state.audience,
        text: state.text,
        savedAt: state.savedAt,
        hasDraft: Boolean(String(state.text || "").trim()),
        isPrivate: state.audience === "private",
        willSend: state.audience === "outward",
        label: T(audience(state.audience).labelKey, audience(state.audience).label),
        hint: T(audience(state.audience).hintKey, audience(state.audience).hint),
      };
    }

    function compare(other) {
      var expected = other && typeof other === "object" ? other : {};
      var revisionChanged = String(expected.revision) !== state.revision;
      var textChanged = String(expected.text || "") !== state.text;
      return {
        revisionChanged: revisionChanged,
        textChanged: textChanged,
        needsReview: revisionChanged || textChanged,
        current: snapshot(),
        other: expected,
      };
    }

    restore();
    return {
      snapshot: snapshot,
      update: update,
      get: function () { return state.text; },
      setAudience: setAudience,
      restore: restore,
      clear: clear,
      switchCase: switchCase,
      reloadRevision: reloadRevision,
      compare: compare,
    };
  }

  window.GBReviewDraft = {
    audiences: audiences,
    audience: audience,
    create: create,
    key: keyFor,
  };
})(typeof window !== "undefined" ? window : undefined);
