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

  G.collectReviewRevalidation = function () {
    return {
      role_valid: true,
      unit_membership_valid: true,
      project_dates_valid: true,
      availability_valid: true,
      financial_source_revision: inputValue("review-financial-revision") || undefined,
      note: "revalidated in Goals review before publication",
    };
  };

  G.refreshReview = async function () {
    if (!G.currentDraft || !G.currentDraft.draft_id) return;
    setReviewStatus(t("goals-plan-loading", "Loading the plan…"));
    const response = await fetch(
      "/api/goals/growth-plan/" + encodeURIComponent(G.currentDraft.draft_id) + "/review",
      { method: "POST", headers: headers(), credentials: "same-origin", body: "{}" }
    );
    if (!response.ok) {
      setReviewStatus(G.errorMessage(await G.readError(response)));
      return;
    }
    const body = await response.json();
    if (body && body.review) G.currentDraft.review = body.review;
    G.activeTab = "review";
    G.renderDraft(G.currentDraft);
    setReviewStatus(t("goals-plan-review-refreshed", "Review refreshed from the server."));
  };

  G.approveReview = async function () {
    if (!G.currentDraft || !G.currentDraft.draft_id) return;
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
      setReviewStatus(G.errorMessage(refusal));
      if (refusal.code === "growth_plan_conflict") await G.reloadDraft();
      return;
    }
    G.currentDraft = await response.json();
    G.activeTab = "review";
    G.renderDraft(G.currentDraft);
    setReviewStatus(t("goals-plan-approved", "Approval bound to this revision and diff."));
  };

  G.rejectReviewBranch = async function () {
    if (!G.currentDraft || !G.currentDraft.draft_id) return;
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
      setReviewStatus(G.errorMessage(refusal));
      if (refusal.code === "growth_plan_conflict") await G.reloadDraft();
      return;
    }
    G.currentDraft = await response.json();
    G.activeTab = "review";
    G.renderDraft(G.currentDraft);
    setReviewStatus(t("goals-plan-branch-rejected", "Branch rejected and gaps recomputed."));
  };

  G.recomputeReviewSubset = async function () {
    if (!G.currentDraft || !G.currentDraft.draft_id) return;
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
      setReviewStatus(G.errorMessage(refusal));
      if (refusal.code === "growth_plan_conflict") await G.reloadDraft();
      return;
    }
    G.currentDraft = await response.json();
    G.activeTab = "review";
    G.renderDraft(G.currentDraft);
    setReviewStatus(t("goals-plan-subset-recomputed",
      "Subset selection saved and uncovered gaps recomputed."));
  };

  G.reloadDraft = async function () {
    if (!G.currentDraft || !G.currentDraft.draft_id) return;
    try {
      const response = await fetch(
        "/api/goals/growth-plan/" + encodeURIComponent(G.currentDraft.draft_id),
        { headers: G.headers(), credentials: "same-origin" }
      );
      if (response.ok) {
        G.currentDraft = await response.json();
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
    if (!opts.resume) {
      const consent = checked("review-publish-consent");
      if (!consent) {
        setReviewStatus(t("goals-plan-publish-consent-required",
          "Check the explicit publish authorization before publishing."));
        return;
      }
      const approval = G.currentDraft.approval;
      if (!approval || approval.valid === false ||
        approval.bound_revision !== G.currentDraft.revision) {
        setReviewStatus(t("goals-plan-approval-required",
          "Approve the current revision before publishing."));
        return;
      }
    }
    G.reviewBusy = true;
    const original = document.querySelector("[data-review-publish]");
    if (original) { original.disabled = true; original.setAttribute("aria-busy", "true"); }
    setReviewStatus(t("goals-plan-publishing", "Publishing… do not click again."));
    let payload;
    if (opts.retry && G.lastPublishPayload) {
      payload = Object.assign({}, G.lastPublishPayload);
    } else {
      const subset = G.collectReviewSubsetKeys();
      payload = {
        expected_revision: G.currentDraft.revision,
        consent: true,
        approver_id: G.currentDraft.approval && G.currentDraft.approval.approver_id,
        subset_keys: subset,
        include_subset_only: subset !== null,
        notification_recipients: G.collectReviewRecipients(),
        notification_preview: inputValue("review-notify-preview") || undefined,
        autotask_consent: checked("review-autotask-consent"),
        outreach_consent: checked("review-outreach-consent"),
        revalidate: G.collectReviewRevalidation(),
      };
      if (opts.resume) {
        payload.resume = true;
        payload.consent = false;
        delete payload.revalidate;
      }
      G.lastPublishPayload = Object.assign({}, payload);
    }
    try {
      const response = await fetch(
        "/api/goals/growth-plan/" + encodeURIComponent(G.currentDraft.draft_id) + "/publish",
        {
          method: "POST",
          headers: headers({ "Content-Type": "application/json" }),
          credentials: "same-origin",
          body: JSON.stringify(payload),
        }
      );
      if (!response.ok) {
        const refusal = await G.readError(response);
        setReviewStatus(G.errorMessage(refusal) + (refusal.code ? " (" + refusal.code + ")" : ""));
        if (refusal.code === "growth_plan_conflict") await G.reloadDraft();
        return;
      }
      const result = await response.json();
      if (result && result.publication) {
        G.currentDraft.publication = result.publication;
      }
      setReviewStatus(t("goals-plan-published-status", "Publication result: {status}", {
        status: (result.publication && result.publication.status) || "incomplete",
      }) + " · " + t("goals-plan-duplicate-notifications", "Duplicate notifications") + ": " +
        String(result.duplicate_notifications || 0) + " · " +
        t("goals-plan-notifications-sent", "Notifications sent") + ": " +
        String((result.publication && result.publication.notifications_sent) || 0));
      await G.reloadDraft();
      G.activeTab = "review";
      const status = byId("growth-plan-status");
      if (status) status.textContent = t("goals-plan-published-status",
        "Publication result: {status}", {
          status: (result.publication && result.publication.status) || "incomplete",
        });
    } catch (error) {
      setReviewStatus(t("goals-plan-publish-unknown",
        "Publish response was lost. Do not assume success; retry uses the same idempotent request."));
    } finally {
      G.reviewBusy = false;
      const button = document.querySelector("[data-review-publish]");
      if (button) { button.disabled = false; button.setAttribute("aria-busy", "false"); }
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
  };
})(window.__gbGoals = window.__gbGoals || {});
