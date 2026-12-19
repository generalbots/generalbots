"use strict";

// #4427 — reply drafts, retry keys and result reconciliation for the ticket
// pane. One logical send keeps its client_request_id across uncertain retries;
// drafts are stored per ticket so switching cases never loses uncommitted text.
(function (window) {
  if (window.GBTicketsReplyState) return;

  var DRAFT_PREFIX = "gb-ticket-reply-draft:";
  var ATTEMPT_PREFIX = "gb-ticket-reply-attempt:";
  var drafts = {};
  var attempts = {};

  function storageGet(prefix, key) {
    try {
      var raw = window.sessionStorage && window.sessionStorage.getItem(prefix + key);
      return raw ? JSON.parse(raw) : null;
    } catch (error) {
      return null;
    }
  }

  function storageSet(prefix, key, value) {
    try {
      if (window.sessionStorage) {
        window.sessionStorage.setItem(prefix + key, JSON.stringify(value));
      }
    } catch (error) {
      /* private mode keeps the in-memory copy for this page */
    }
  }

  function storageRemove(prefix, key) {
    try {
      if (window.sessionStorage) window.sessionStorage.removeItem(prefix + key);
    } catch (error) {
      /* nothing persisted to clear */
    }
  }

  function newRequestId() {
    if (window.crypto && typeof window.crypto.randomUUID === "function") {
      return "reply-" + window.crypto.randomUUID();
    }
    return "reply-" + Date.now().toString(36) + "-" + Math.random().toString(36).slice(2);
  }

  function readDraft(ticketId) {
    if (!ticketId) return null;
    if (Object.prototype.hasOwnProperty.call(drafts, ticketId)) return drafts[ticketId];
    var stored = storageGet(DRAFT_PREFIX, ticketId);
    if (stored && typeof stored === "object" && typeof stored.content === "string") {
      drafts[ticketId] = stored;
      return stored;
    }
    return null;
  }

  function saveDraft(ticketId, content, internal) {
    if (!ticketId) return;
    if (!content) {
      delete drafts[ticketId];
      storageRemove(DRAFT_PREFIX, ticketId);
      return;
    }
    var draft = { content: String(content), internal: internal === true };
    drafts[ticketId] = draft;
    storageSet(DRAFT_PREFIX, ticketId, draft);
  }

  function clearDraftIf(ticketId, sent) {
    var draft = readDraft(ticketId);
    if (!draft) return true;
    if (String(draft.content).trim() !== sent.content ||
        (draft.internal === true) !== (sent.internal === true)) {
      return false;
    }
    delete drafts[ticketId];
    storageRemove(DRAFT_PREFIX, ticketId);
    return true;
  }

  function readAttempt(ticketId) {
    if (!ticketId) return null;
    if (Object.prototype.hasOwnProperty.call(attempts, ticketId)) return attempts[ticketId];
    var stored = storageGet(ATTEMPT_PREFIX, ticketId);
    if (stored && typeof stored === "object" && typeof stored.requestId === "string") {
      attempts[ticketId] = stored;
      return stored;
    }
    return null;
  }

  function beginAttempt(ticketId, sent) {
    var previous = readAttempt(ticketId);
    if (previous && previous.ticketId === ticketId &&
        previous.content === sent.content &&
        (previous.internal === true) === (sent.internal === true)) {
      return previous;
    }
    var attempt = {
      ticketId: ticketId,
      content: sent.content,
      internal: sent.internal === true,
      requestId: newRequestId(),
      uncertain: false
    };
    attempts[ticketId] = attempt;
    storageSet(ATTEMPT_PREFIX, ticketId, attempt);
    return attempt;
  }

  function markUncertain(ticketId, requestId) {
    var attempt = readAttempt(ticketId);
    if (!attempt || attempt.requestId !== requestId) return;
    attempt.uncertain = true;
    attempts[ticketId] = attempt;
    storageSet(ATTEMPT_PREFIX, ticketId, attempt);
  }

  function clearAttempt(ticketId, requestId) {
    var attempt = readAttempt(ticketId);
    if (!attempt || attempt.requestId !== requestId) return;
    delete attempts[ticketId];
    storageRemove(ATTEMPT_PREFIX, ticketId);
  }

  // Before re-submitting an uncertain send, check the recorded comments for
  // this client_request_id. A null result means "not proven either way";
  // re-sending the same key is still safe because the server deduplicates it.
  function findRecordedComment(fetchImpl, ticketId, requestId) {
    if (typeof fetchImpl !== "function") return Promise.resolve(null);
    return fetchImpl("/api/tickets/" + ticketId + "/comments", {
      method: "GET",
      credentials: "same-origin",
      headers: { "Accept": "application/json" }
    }).then(function (response) {
      if (!response || !response.ok) return null;
      return response.json();
    }).then(function (comments) {
      if (!Array.isArray(comments)) return null;
      var match = null;
      comments.forEach(function (comment) {
        if (comment && comment.client_request_id === requestId && !match) match = comment;
      });
      return match;
    }, function () {
      return null;
    });
  }

  window.GBTicketsReplyState = {
    readDraft: readDraft,
    saveDraft: saveDraft,
    clearDraftIf: clearDraftIf,
    beginAttempt: beginAttempt,
    markUncertain: markUncertain,
    clearAttempt: clearAttempt,
    findRecordedComment: findRecordedComment,
    newRequestId: newRequestId
  };
})(window);
