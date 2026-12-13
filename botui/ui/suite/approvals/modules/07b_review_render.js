"use strict";
/* #3612 — rendering for the private review workspace (kept under 450 lines). */
(function () {
  var A = window.GBApprovals;
  if (!A) return;
  var t = A.t;
  var esc = A.esc;

  function el(id) {
    return document.getElementById(id);
  }

  function state() {
    return A.review.state;
  }

  function decisionLabel(kind) {
    var keys = {
      approve: ["approvals-decision-approve", "approved"],
      reject: ["approvals-decision-reject", "rejected"],
      request_changes: ["approvals-decision-request-changes", "requested changes"]
    };
    var entry = keys[kind] || [null, String(kind)];
    return entry[0] ? t(entry[0]) : entry[1];
  }

  function decisionRows(decisions) {
    return (decisions || []).map(function (decision) {
      var at = String(decision.decided_at || "").replace("T", " ").slice(0, 19);
      return '<li class="gb-appr-review-decision">' +
        '<div><strong>' + esc(decision.actor) + '</strong> ' +
        esc(decisionLabel(decision.decision)) + ' · ' + esc(decision.step_id) +
        (at ? ' · ' + esc(at) : '') + '</div>' +
        (decision.comment ? '<div><span class="gb-appr-trail-label">' +
          esc(t("approvals-review-outward-message", "Outward message")) + '</span> ' +
          esc(decision.comment) + '</div>' : '') +
        (decision.reason ? '<div><span class="gb-appr-trail-label">' +
          esc(t("approvals-review-decision-reason", "Decision reason")) + '</span> ' +
          esc(decision.reason) + '</div>' : '') +
        '</li>';
    }).join("");
  }

  function permitted(view) {
    var actions = view && Array.isArray(view.permitted_actions) ? view.permitted_actions : [];
    if (!actions.length) {
      return '<p class="gb-appr-empty">' + esc(t("approvals-review-permitted-none",
        "No consequential action is available to you on this case.")) + '</p>';
    }
    return '<ul class="gb-appr-review-permitted">' + actions.map(function (action) {
      var label = window.GBReviewQueue
        ? window.GBReviewQueue.actionLabel(action)
        : action;
      return '<li>' + esc(label) + '</li>';
    }).join('') + '</ul>';
  }

  function compareBlock(view) {
    var compare = view.comparison || {};
    if (!view.private_note && !compare.other_reviewer_acted) return "";
    var html = '<div class="gb-appr-review-compare">';
    html += '<p class="gb-appr-rev-diff-label">' + esc(t("approvals-review-note-revision",
      "Note saved at revision")) + ': <span class="gb-appr-mono">' +
      esc(compare.note_revision ? String(compare.note_revision).slice(0, 12) : "—") +
      '</span> · ' + esc(t("approvals-review-current-revision", "Current revision")) +
      ': <span class="gb-appr-mono">' +
      esc(String(compare.current_revision || "").slice(0, 12)) + '</span></p>';
    html += '<p class="' + (compare.revision_changed ? "gb-appr-rev-warning" : "gb-appr-empty") + '">' +
      esc(compare.revision_changed
        ? t("approvals-review-revision-changed", "The case revision changed since your note.")
        : t("approvals-review-revision-same", "The case revision matches your note.")) + '</p>';
    if (compare.other_reviewer_acted) {
      html += '<p class="gb-appr-rev-diff-label">' + esc(t("approvals-review-new-activity",
        "New decisions since your last review")) + '</p>';
      html += '<ul class="gb-appr-review-decisions">' +
        decisionRows(compare.new_decisions) + '</ul>';
    } else if (view.private_note) {
      html += '<p class="gb-appr-empty">' + esc(t("approvals-review-no-new-activity",
        "No other reviewer has acted since your last review.")) + '</p>';
    }
    html += '</div>';
    return html;
  }

  function render() {
    var current = state();
    var host = el("apprReviewContext");
    var audienceHost = el("apprNoteAudience");
    if (audienceHost && window.GBReviewQueue && !audienceHost.firstChild) {
      audienceHost.appendChild(window.GBReviewQueue.audienceBadge("private"));
      var help = document.createElement("p");
      help.className = "gb-appr-audience-help";
      help.textContent = t("approvals-review-private-help",
        "Stored for your account and this case only. It is not part of the decision or the signed trail.");
      audienceHost.appendChild(help);
    }
    if (!host) return;
    if (current.loading) {
      host.innerHTML = '<p class="gb-appr-empty">' + esc(t("approvals-review-loading",
        "Loading the private review point…")) + '</p>';
    } else if (current.error && !current.denied) {
      host.innerHTML = '<p class="gb-appr-empty gb-appr-error">' + esc(current.error) + '</p>';
    } else if (!current.loaded) {
      host.innerHTML = '<p class="gb-appr-empty">' + esc(t("approvals-no-selection",
        "Select an approval to see its trail.")) + '</p>';
    } else {
      var view = current.view;
      var accepted = view.your_decision;
      var mode = accepted
        ? '<span class="gb-appr-review-mode accepted">' +
          esc(t("approvals-review-accepted", "Decision accepted and signed")) + '</span>'
        : '<span class="gb-appr-review-mode saved">' +
          esc(t("approvals-review-saved-only", "Saved only — no decision recorded")) + '</span>';
      var html = '<div class="gb-appr-review-head">' + mode +
        '<span class="gb-appr-rev-chip hash">' + esc(t("approvals-review-current-revision",
          "Current revision")) + ': ' + esc(String(view.current_revision || "").slice(0, 12)) + '</span>' +
        '<span class="gb-appr-rev-chip hash">' + esc(A.format("approvals-review-decision-count",
          { count: view.current_decision_count || 0 })) + '</span>' +
        '</div>';
      if (accepted) {
        html += '<p class="gb-appr-empty">' + esc(t("approvals-review-accepted",
          "Decision accepted and signed")) + ' · ' + esc(decisionLabel(accepted.decision)) + '</p>';
      }
      if (view.requires_review) {
        html += '<p class="gb-appr-rev-warning" role="alert">' + esc(t("approvals-review-requires",
          "Another reviewer acted or the case changed. Your note is preserved. Review the current revision before deciding.")) + '</p>' +
          '<div class="gb-appr-review-buttons"><button type="button" class="gb-appr-btn" data-review-action="acknowledge">' +
          esc(t("approvals-review-acknowledge", "I reviewed the current revision")) + '</button></div>';
      }
      html += compareBlock(view);
      html += '<p class="gb-appr-rev-diff-label">' + esc(t("approvals-review-permitted",
        "Permitted actions")) + '</p>' + permitted(view);
      host.innerHTML = html;
    }
    var form = el("apprReviewForm");
    var immutable = current.view && (current.view.status === "published" || current.view.status === "invalidated");
    if (form) {
      form.querySelectorAll("input, textarea, button").forEach(function (control) {
        control.disabled = !current.loaded || immutable || current.denied;
      });
    }
    if (current.dirty && el("apprNote")) {
      A.review.setNoteStatus(t("approvals-review-unsaved",
        "Private note not saved. Leaving this page discards it."), true);
    }
  }

  A.reviewRender = { render: render };
})();