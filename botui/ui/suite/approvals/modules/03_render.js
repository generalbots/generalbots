"use strict";
(function () {
  var A = window.GBApprovals;
  var esc = A.esc;
  var t = A.t;

  function shortHash(hash) {
    if (!hash) return "";
    return String(hash).substring(0, 12);
  }

  var DECISION_KEYS = {
    approve: "approvals-decision-approve",
    reject: "approvals-decision-reject",
    request_changes: "approvals-decision-request-changes"
  };

  function stepLabel(record) {
    var step = record.route && record.route[record.current_step];
    if (!step) return "—";
    var approvers = Array.isArray(step.approvers) && step.approvers.length
      ? " · " + step.approvers.join(", ") : "";
    return (step.title || step.id || "—") + approvers;
  }

  function dueBucket(record) {
    if (!record.due_at) return "none";
    var due = new Date(record.due_at);
    if (isNaN(due.getTime())) return "none";
    var now = new Date();
    if (due.getTime() < now.getTime()) return "overdue";
    var sameDay = due.getFullYear() === now.getFullYear() &&
      due.getMonth() === now.getMonth() && due.getDate() === now.getDate();
    if (sameDay) return "today";
    if (due.getTime() - now.getTime() <= 7 * 24 * 60 * 60 * 1000) return "week";
    return "later";
  }

  var DUE_KEYS = {
    overdue: "approvals-due-overdue",
    today: "approvals-due-today",
    week: "approvals-due-week",
    later: "approvals-due-later",
    none: "approvals-due-none"
  };
  var DUE_ORDER = ["overdue", "today", "week", "later", "none"];

  function listStateText(state) {
    if (state === "denied") {
      return t("error-permission-denied", "You don't have permission to perform this action.");
    }
    if (state === "unavailable") {
      return t("app-service-unavailable", "Service unavailable");
    }
    return t("status-loading", "Loading");
  }

  function renderListState(host, state) {
    var text = listStateText(state);
    var retry = state === "unavailable" || state === "denied"
      ? '<button type="button" class="gb-appr-btn" data-action="retry">' +
        esc(t("action-retry", "Retry")) + '</button>'
      : "";
    host.innerHTML = '<p class="gb-appr-empty" role="status" aria-live="polite">' +
      esc(text) + "</p>" + retry;
  }

  function renderList(records) {
    var host = document.getElementById("apprList");
    if (!host) return;
    var listState = A.state.listState || "ready";
    if (listState === "loading" || listState === "denied" || listState === "unavailable") {
      renderListState(host, listState);
      return;
    }
    if (!records.length) {
      host.innerHTML = '<p class="gb-appr-empty">' + esc(t("approvals-empty-list")) + "</p>";
      return;
    }
    records = records.slice().sort(function (a, b) {
      var ka = DUE_ORDER.indexOf(dueBucket(a));
      var kb = DUE_ORDER.indexOf(dueBucket(b));
      if (ka !== kb) return ka - kb;
      return String(a.due_at || "").localeCompare(String(b.due_at || ""));
    });
    var rows = "";
    var lastBucket = "";
    records.forEach(function (record) {
      var bucket = dueBucket(record);
      if (bucket !== lastBucket) {
        lastBucket = bucket;
        rows += '<tr class="gb-appr-group"><td colspan="6">' +
          esc(t(DUE_KEYS[bucket])) + "</td></tr>";
      }
      rows += '<tr data-id="' + esc(record.id) + '">' +
        '<td>' + esc(record.title || record.doc_id) + '<br><span class="gb-appr-mono">' + esc(record.doc_id) + '</span></td>' +
        '<td><span class="gb-appr-badge ' + esc(record.status) + '">' + esc(A.statusLabel(record.status)) + '</span></td>' +
        '<td>' + esc(stepLabel(record)) + '</td>' +
        '<td>' + esc(record.due_at ? String(record.due_at).slice(0, 16).replace("T", " ") : "—") + '</td>' +
        '<td class="gb-appr-mono">' + esc(shortHash(record.version_hash)) + '</td>' +
        '<td><button type="button" class="gb-appr-btn" data-action="view" data-id="' + esc(record.id) + '">' + esc(t("approvals-action-view")) + '</button></td>' +
        '</tr>';
    });
    host.innerHTML = '<table class="gb-appr-table"><thead><tr>' +
      '<th>' + esc(t("approvals-col-doc")) + '</th>' +
      '<th>' + esc(t("approvals-col-status")) + '</th>' +
      '<th>' + esc(t("approvals-col-step")) + '</th>' +
      '<th>' + esc(t("approvals-label-due")) + '</th>' +
      '<th>' + esc(t("approvals-col-version")) + '</th>' +
      '<th>' + esc(t("approvals-col-actions")) + '</th>' +
      '</tr></thead><tbody>' + rows + '</tbody></table>';
  }

  function renderDetail(record) {
    var host = document.getElementById("apprDetail");
    if (!host) return;
    if (!record) {
      var listState = A.state.listState || "ready";
      var message = listState === "ready"
        ? t("approvals-no-selection")
        : listStateText(listState);
      host.innerHTML = '<p class="gb-appr-empty" role="status" aria-live="polite">' + esc(message) + "</p>";
      return;
    }
    var published = record.published;
    var html = '<div><span class="gb-appr-badge ' + esc(record.status) + '">' +
      esc(A.statusLabel(record.status)) + '</span></div>' +
      '<div><strong>' + esc(t("approvals-label-version")) + ':</strong> <span class="gb-appr-mono">' + esc(record.version_hash) + '</span></div>' +
      '<div><strong>' + esc(t("approvals-label-step")) + ':</strong> ' + esc(stepLabel(record)) + '</div>' +
      '<div><strong>' + esc(t("approvals-label-due")) + ':</strong> ' + esc(record.due_at || "—") + '</div>';
    if (published) {
      html += '<div><strong>' + esc(t("approvals-label-records")) + ':</strong> ' + esc(published.records_entry) + '</div>' +
        '<div><strong>' + esc(t("approvals-label-signed-hash")) + ':</strong> <span class="gb-appr-mono">' + esc(published.signed_hash) + '</span></div>';
    }
    host.innerHTML = html;
  }

  function audienceText(kind, fallback) {
    if (window.GBReviewQueue && typeof window.GBReviewQueue.audienceText === "function") {
      return window.GBReviewQueue.audienceText(kind);
    }
    return fallback;
  }

  function renderTrail(record) {
    var host = document.getElementById("apprTrail");
    if (!host) return;
    var decisions = (record && record.decisions) || [];
    if (!record || !decisions.length) {
      host.innerHTML = '<p class="gb-appr-empty">' + esc(t("approvals-empty-trail")) + "</p>";
      return;
    }
    // One timeline entry per confirmed decision: a retry that re-reads the
    // trail must not duplicate the row.
    var seenDecisions = {};
    decisions = decisions.filter(function (decision) {
      var key = [decision.actor, decision.decision, decision.decided_at || decision.at ||
        decision.created_at, decision.step_id, decision.version_hash, decision.signature].join("|");
      if (seenDecisions[key]) return false;
      seenDecisions[key] = true;
      return true;
    });
    host.innerHTML = decisions.map(function (decision) {
      var key = DECISION_KEYS[decision.decision];
      var label = key ? t(key) : String(decision.decision);
      return '<div class="gb-appr-trail-row">' +
        '<div><strong>' + esc(decision.actor) + '</strong> ' + esc(label) +
        ' · ' + esc(decision.step_id) + '</div>' +
        (decision.reason ? '<div class="gb-appr-trail-field"><span class="gb-appr-trail-label">' +
          esc(audienceText("decision", t("approvals-review-decision-reason"))) +
          '</span> ' + esc(decision.reason) + '</div>' : "") +
        (decision.comment ? '<div class="gb-appr-trail-field"><span class="gb-appr-trail-label">' +
          esc(audienceText("outward", t("approvals-review-outward-message"))) +
          '</span> ' + esc(decision.comment) + '</div>' : "") +
        '<div class="gb-appr-mono">' + esc(t("approvals-label-version")) + ': ' + esc(shortHash(decision.version_hash)) +
        ' · ' + esc(t("approvals-label-signature")) + ': ' + esc(decision.signature) + '</div>' +
        '</div>';
    }).join("");
  }

  function renderActions(record) {
    var host = document.getElementById("apprActions");
    if (!host) return;
    if (!record) { host.innerHTML = ""; return; }
    var step = record.route && record.route[record.current_step];
    var actor = step && step.approvers && step.approvers.length ? step.approvers[0] : record.owner;
    var pending = Boolean(A.state.navigationPending);
    var disabled = pending || record.status === "published" || record.status === "invalidated";
    var stale = Boolean(A.revision && A.revision.blocked && A.revision.blocked());
    var allow = function (action) {
      if (!A.review || typeof A.review.allowed !== "function") return true;
      return A.review.allowed(action);
    };
    var block = function (disabledFlag) { return disabled || disabledFlag ? " disabled" : ""; };
    var actionBlock = function (action) { return disabled || !allow(action) ? " disabled" : ""; };
    var staleBlock = function (action) { return disabled || stale || !allow(action) ? " disabled" : ""; };
    host.innerHTML =
      (stale
        ? '<p class="gb-appr-rev-warning" role="alert">' +
          esc(t("approvals-stale-blocked",
            "The document revision changed. Approve, sign and publish are blocked until you compare the fresh revision.")) +
          "</p>"
        : "") +
      '<div class="gb-appr-actions-row gb-appr-fields">' +
      '<div class="gb-appr-field">' +
      '<label for="apprActor">' + esc(t("approvals-field-actor")) + '</label>' +
      '<input id="apprActor" type="text" value="' + esc(actor) + '" />' +
      '</div>' +
      '<div class="gb-appr-field">' +
      '<label for="apprReason">' + esc(t("approvals-field-reason")) + '</label>' +
      '<span class="gb-appr-field-audience" data-audience="decision">' + esc(audienceText("decision", t("approvals-review-audience-decision"))) + '</span>' +
      '<input id="apprReason" type="text" />' +
      '</div>' +
      '<div class="gb-appr-field">' +
      '<label for="apprComment">' + esc(t("approvals-field-comment")) + '</label>' +
      '<span class="gb-appr-field-audience" data-audience="outward">' + esc(audienceText("outward", t("approvals-review-audience-outward"))) + '</span>' +
      '<input id="apprComment" type="text" />' +
      '</div>' +
      '<div class="gb-appr-field">' +
      '<label for="apprHash">' + esc(t("approvals-field-version-hash")) + '</label>' +
      '<input id="apprHash" type="text" value="' + esc(record.version_hash) + '" />' +
      '</div>' +
      '</div>' +
      '<div class="gb-appr-actions-row">' +
      '<button type="button" class="gb-appr-btn gb-appr-btn-primary" data-action="approve"' + staleBlock("approve") + '>' + esc(t("approvals-action-approve")) + '</button>' +
      '<button type="button" class="gb-appr-btn gb-appr-btn-danger" data-action="reject"' + actionBlock("reject") + '>' + esc(t("approvals-action-reject")) + '</button>' +
      '<button type="button" class="gb-appr-btn" data-action="changes"' + actionBlock("request_changes") + '>' + esc(t("approvals-action-request-changes")) + '</button>' +
      '<button type="button" class="gb-appr-btn" data-action="sign"' + staleBlock("sign") + '>' + esc(t("approvals-action-sign")) + '</button>' +
      '<button type="button" class="gb-appr-btn" data-action="publish"' + (disabled || stale || !allow("publish") || record.status !== "signed" ? " disabled" : "") + '>' + esc(t("approvals-action-publish")) + '</button>' +
      '<button type="button" class="gb-appr-btn" data-action="verify"' + (pending ? " disabled" : "") + '>' + esc(t("approvals-action-verify")) + '</button>' +
      '<button type="button" class="gb-appr-btn" data-action="breach"' + block() + '>' + esc(t("approvals-action-simulate-breach")) + '</button>' +
      '<button type="button" class="gb-appr-btn" data-action="edit"' + block() + '>' + esc(t("approvals-action-edit-content")) + '</button>' +
      '</div>' +
      '<p class="gb-appr-impact">' + esc(t("approvals-impact",
        "Approve advances the route; Request changes returns it to the owner; Delegate reassigns the current step. Every decision is signed.")) + '</p>';
  }

  function renderDelegate(record) {
    var form = document.getElementById("apprDelegateForm");
    if (!form) return;
    var immutable = record && (record.status === "published" || record.status === "invalidated");
    var disabled = !record || immutable;
    form.querySelectorAll("input, button").forEach(function (el) { el.disabled = disabled; });
    var status = document.getElementById("apprDelegateStatus");
    if (status) {
      status.textContent = "";
      status.className = "gb-appr-status";
    }
  }

  function focusSelection(id) {
    var list = document.getElementById("apprList");
    var heading = document.getElementById("apprDetailHeading");
    if (!list || !heading) return;
    var queue = list.closest(".gb-appr-panel");
    var detail = heading.closest(".gb-appr-detail");
    if (!queue || !detail) return;
    var left = queue.getBoundingClientRect();
    var right = detail.getBoundingClientRect();
    // A short phone window can put the record before the queue.
    if (left.left < right.right && right.left < left.right) {
      heading.focus({ preventScroll: true });
      detail.scrollIntoView({ block: "start", inline: "nearest" });
      return;
    }
    var opened = Array.from(list.querySelectorAll('[data-action="view"]')).find(function (button) {
      return button.getAttribute("data-id") === String(id);
    });
    if (opened) opened.focus({ preventScroll: true });
  }

  function renderAll() {
    renderList(A.state.records);
    renderDetail(A.state.record);
    renderTrail(A.state.record);
    renderActions(A.state.record);
    renderDelegate(A.state.record);
    if (A.revision && typeof A.revision.render === "function") A.revision.render();
  }

  A.render = {
    focusSelection: focusSelection,
    renderList: renderList,
    renderDetail: renderDetail,
    renderTrail: renderTrail,
    renderActions: renderActions,
    renderAll: renderAll
  };
})();
