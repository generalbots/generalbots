// #4297 — review actions: approval binding, branch rejection, subset recompute, publish and retry.
(function (app) {
  "use strict";

  const { t, escapeHtml } = app;
  const G = window.__gbGoalsGrowthPlan = window.__gbGoalsGrowthPlan || {};

  G.reviewControlsHtml = function (draft, review, canEdit, currency) {
    let html = '<section class="growth-plan-section" data-review-approval-section><h3>' +
      escapeHtml(t("goals-plan-review-approval", "Review and approval")) + "</h3>" +
      (G.approvalHtml ? G.approvalHtml(review) : "");
    if (!canEdit) return html + "</section>";
    html += '<div class="form-row"><label for="review-approval-note">' +
      escapeHtml(t("goals-plan-approval-note", "Approval note")) +
      '<input id="review-approval-note" type="text" /></label>' +
      '<button type="button" class="btn-primary" data-review-approve>' +
      escapeHtml(t("goals-plan-approve", "Approve this revision")) + "</button></div>" +
      '<div class="form-row"><label for="review-reject-branch">' +
      escapeHtml(t("goals-plan-reject-branch", "Branch to reject")) +
      '<select id="review-reject-branch">' +
      (draft.initiatives || []).map(function (item) {
        return '<option value="' + escapeHtml(String(item.item_key || "")) + '">' +
          escapeHtml(String(item.title || item.item_key || "")) + "</option>";
      }).join("") + "</select></label>" +
      '<label for="review-reject-reason">' + escapeHtml(t("goals-plan-reject-reason", "Reason")) +
      '<input id="review-reject-reason" type="text" /></label>' +
      '<button type="button" class="btn-secondary" data-review-reject>' +
      escapeHtml(t("goals-plan-reject-branch-action", "Reject branch")) + "</button></div>" +
      '<h4>' + escapeHtml(t("goals-plan-subset", "Publish a coherent subset")) + "</h4>" +
      '<p class="form-help">' + escapeHtml(t("goals-plan-subset-hint",
        "Select only the branches to publish. Recompute gaps before confirmation; partial coverage is never shown as the full plan.")) +
      "</p>" +
      '<div class="growth-plan-list">' + (draft.initiatives || []).map(function (item) {
        const key = String(item.item_key || "");
        return '<label class="growth-plan-check"><input type="checkbox" data-review-subset-key="' +
          escapeHtml(key) + '"' + (item.included === false ? "" : " checked") + " /> " +
          escapeHtml(String(item.title || key)) + "</label>";
      }).join("") + "</div>" +
      '<div class="form-actions"><button type="button" class="btn-secondary" data-review-recompute-subset>' +
      escapeHtml(t("goals-plan-recompute-subset", "Recompute subset and gaps")) + "</button></div>" +
      '<h4>' + escapeHtml(t("goals-plan-notifications", "Notification preview and consent")) + "</h4>" +
      '<p class="form-help">' + escapeHtml(t("goals-plan-notifications-note",
        "Enter a recipient and content preview separately. Sends and executable automations require applicable authorization; cancel, view and retry never imply consent.")) +
      "</p>" + (G.recipientOptions ? G.recipientOptions(draft) : "") +
      '<label for="review-notify-ids">' + escapeHtml(t("goals-plan-recipient-ids", "Additional recipient user IDs (comma separated)")) +
      '<input id="review-notify-ids" type="text" /></label>' +
      '<label for="review-notify-preview">' + escapeHtml(t("goals-plan-content-preview", "Notification content preview")) +
      '<textarea id="review-notify-preview" rows="2">' +
      escapeHtml(notificationDefaultText(draft)) + "</textarea></label>" +
      '<label class="growth-plan-check"><input id="review-autotask-consent" type="checkbox" /> ' +
      escapeHtml(t("goals-plan-autotask-consent", "Authorize executable automations (AutoTask)")) + "</label>" +
      '<label class="growth-plan-check"><input id="review-outreach-consent" type="checkbox" /> ' +
      escapeHtml(t("goals-plan-outreach-consent", "Authorize actual outreach sends")) + "</label>" +
      '<label class="growth-plan-check"><input id="review-notification-send-consent" type="checkbox" /> ' +
      escapeHtml(t("goals-plan-notification-send-consent",
        "Authorize actual notification sends (separate from AutoTask and outreach)")) + "</label>" +
      '<div class="form-actions"><button type="button" class="btn-secondary" data-review-preview-notification>' +
      escapeHtml(t("goals-plan-preview-notification", "Preview notification only (no send)")) + "</button></div>" +
      '<div id="review-notification-preview" data-review-notification-preview>' +
      (G.notificationPreviewHtml ? G.notificationPreviewHtml(review.notifications || draft.notifications) : "") + "</div>" +
      '<h4>' + escapeHtml(t("goals-plan-publish", "Publish")) + "</h4>" +
      '<div class="form-row"><label for="review-financial-revision">' +
      escapeHtml(t("goals-plan-financial-revision", "Financial source revision")) +
      '<input id="review-financial-revision" type="text" value="' +
      escapeHtml(String((draft.revenue && draft.revenue.source_revision) || "")) + '" /></label>' +
      '<label class="growth-plan-check"><input id="review-publish-consent" type="checkbox" /> ' +
      escapeHtml(t("goals-plan-publish-consent", "I explicitly authorize publishing this revision")) + "</label></div>" +
      '<div class="form-actions">' +
      '<button type="button" class="btn-primary" data-review-publish>' +
      escapeHtml(t("goals-plan-publish-action", "Publish approved plan")) + "</button>" +
      '<button type="button" class="btn-secondary" data-review-retry-publish>' +
      escapeHtml(t("goals-plan-retry-publish", "Retry publish (idempotent)")) + "</button>" +
      '<button type="button" class="btn-secondary" data-review-resume-publish>' +
      escapeHtml(t("goals-plan-resume-publish", "Resume missing work")) + "</button>" +
      '<button type="button" class="btn-secondary" data-review-cancel-plan>' +
      escapeHtml(t("goals-plan-cancel", "Cancel plan")) + "</button>" +
      "</div>";
    return html + "</section>";
  }

  function notificationDefaultText(draft) {
    const items = draft.notifications || (draft.review && draft.review.notifications) || [];
    return (items[0] && items[0].content_preview) || "";
  };

  function byId(id) { return document.getElementById(id); }
  function inputValue(id) { const node = byId(id); return node ? String(node.value || "").trim() : ""; }
  function checked(id) { const node = byId(id); return !!(node && node.checked); }
  function setReviewStatus(message) {
    const node = byId("growth-plan-review-status");
    if (node) node.textContent = message || "";
    if (G.status) G.status(message || "");
  }
  function headers(extra) {
    return Object.assign(G.headers(), extra || {});
  }

  G.collectReviewSubsetKeys = function () {
    const boxes = Array.from(document.querySelectorAll("[data-review-subset-key]"));
    const all = boxes.filter(function (box) { return box.checked; }).map(function (box) {
      return String(box.getAttribute("data-review-subset-key") || "");
    }).filter(Boolean);
    if (!boxes.length) return null;
    if (all.length === boxes.length) return null;
    return all;
  };

  G.collectReviewRecipients = function () {
    const ids = [];
    Array.from(document.querySelectorAll("[data-notify-recipient]")).forEach(function (box) {
      if (box.checked) ids.push(String(box.getAttribute("data-notify-recipient") || ""));
    });
    const extra = inputValue("review-notify-ids");
    extra.split(/[\s,;]+/).forEach(function (part) { if (part) ids.push(part); });
    return ids.filter(function (id, index) { return id && ids.indexOf(id) === index; });
  };

  G.invalidReviewRecipients = function () {
    return G.collectReviewRecipients().filter(function (id) { return !(G.isUuid && G.isUuid(id)); });
  };

  G.collectReviewRevalidation = function () {
    const draft = G.currentDraft || {};
    const review = draft.review || {};
    const units = Array.isArray(draft.org_units) ? draft.org_units : [];
    const unitValid = function (id) {
      if (!id || !units.length) return true;
      return units.some(function (unit) {
        return String(unit.id) === String(id) && unit.included !== false && !unit.restricted;
      });
    };
    const membershipValid = (draft.work_items || []).every(function (item) {
      return unitValid(item && item.unit_id);
    });
    const datesValid = (draft.initiatives || []).every(function (item) {
      if (!item || item.included === false || item.excluded_reason) return true;
      if (!item.start_date || !item.finish_date) return true;
      return String(item.start_date) <= String(item.finish_date);
    });
    const assignment = draft.assignment_preview || {};
    const people = Array.isArray(assignment.people) ? assignment.people : [];
    const assignments = Array.isArray(assignment.assignments) ? assignment.assignments : [];
    function capacityKey(row) {
      return JSON.stringify([row && row.user_id, row && row.week_key || null]);
    }
    const hoursByPerson = new Map();
    assignments.forEach(function (row) {
      const id = capacityKey(row);
      hoursByPerson.set(id, (hoursByPerson.get(id) || 0) + Number(row && row.hours || 0));
    });
    const availabilityValid = !people.length || assignments.every(function (row) {
      const person = people.find(function (entry) {
        return capacityKey(entry) === capacityKey(row);
      });
      if (!person || !person.active || !person.in_scope || !person.role_eligible ||
          person.availability_known === false ||
          (!person.eligible && person.exclusion_reason !== "no_remaining_capacity") ||
          !Number.isFinite(Number(row && row.hours)) || Number(row.hours) <= 0) return false;
      const remaining = Number(person.weekly_hours || 0) - Number(person.booked_hours || 0) -
        Number(person.leave_hours || 0);
      return Number.isFinite(remaining) &&
        (hoursByPerson.get(capacityKey(person)) || 0) <= remaining + 0.000001;
    });
    return {
      role_valid: review.can_edit !== false,
      unit_membership_valid: membershipValid,
      project_dates_valid: datesValid,
      availability_valid: availabilityValid,
      financial_source_revision: inputValue("review-financial-revision") || undefined,
      note: "revalidated in Goals review before publication",
    };
  };

  function clearRetry() { G.lastPublishPayload = null; G.lastPublishDraftId = null; }

  function reviewGuard(draft) {
    const revision = draft.revision;
    return () => G.currentDraft === draft && draft.revision === revision;
  }

  G.refreshReview = async function () {
    if (!G.currentDraft || !G.currentDraft.draft_id) return;
    const stillCurrent = reviewGuard(G.currentDraft);
    setReviewStatus(t("goals-plan-loading", "Loading the plan…"));
    const response = await fetch(
      "/api/goals/growth-plan/" + encodeURIComponent(G.currentDraft.draft_id) + "/review",
      { method: "POST", headers: headers(), credentials: "same-origin", body: "{}" }
    );
    if (!response.ok) {
      const refusal = await G.readError(response);
      if (stillCurrent()) setReviewStatus(G.errorMessage(refusal));
      return;
    }
    const body = await response.json();
    if (!stillCurrent() || !body || !body.review || body.draft_id !== G.currentDraft.draft_id) return;
    if (body.revision !== G.currentDraft.revision) {
      await G.reloadDraft();
      return;
    }
    G.currentDraft.review = body.review;
    clearRetry();
    G.activeTab = "review";
    G.renderDraft(G.currentDraft);
    setReviewStatus(t("goals-plan-review-refreshed", "Review refreshed from the server."));
  };

  G.approveReview = async function () {
    if (G.reviewBusy || !G.currentDraft || !G.currentDraft.draft_id) return;
    G.reviewBusy = true;
    try {
      const stillCurrent = reviewGuard(G.currentDraft);
      const response = await fetch(
        "/api/goals/growth-plan/" + encodeURIComponent(G.currentDraft.draft_id) + "/approve",
        {
          method: "POST",
          headers: headers({ "Content-Type": "application/json" }),
          credentials: "same-origin",
          body: JSON.stringify({
            expected_revision: G.currentDraft.revision,
            note: inputValue("review-approval-note") || undefined,
          }),
        }
      );
      if (!response.ok) {
        const refusal = await G.readError(response);
        if (!stillCurrent()) return;
        setReviewStatus(G.errorMessage(refusal));
        if (refusal.code === "growth_plan_conflict") await G.reloadDraft();
        return;
      }
      const updated = await response.json();
      if (!stillCurrent()) return;
      G.currentDraft = updated;
      clearRetry();
      G.activeTab = "review";
      G.renderDraft(G.currentDraft);
      setReviewStatus(t("goals-plan-approved", "Approval bound to this revision and diff."));
    } finally {
      G.reviewBusy = false;
    }
  };

  G.rejectReviewBranch = async function () {
    if (G.reviewBusy || !G.currentDraft || !G.currentDraft.draft_id) return;
    G.reviewBusy = true;
    try {
      const stillCurrent = reviewGuard(G.currentDraft);
      const branch = inputValue("review-reject-branch");
      if (!branch) {
        setReviewStatus(t("goals-plan-reject-required", "Select a branch to reject."));
        return;
      }
      const response = await fetch(
        "/api/goals/growth-plan/" + encodeURIComponent(G.currentDraft.draft_id) + "/reject",
        {
          method: "POST",
          headers: headers({ "Content-Type": "application/json" }),
          credentials: "same-origin",
          body: JSON.stringify({
            expected_revision: G.currentDraft.revision,
            branch_key: branch,
            reason: inputValue("review-reject-reason") || undefined,
          }),
        }
      );
      if (!response.ok) {
        const refusal = await G.readError(response);
        if (!stillCurrent()) return;
        setReviewStatus(G.errorMessage(refusal));
        if (refusal.code === "growth_plan_conflict") await G.reloadDraft();
        return;
      }
      const updated = await response.json();
      if (!stillCurrent()) return;
      G.currentDraft = updated;
      clearRetry();
      G.activeTab = "review";
      G.renderDraft(G.currentDraft);
      setReviewStatus(t("goals-plan-branch-rejected", "Branch rejected and gaps recomputed."));
    } finally {
      G.reviewBusy = false;
    }
  };

  G.recomputeReviewSubset = async function () {
    if (G.reviewBusy || !G.currentDraft || !G.currentDraft.draft_id) return;
    G.reviewBusy = true;
    try {
      const stillCurrent = reviewGuard(G.currentDraft);
      const subset = G.collectReviewSubsetKeys();
      const payload = {
        expected_revision: G.currentDraft.revision,
        contributions: G.collectContributions ? G.collectContributions() : undefined,
        work_items: G.collectWorkItems ? G.collectWorkItems() : undefined,
        included_initiative_keys: subset === null ? [] : subset,
        note: "subset recomputed in Goals review",
      };
      const response = await fetch(
        "/api/goals/growth-plan/" + encodeURIComponent(G.currentDraft.draft_id),
        {
          method: "PUT",
          headers: headers({ "Content-Type": "application/json" }),
          credentials: "same-origin",
          body: JSON.stringify(payload),
        }
      );
      if (!response.ok) {
        const refusal = await G.readError(response);
        if (!stillCurrent()) return;
        setReviewStatus(G.errorMessage(refusal));
        if (refusal.code === "growth_plan_conflict") await G.reloadDraft();
        return;
      }
      const updated = await response.json();
      if (!stillCurrent()) return;
      G.currentDraft = updated;
      clearRetry();
      G.activeTab = "review";
      G.renderDraft(G.currentDraft);
      setReviewStatus(t("goals-plan-subset-recomputed",
        "Subset selection saved and uncovered gaps recomputed."));
    } finally {
      G.reviewBusy = false;
    }
  };

  G.reloadDraft = async function () {
    if (!G.currentDraft || !G.currentDraft.draft_id) return;
    const original = G.currentDraft;
    const revision = original.revision;
    try {
      const response = await fetch(
        "/api/goals/growth-plan/" + encodeURIComponent(G.currentDraft.draft_id),
        { headers: G.headers(), credentials: "same-origin" }
      );
      if (response.ok) {
        const fresh = await response.json();
        if (G.currentDraft !== original || original.revision !== revision) return;
        G.currentDraft = fresh;
        G.renderDraft(G.currentDraft);
      }
    } catch (error) { /* keep current view */ }
  };

  G.previewNotificationOnly = function () {
    const preview = byId("review-notification-preview");
    if (!preview) return;
    const recipients = G.collectReviewRecipients();
    const names = recipients.map(function (id) {
      const unit = (G.currentDraft.org_units || []).find(function (entry) {
        return String(entry.lead_user_id) === String(id);
      });
      return unit && unit.lead_name ? unit.lead_name : id;
    });
    const content = inputValue("review-notify-preview");
    const item = {
      item_key: "local-preview",
      recipient_ids: recipients,
      recipient_names: names,
      content_preview: content,
      separate_consent_required: true,
      send_authorized: false,
      outreach_authorized: false,
      sent: false,
    };
    preview.innerHTML = G.notificationPreviewHtml([item]);
  };

  G.reviewPublish = async function (options) {
    const opts = options || {};
    if (G.reviewBusy || !G.currentDraft || !G.currentDraft.draft_id) return;
    const draftId = G.currentDraft.draft_id;
    const currentRevision = G.currentDraft.revision;
    const stillCurrent = () => G.currentDraft && G.currentDraft.draft_id === draftId &&
      G.currentDraft.revision === currentRevision;
    const cached = G.lastPublishPayload && G.lastPublishDraftId === draftId &&
      G.lastPublishPayload.expected_revision === currentRevision ? G.lastPublishPayload : null;
    let payload;
    if (opts.retry || opts.resume) {
      // Recover an existing publication only. Never replay a send, automation
      // or the original permission to start a publication after a lost reply.
      payload = {
        expected_revision: currentRevision,
        consent: false,
        subset_keys: cached ? cached.subset_keys : undefined,
        resume: true,
      };
    } else {
      if (!checked("review-publish-consent")) {
        setReviewStatus(t("goals-plan-publish-consent-required",
          "Check the explicit publish authorization before publishing."));
        return;
      }
      const approval = G.currentDraft.approval;
      if (!approval || approval.valid !== true ||
        approval.bound_revision !== currentRevision) {
        setReviewStatus(t("goals-plan-approval-required",
          "Approve the current revision before publishing."));
        return;
      }
      const invalidRecipients = G.invalidReviewRecipients();
      if (invalidRecipients.length) {
        setReviewStatus(t("goals-plan-error-recipient-invalid",
          "Enter recipient user IDs as valid UUIDs: {ids}",
          { ids: invalidRecipients.join(", ") }));
        return;
      }
      const subset = G.collectReviewSubsetKeys();
      payload = {
        expected_revision: currentRevision,
        consent: true,
        approver_id: approval.approver_id,
        subset_keys: subset,
        include_subset_only: subset !== null,
        notification_recipients: G.collectReviewRecipients(),
        notification_preview: inputValue("review-notify-preview") || undefined,
        notification_send_consent: checked("review-notification-send-consent"),
        autotask_consent: checked("review-autotask-consent"),
        outreach_consent: checked("review-outreach-consent"),
        revalidate: G.collectReviewRevalidation(),
      };
    }
    G.reviewBusy = true;
    const buttons = Array.from(document.querySelectorAll(
      "[data-review-publish],[data-review-retry-publish],[data-review-resume-publish],[data-review-cancel-plan]"));
    buttons.forEach(function (button) {
      button.disabled = true;
      if (button.getAttribute("data-review-publish") != null) button.setAttribute("aria-busy", "true");
    });
    setReviewStatus(t("goals-plan-publishing", "Publishing… do not click again."));
    G.lastPublishPayload = {
      expected_revision: currentRevision, subset_keys: payload.subset_keys,
    };
    G.lastPublishDraftId = draftId;
    try {
      const response = await fetch(
        "/api/goals/growth-plan/" + encodeURIComponent(draftId) + "/publish",
        {
          method: "POST",
          headers: headers({ "Content-Type": "application/json" }),
          credentials: "same-origin",
          body: JSON.stringify(payload),
        }
      );
      if (!response.ok) {
        const refusal = await G.readError(response);
        if (!stillCurrent()) return;
        setReviewStatus(G.errorMessage(refusal) + (refusal.code ? " (" + refusal.code + ")" : ""));
        if (refusal.code === "growth_plan_conflict") await G.reloadDraft();
        return;
      }
      const result = await response.json();
      if (!stillCurrent()) return;
      const publication = result && result.publication ? result.publication : null;
      if (publication) G.currentDraft.publication = publication;
      if (!publication || publication.status !== "incomplete") clearRetry();
      await G.reloadDraft();
      if (!stillCurrent()) return;
      G.activeTab = "review";
      G.renderDraft(G.currentDraft);
      const failed = (publication && Array.isArray(publication.items) ? publication.items : [])
        .filter(function (item) { return item && ["created", "reused", "skipped"].indexOf(item.status) < 0; });
      const statusText = (publication && publication.status) || "incomplete";
      let message = t("goals-plan-published-status", "Publication result: {status}", {
        status: statusText,
      });
      if (failed.length || statusText === "incomplete") {
        message += " · " + t("goals-plan-publication-incomplete-detail",
          "Publication incomplete: {failed} item(s) failed. Retry or resume only the missing work; existing records are kept.",
          { failed: failed.length });
      }
      if (publication && publication.resumable_action) {
        message += " · " + t("goals-plan-resumable-action", "Resumable action") + ": " +
          String(publication.resumable_action);
      }
      message += " · " + t("goals-plan-duplicate-notifications", "Duplicate notifications") + ": " +
        String((result && result.duplicate_notifications) || 0) + " · " +
        t("goals-plan-notifications-sent", "Notifications sent") + ": " +
        String((publication && publication.notifications_sent) || 0);
      setReviewStatus(message);
      const status = byId("growth-plan-status");
      if (status) status.textContent = message;
    } catch (error) {
      if (!stillCurrent()) return;
      setReviewStatus(t("goals-plan-publish-unknown",
        "Publish response was lost. Do not assume success; retry uses the same idempotent request."));
    } finally {
      G.reviewBusy = false;
      buttons.forEach(function (button) { button.disabled = false; button.setAttribute("aria-busy", "false"); });
    }
  };

  G.bindReviewEvents = function (root) {
    if (!root) return;
    const bind = function (selector, handler) {
      root.querySelectorAll(selector).forEach(function (node) {
        node.addEventListener("click", handler);
      });
    };
    bind("[data-review-refresh]", function () { G.refreshReview(); });
    bind("[data-review-approve]", function () { G.approveReview(); });
    bind("[data-review-reject]", function () { G.rejectReviewBranch(); });
    bind("[data-review-recompute-subset]", function () { G.recomputeReviewSubset(); });
    bind("[data-review-preview-notification]", function () { G.previewNotificationOnly(); });
    bind("[data-review-publish]", function () { G.reviewPublish({}); });
    bind("[data-review-retry-publish]", function () { G.reviewPublish({ retry: true }); });
    bind("[data-review-resume-publish]", function () { G.reviewPublish({ resume: true }); });
    bind("[data-review-cancel-plan]", function () { if (G.cancelDraft) G.cancelDraft(); });
  };
})(window.__gbGoals = window.__gbGoals || {});
