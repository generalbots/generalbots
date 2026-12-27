"use strict";
if (window.GBAppLifecycle) GBAppLifecycle.begin("approvals");

window.GBApprovals = (function () {
  var STRINGS = {
    "approvals-title": "Approvals & e-signature",
    "approvals-subtitle": "Route, approve, sign and publish documents with a signed trail.",
    "approvals-refresh": "Refresh",
    "approvals-sla-sweep": "Run SLA sweep",
    "approvals-section-create": "New approval",
    "approvals-section-list": "Pending approvals",
    "approvals-section-detail": "Selected approval",
    "approvals-section-trail": "Signed decision trail",
    "approvals-field-doc-id": "Document ID",
    "approvals-field-title": "Title",
    "approvals-field-class": "Document class",
    "approvals-field-owner": "Owner",
    "approvals-field-content": "Content (hashed for version binding)",
    "approvals-field-reviewers": "Parallel reviewers (comma separated)",
    "approvals-field-cfo": "Sequential approver",
    "approvals-field-signer": "Signer",
    "approvals-field-sla": "Step SLA (seconds)",
    "approvals-field-actor": "Actor",
    "approvals-field-reason": "Reason (required to reject)",
    "approvals-field-comment": "Comment",
    "approvals-field-version-hash": "Expected version hash",
    "approvals-action-create": "Create and route",
    "approvals-action-view": "View",
    "approvals-action-approve": "Approve",
    "approvals-action-reject": "Reject",
    "approvals-action-request-changes": "Request changes",
    "approvals-action-sign": "Sign",
    "approvals-action-publish": "Publish to records",
    "approvals-action-simulate-breach": "Simulate SLA breach",
    "approvals-action-edit-content": "Edit content (invalidate)",
    "approvals-action-verify": "Verify trail",
    "approvals-col-doc": "Document",
    "approvals-col-status": "Status",
    "approvals-col-step": "Step",
    "approvals-col-version": "Version",
    "approvals-col-actions": "Actions",
    "approvals-status-draft": "Draft",
    "approvals-status-in-review": "In review",
    "approvals-status-approved": "Approved",
    "approvals-status-awaiting-signature": "Awaiting signature",
    "approvals-status-signed": "Signed",
    "approvals-status-published": "Published",
    "approvals-status-invalidated": "Invalidated",
    "approvals-empty-list": "No approvals yet.",
    "approvals-empty-trail": "No decisions recorded yet.",
    "approvals-no-selection": "Select an approval to see its trail.",
    "approvals-status-created": "Approval created and routed.",
    "approvals-status-routed": "Routing with {count} steps started.",
    "approvals-status-decision-ok": "Decision recorded and signed.",
    "approvals-status-decision-error": "Decision failed: {error}",
    "approvals-status-denied": "Not authorized: {error}. The approval is still pending — nothing was changed.",
    "approvals-msg-signed": "Signature recorded.",
    "approvals-msg-published": "Published: {entry}",
    "approvals-msg-invalidated": "Content changed — approval invalidated.",
    "approvals-error-required": "Required fields are missing.",
    "approvals-step-reviewers": "Parallel reviewers",
    "approvals-step-approver": "Authorized approver",
    "approvals-step-signature": "Electronic signature",
    "approvals-status-verified": "Decision trail verified: {value}",
    "approvals-decision-approve": "approved",
    "approvals-decision-reject": "rejected",
    "approvals-decision-request-changes": "requested changes",
    "approvals-sla-reminder": "Reminder",
    "approvals-sla-escalation": "Escalation",
    "approvals-label-version": "Version hash",
    "approvals-label-signature": "Signature",
    "approvals-label-signed-hash": "Signed hash",
    "approvals-label-records": "Records entry",
    "approvals-label-step": "Current step",
    "approvals-label-due": "Due",
    "approvals-due-overdue": "Overdue",
    "approvals-due-today": "Due today",
    "approvals-due-week": "Due this week",
    "approvals-due-later": "Due later",
    "approvals-due-none": "No due date",
    "approvals-revision-loading": "Comparing the document revision…",
    "approvals-revision-no-document": "This request has no document reference to compare.",
    "approvals-revision-no-selection": "Select an approval to compare its document revision.",
    "approvals-revision-denied": "Not authorized to read this document revision.",
    "approvals-revision-unavailable": "The document revision could not be read. Approval stays available, but compare it first.",
    "approvals-revision-match": "Revision matches",
    "approvals-revision-mismatch": "Revision changed",
    "approvals-revision-current": "Current",
    "approvals-revision-blocked": "The document changed after this route was created. Approve, request changes and sign stay blocked; request a fresh comparison.",
    "approvals-revision-first": "First comparison for this session. The next external change is shown here.",
    "approvals-revision-diff": "Changes since your last comparison",
    "approvals-revision-refresh": "Refresh comparison",
    "approvals-revision-reviewed": "Update comparison baseline",
    "approvals-revision-marked": "Comparison baseline updated to the revision you just reviewed.",
    "approvals-revision-fetched": "Compared {time}",
    "approvals-stale-blocked": "The document revision changed. Compare the fresh revision before approving, signing or publishing.",
    "approvals-chat-question": "Summarize changes and outstanding conditions.",
    "approvals-chat-context": "Approval {title} ({id}), document {doc}, revision {revision}, status {status}. Authority to sign or decide stays in the app.",
    "approvals-impact": "Approve advances the route; Request changes returns it to the owner; Delegate reassigns the current step. Every decision is signed.",
    "approvals-route-title": "Approval route",
    "approvals-route-empty": "This approval has no route yet.",
    "approvals-review-title": "Private review workspace",
    "approvals-review-subtitle": "Keep your unfinished reasoning separate from the decision reason and the outward message. A private note is never sent to anyone.",
    "approvals-review-audience-private": "Private note · only you",
    "approvals-review-note-label": "Private working note",
    "approvals-review-note-placeholder": "Open questions, checks still to do, your reasoning…",
    "approvals-review-save": "Save private note",
    "approvals-review-saving": "Saving private note…",
    "approvals-review-saved": "Private note saved for this case. No decision has been recorded.",
    "approvals-review-unsaved": "Private note not saved. Leaving this page discards it.",
    "approvals-review-discard": "Discard private note",
    "approvals-review-discard-confirm": "Discard the private note? The case and its trail are not changed.",
    "approvals-review-discarded": "Private note discarded. No decision has been recorded.",
    "approvals-review-loading": "Loading the private review point…",
    "approvals-review-unavailable": "The private review point could not be loaded.",
    "approvals-review-denied": "You no longer have access to this case. Private material was cleared.",
    "approvals-review-requires": "Another reviewer acted or the case changed. Your note is preserved. Review the current revision before deciding.",
    "approvals-review-acknowledge": "I reviewed the current revision",
    "approvals-review-acknowledged": "Review acknowledged for the current revision. You may decide now.",
    "approvals-review-ack-failed": "The case moved again before your review was acknowledged. Load the comparison again.",
    "approvals-review-revision-changed": "The case revision changed since your note.",
    "approvals-review-revision-same": "The case revision matches your note.",
    "approvals-review-note-revision": "Note saved at revision",
    "approvals-review-current-revision": "Current revision",
    "approvals-review-decision-count": "{count} signed decision(s)",
    "approvals-review-new-activity": "New decisions since your last review",
    "approvals-review-no-new-activity": "No other reviewer has acted since your last review.",
    "approvals-review-saved-only": "Saved only — no decision recorded",
    "approvals-review-accepted": "Decision accepted and signed",
    "approvals-review-not-recorded": "No decision recorded by you on this case.",
    "approvals-review-permitted": "Permitted actions",
    "approvals-review-permitted-none": "No consequential action is available to you on this case.",
    "approvals-review-private-help": "Stored for your account and this case only. It is not part of the decision or the signed trail.",
    "approvals-review-decision-help": "Required to reject or request changes. Recorded with your signed decision and shown to the requester and auditors.",
    "approvals-review-outward-help": "Recorded with the decision. Anyone allowed to read the approval trail can read it.",
    "approvals-review-audience-decision": "Decision reason · signed trail",
    "approvals-review-audience-outward": "Outward message · requester and route",
    "approvals-review-private-note": "Private note",
    "approvals-review-decision-reason": "Decision reason",
    "approvals-review-outward-message": "Outward message",
    "approvals-review-lock-expired": "The review lock expired before the server answered. Reload the case and review the current revision before deciding again.",
    "approvals-fixture-load": "Load sample data",
    "approvals-fixture-ready": "Sample approvals are ready.",
    "approvals-fixture-forbidden": "Administrator access is required to load the sample fixture.",
    "approvals-fixture-failed": "Could not load the sample fixture: {error}",
    "approvals-field-delegate-to": "Delegate to (user ID)",
    "approvals-action-delegate": "Delegate",
    "approvals-delegate-done": "Delegated to {to} · {status}",
    "approvals-error-route": "Add at least one reviewer, approver or signer before routing."
  };

  function t(key, fallback) {
    var text = STRINGS[key] || fallback || key;
    return typeof window.gbT === "function" ? window.gbT(key, text) : text;
  }

  function applyI18n(root) {
    var scope = root || document;
    scope.querySelectorAll("[data-i18n]").forEach(function (el) {
      el.textContent = t(el.getAttribute("data-i18n"));
    });
    scope.querySelectorAll("[data-i18n-placeholder]").forEach(function (el) {
      el.setAttribute("placeholder", t(el.getAttribute("data-i18n-placeholder")));
    });
  }

  function esc(value) {
    var node = document.createElement("div");
    node.textContent = value === null || value === undefined ? "" : String(value);
    return node.innerHTML;
  }

  function format(key, params) {
    var text = t(key);
    Object.keys(params || {}).forEach(function (name) {
      text = text.split("{" + name + "}").join(String(params[name]));
    });
    return text;
  }

  var SELECTION_KEY = "gb:appr:selection";

  function rememberSelection(id) {
    try {
      if (id) window.sessionStorage.setItem(SELECTION_KEY, String(id));
      else window.sessionStorage.removeItem(SELECTION_KEY);
    } catch (error) {
      console.warn("Approvals: selection could not be remembered", error);
    }
  }

  function recallSelection() {
    try {
      return window.sessionStorage.getItem(SELECTION_KEY) || null;
    } catch (error) {
      console.warn("Approvals: selection could not be restored", error);
      return null;
    }
  }

  function forgetSelection() {
    try {
      window.sessionStorage.removeItem(SELECTION_KEY);
    } catch (error) {
      console.warn("Approvals: selection could not be cleared", error);
    }
  }

  var state = { records: [], selectedId: recallSelection(), record: null, listState: "loading",
    navigationPending: false };

  // #3976 — View and Refresh share one navigation generation. A late detail
  // response from an earlier click must not take selection, focus, the
  // remembered ID or the child loads back to the case the reviewer left.
  var navigation = {
    turn: 0,
    begin: function () {
      navigation.turn += 1;
      state.navigationPending = true;
      return navigation.turn;
    },
    isCurrent: function (turn) { return turn === navigation.turn; },
    settle: function (turn) {
      if (turn !== navigation.turn) return false;
      state.navigationPending = false;
      return true;
    }
  };

  function setStatus(message, isError) {
    var el = document.getElementById("apprStatus");
    if (!el) return;
    el.textContent = message;
    el.className = "gb-appr-status" + (isError ? " gb-appr-error" : "");
  }

  var STATUS_KEYS = {
    draft: "approvals-status-draft",
    in_review: "approvals-status-in-review",
    awaiting_signature: "approvals-status-awaiting-signature",
    approved: "approvals-status-approved",
    signed: "approvals-status-signed",
    published: "approvals-status-published",
    invalidated: "approvals-status-invalidated"
  };

  function statusLabel(status) {
    var key = STATUS_KEYS[status];
    return key ? t(key) : String(status);
  }

  return {
    t: t,
    applyI18n: applyI18n,
    esc: esc,
    format: format,
    state: state,
    navigation: navigation,
    setStatus: setStatus,
    statusLabel: statusLabel,
    rememberSelection: rememberSelection,
    recallSelection: recallSelection,
    forgetSelection: forgetSelection
  };
})();
