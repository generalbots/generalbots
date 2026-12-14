"use strict";
/*
 * #3612 — shared review-queue distinction.
 *
 * A review point contains three different kinds of text. They must never be
 * rendered as if they were the same thing:
 *
 *   private  — the reviewer's unfinished working note; only that reviewer can
 *              read it, and it is never part of a decision or a trail;
 *   decision — the reason bound to a consequential decision and signed in the
 *              trail (required for reject/request changes);
 *   outward  — a message recorded with the decision for the requester and
 *              anyone allowed to read the trail.
 *
 * Apps that review evidence before acting load this file and render the
 * audience next to each field. The labels live in `ui-review-queue.ftl` in
 * every locale so the distinction stays consistent across approvals, support,
 * HR, fraud and verification.
 */
(function () {
  var AUDIENCES = {
    private: {
      labelKey: "review-audience-private",
      labelFallback: "Private note",
      scopeKey: "review-audience-private-scope",
      scopeFallback: "Only you"
    },
    decision: {
      labelKey: "review-audience-decision",
      labelFallback: "Decision reason",
      scopeKey: "review-audience-decision-scope",
      scopeFallback: "Signed trail"
    },
    outward: {
      labelKey: "review-audience-outward",
      labelFallback: "Outward message",
      scopeKey: "review-audience-outward-scope",
      scopeFallback: "Requester and route"
    }
  };

  function t(key, fallback) {
    if (typeof window.gbT === "function") return window.gbT(key, fallback);
    return fallback;
  }

  function audience(kind) {
    return AUDIENCES[kind] || AUDIENCES.private;
  }

  function audienceText(kind) {
    var entry = audience(kind);
    return t(entry.labelKey, entry.labelFallback) + " · " +
      t(entry.scopeKey, entry.scopeFallback);
  }

  function audienceBadge(kind) {
    var entry = audience(kind);
    var badge = document.createElement("span");
    badge.className = "gb-review-audience gb-review-audience-" + kind;
    badge.setAttribute("data-audience", kind);
    badge.textContent = audienceText(kind);
    badge.title = t("review-audience-" + kind + "-help",
      entry.labelFallback + " (" + entry.scopeFallback + ")");
    return badge;
  }

  function actionLabel(action) {
    var labels = {
      save_note: ["review-action-save-note", "Save note"],
      acknowledge: ["review-action-acknowledge", "Acknowledge revision"],
      approve: ["review-action-approve", "Approve"],
      reject: ["review-action-reject", "Reject"],
      request_changes: ["review-action-request-changes", "Request changes"],
      sign: ["review-action-sign", "Sign"],
      publish: ["review-action-publish", "Publish"],
      verify: ["review-action-verify", "Verify trail"]
    };
    var entry = labels[action];
    return entry ? t(entry[0], entry[1]) : String(action);
  }

  function format(key, fallback, params) {
    var text = t(key, fallback);
    Object.keys(params || {}).forEach(function (name) {
      text = text.split("{" + name + "}").join(String(params[name]));
    });
    return text;
  }

  window.GBReviewQueue = {
    AUDIENCES: AUDIENCES,
    audience: audience,
    audienceText: audienceText,
    audienceBadge: audienceBadge,
    actionLabel: actionLabel,
    format: format
  };
})();