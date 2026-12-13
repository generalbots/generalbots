"use strict";
/*
 * #3612 — private review workspace for the approvals queue.
 *
 * The note in this panel is private working text. It is stored on the server
 * under the caller's own key, restored after a session refresh for the same
 * case, and never copied into a decision reason or an outward message. When a
 * peer acts, the note is preserved and the panel shows what changed; the
 * reviewer must acknowledge the current revision before deciding.
 */
(function () {
  var A = window.GBApprovals;
  if (!A) return;
  var t = A.t;
  var esc = A.esc;

  var state = {
    caseId: "",
    token: 0,
    loaded: false,
    loading: false,
    saving: false,
    dirty: false,
    error: "",
    denied: false,
    view: null,
    discardArmed: false,
    saveTimer: null
  };

  function el(id) {
    return document.getElementById(id);
  }

  function review() {
    return state.view;
  }

  function setNoteStatus(message, isError) {
    var host = el("apprNoteStatus");
    if (!host) return;
    host.textContent = message || "";
    host.className = "gb-appr-note-status" + (isError ? " gb-appr-error" : "");
  }

  function setNote(text, force) {
    var area = el("apprNote");
    if (!area) return;
    if (force || !state.dirty) {
      area.value = text || "";
      state.dirty = false;
    }
  }

  function reset(caseId) {
    state.caseId = caseId || "";
    state.token += 1;
    state.loaded = false;
    state.loading = Boolean(caseId);
    state.saving = false;
    state.dirty = false;
    state.error = "";
    state.denied = false;
    state.view = null;
    state.discardArmed = false;
    state.saveTimer = null;
    setNote("", true);
    setNoteStatus("", false);
    render();
  }

  function clearPrivate(reason) {
    state.view = null;
    state.loaded = false;
    state.loading = false;
    state.error = reason || "";
    state.denied = true;
    setNote("", true);
    render();
    setNoteStatus(state.error, true);
  }

  function draftValues() {
    var ids = ["apprActor", "apprReason", "apprComment", "apprHash"];
    var values = {};
    ids.forEach(function (id) { values[id] = el(id) ? el(id).value : ""; });
    return values;
  }

  function restoreDraft(values) {
    Object.keys(values || {}).forEach(function (id) {
      if (el(id)) el(id).value = values[id];
    });
  }

  function refreshActions() {
    if (!A.render || typeof A.render.renderActions !== "function") return;
    var values = draftValues();
    A.render.renderActions(A.state.record);
    restoreDraft(values);
  }

  function apply(payload, preserveText) {
    var view = payload && payload.review ? payload.review : payload;
    if (!view || !view.approval_id) return null;
    if (state.caseId && view.approval_id !== state.caseId) return null;
    state.view = view;
    state.loaded = true;
    state.loading = false;
    state.error = "";
    state.denied = false;
    if (!preserveText && !state.dirty) {
      setNote(view.private_note ? view.private_note.text : "", true);
    }
    render();
    refreshActions();
    return view;
  }

  function load(record, options) {
    if (!record || !record.id) {
      reset("");
      return Promise.resolve(null);
    }
    if (state.caseId !== record.id) reset(record.id);
    var token = ++state.token;
    state.loading = true;
    state.error = "";
    state.denied = false;
    render();
    return A.api.getReview(record.id).then(function (payload) {
      if (token !== state.token || A.state.selectedId !== record.id) return null;
      var view = apply(payload);
      if (!view) return null;
      var compare = view.comparison || {};
      if (view.requires_review && !compare.other_reviewer_acted && !compare.revision_changed) {
        return acknowledge({ silent: true });
      }
      if (compare.other_reviewer_acted) {
        setNoteStatus(t("approvals-review-requires",
          "Another reviewer acted. Your note is preserved. Review the current revision before deciding."), true);
      } else if (compare.revision_changed) {
        setNoteStatus(t("approvals-review-revision-changed",
          "The case revision changed since your note."), true);
      } else if (options && options.restored) {
        setNoteStatus(t("approvals-review-saved",
          "Private note saved for this case. No decision has been recorded."), false);
      }
      return view;
    }).catch(function (error) {
      if (token !== state.token) return null;
      var denied = error && (error.status === 401 || error.status === 403);
      if (denied) {
        clearPrivate(t("approvals-review-denied",
          "You no longer have access to this case. Private material was cleared."));
      } else {
        state.loading = false;
        state.error = t("approvals-review-unavailable",
          "The private review point could not be loaded.");
        render();
        setNoteStatus(state.error, true);
      }
      return null;
    });
  }

  function save(options) {
    var view = review();
    var area = el("apprNote");
    if (!view || !area || state.saving) return Promise.resolve(null);
    var typed = area.value;
    var token = state.token;
    state.saving = true;
    state.discardArmed = false;
    setNoteStatus(t("approvals-review-saving", "Saving private note…"), false);
    return A.api.saveReviewNote(view.approval_id, {
      text: typed,
      revision: view.current_revision || "",
      decision_count: view.current_decision_count || 0
    }).then(function (payload) {
      state.saving = false;
      if (token !== state.token) return null;
      var saved = apply(payload, true);
      var savedText = saved && saved.private_note ? saved.private_note.text : "";
      state.dirty = typed !== savedText;
      if (saved && saved.comparison && saved.comparison.other_reviewer_acted) {
        setNoteStatus(t("approvals-review-requires",
          "Another reviewer acted. Your note is preserved. Review the current revision before deciding."), true);
      } else {
        setNoteStatus(t("approvals-review-saved",
          "Private note saved for this case. No decision has been recorded."), false);
      }
      return saved;
    }).catch(function (error) {
      state.saving = false;
      var denied = error && (error.status === 401 || error.status === 403);
      if (denied) {
        clearPrivate(t("approvals-review-denied",
          "You no longer have access to this case. Private material was cleared."));
      } else {
        setNoteStatus(t("approvals-review-unsaved",
          "Private note not saved. Leaving this page discards it."), true);
      }
      return null;
    });
  }

  function acknowledge(options) {
    var view = review();
    if (!view) return Promise.resolve(null);
    var token = state.token;
    return A.api.acknowledgeReview(view.approval_id, {
      revision: view.current_revision || "",
      decision_count: view.current_decision_count || 0
    }).then(function (payload) {
      if (token !== state.token) return null;
      var updated = apply(payload);
      if (!options || !options.silent) {
        setNoteStatus(t("approvals-review-acknowledged",
          "Review acknowledged for the current revision. You may decide now."), false);
      }
      return updated;
    }).catch(function (error) {
      if (token !== state.token) return null;
      if (error && (error.status === 401 || error.status === 403)) {
        clearPrivate(t("approvals-review-denied",
          "You no longer have access to this case. Private material was cleared."));
        return null;
      }
      setNoteStatus(t("approvals-review-ack-failed",
        "The case moved again before your review was acknowledged. Load the comparison again."), true);
      return load(A.state.record, { restored: true });
    });
  }

  function discard() {
    var view = review();
    var button = el("apprNoteDiscard");
    if (!view) return Promise.resolve(null);
    if (!state.discardArmed) {
      state.discardArmed = true;
      if (button) button.textContent = t("approvals-review-discard-confirm",
        "Discard the private note? The case and its trail are not changed.");
      window.setTimeout(function () {
        state.discardArmed = false;
        if (button) button.textContent = t("approvals-review-discard", "Discard private note");
      }, 5000);
      return Promise.resolve(null);
    }
    state.discardArmed = false;
    if (button) button.textContent = t("approvals-review-discard", "Discard private note");
    var token = state.token;
    return A.api.clearReviewNote(view.approval_id).then(function (payload) {
      if (token !== state.token) return null;
      var cleared = apply(payload);
      setNote("", true);
      setNoteStatus(t("approvals-review-discarded",
        "Private note discarded. No decision has been recorded."), false);
      return cleared;
    }).catch(function (error) {
      setNoteStatus(error.message, true);
      return null;
    });
  }

  function beforeLeave() {
    if (!state.dirty) return Promise.resolve(true);
    return save({ silent: true }).then(function (saved) {
      return Boolean(saved || !state.dirty);
    });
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
    if (state.loading) {
      host.innerHTML = '<p class="gb-appr-empty">' + esc(t("approvals-review-loading",
        "Loading the private review point…")) + '</p>';
    } else if (state.error && !state.denied) {
      host.innerHTML = '<p class="gb-appr-empty gb-appr-error">' + esc(state.error) + '</p>';
    } else if (!state.loaded) {
      host.innerHTML = '<p class="gb-appr-empty">' + esc(t("approvals-no-selection",
        "Select an approval to see its trail.")) + '</p>';
    } else {
      var view = state.view;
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
    var immutable = state.view && (state.view.status === "published" || state.view.status === "invalidated");
    if (form) {
      form.querySelectorAll("input, textarea, button").forEach(function (control) {
        control.disabled = !state.loaded || immutable || state.denied;
      });
    }
    if (state.dirty && el("apprNote")) {
      setNoteStatus(t("approvals-review-unsaved",
        "Private note not saved. Leaving this page discards it."), true);
    }
  }

  function allowed(action) {
    if (!state.loaded) return true;
    var view = state.view;
    if (!view || !Array.isArray(view.permitted_actions)) return true;
    return view.permitted_actions.indexOf(action) !== -1;
  }

  function onClick(event) {
    var target = event.target.closest ? event.target.closest("[data-review-action]") : null;
    if (!target) return;
    if (target.getAttribute("data-review-action") === "acknowledge") {
      acknowledge();
    }
  }

  function bind() {
    var form = el("apprReviewForm");
    if (form) {
      form.addEventListener("submit", function (event) {
        event.preventDefault();
        save();
      });
    }
    var note = el("apprNote");
    if (note) {
      note.addEventListener("input", function () {
        state.dirty = true;
        state.discardArmed = false;
        setNoteStatus(t("approvals-review-unsaved",
          "Private note not saved. Leaving this page discards it."), true);
        if (state.saveTimer) window.clearTimeout(state.saveTimer);
        state.saveTimer = window.setTimeout(function () { save({ silent: true }); }, 1500);
      });
    }
    var discardButton = el("apprNoteDiscard");
    if (discardButton) discardButton.addEventListener("click", discard);
    document.addEventListener("click", onClick);
    window.addEventListener("beforeunload", function (event) {
      if (!state.dirty) return undefined;
      event.preventDefault();
      event.returnValue = t("approvals-review-unsaved",
        "Private note not saved. Leaving this page discards it.");
      return event.returnValue;
    });
    render();
  }

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", bind, { once: true });
  } else {
    bind();
  }

  A.review = {
    state: state,
    load: load,
    save: save,
    discard: discard,
    acknowledge: acknowledge,
    beforeLeave: beforeLeave,
    allowed: allowed,
    render: render
  };
})();