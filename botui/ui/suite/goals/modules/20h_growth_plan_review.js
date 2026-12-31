// #4297 — one review page: financials, tree, owners, work, diff, notifications, approval/publish.
(function (app) {
  "use strict";

  const { t, escapeHtml } = app;
  const G = window.__gbGoalsGrowthPlan = window.__gbGoalsGrowthPlan || {};

  function money(value, currency) {
    if (value == null || value === "") return t("goals-plan-not-provided", "Not provided");
    return String(value) + (currency ? " " + currency : "");
  }

  function actionBadge(action) {
    const text = String(action || "created");
    return '<span class="growth-plan-badge" data-diff-action="' + escapeHtml(text) + '">' +
      escapeHtml(t("goals-plan-action-" + text, text)) + "</span>";
  }

  G.reviewDrillHref = function (row, draft) {
    const raw = String((row && (row.drill_down || row.deep_link)) || "");
    if (/^(app:\/\/|\/|#)/.test(raw)) return raw;
    if (raw.indexOf("tasks:") === 0) {
      const key = raw.slice(6);
      const work = (draft.work_items || []).find(function (item) {
        return String(item.item_key) === key;
      });
      const id = work && (work.linked_task_id || work.stable_task_id);
      return id ? "app://tasks?task_id=" + id : "app://tasks";
    }
    if (raw.indexOf("goals:") === 0) {
      return row && row.linked_id ? "app://goals?okr_id=" + row.linked_id : "app://goals?tab=growth-plan";
    }
    if (raw.indexOf("project:") === 0) {
      return row && row.linked_id ? "app://project?project_id=" + row.linked_id : "app://project";
    }
    if (row && row.linked_id) {
      if (row.app === "tasks") return "app://tasks?task_id=" + row.linked_id;
      if (row.app === "project") return "app://project?project_id=" + row.linked_id;
      if (row.app === "goals") return "app://goals?okr_id=" + row.linked_id;
    }
    return "app://goals?tab=growth-plan";
  };

  function diffRowsHtml(rows, draft) {
    if (!rows || !rows.length) {
      return '<p class="form-help">' + escapeHtml(t("goals-plan-none", "None")) + "</p>";
    }
    let html = '<div class="growth-plan-list">';
    rows.forEach(function (row) {
      html += '<div class="growth-plan-row" data-review-diff-row="' +
        escapeHtml(String(row.item_key || "")) + '" data-review-diff-app="' +
        escapeHtml(String(row.app || "")) + '" data-review-diff-included="' +
        (row.included === false ? "false" : "true") + '">' +
        actionBadge(row.action) + '<strong>' + escapeHtml(String(row.title || row.item_key || "")) +
        "</strong>" +
        '<p class="form-help">' + escapeHtml(String(row.detail || "")) + "</p>" +
        '<a href="' + escapeHtml(G.reviewDrillHref(row, draft)) + '" data-review-drill="' +
        escapeHtml(String(row.drill_down || "")) + '">' +
        escapeHtml(t("goals-plan-drill-down", "Drill down")) + "</a>" +
        '<span class="form-help">' + escapeHtml(t("goals-plan-item-key", "Item")) + ": " +
        escapeHtml(String(row.item_key || "")) +
        (row.linked_id ? " · " + escapeHtml(t("goals-plan-linked-id", "Linked record")) + ": " +
          escapeHtml(String(row.linked_id)) : "") + "</span></div>";
    });
    return html + "</div>";
  }

  function notificationPreviewHtml(list) {
    const items = Array.isArray(list) ? list : [];
    if (!items.length) {
      return '<p class="form-help" data-no-notifications>' +
        escapeHtml(t("goals-plan-no-notifications", "No notification preview yet.")) + "</p>";
    }
    return items.map(function (item) {
      return '<div class="growth-plan-row" data-notification-preview="' +
        escapeHtml(String(item.item_key || "")) + '">' +
        "<strong>" + escapeHtml(t("goals-plan-recipients", "Recipients")) + ":</strong> " +
        escapeHtml((item.recipient_names || []).join(", ") ||
          (item.recipient_ids || []).join(", ") || t("goals-plan-none", "None")) +
        "<p>" + escapeHtml(String(item.content_preview || "")) + "</p>" +
        '<p class="form-help">' + escapeHtml(t("goals-plan-separate-consent",
          "Separate consent required")) + ": " +
        (item.separate_consent_required ? t("goals-plan-yes", "Yes") : t("goals-plan-no", "No")) +
        " · " + escapeHtml(t("goals-plan-send-authorized", "Send authorized")) + ": " +
        (item.send_authorized ? t("goals-plan-yes", "Yes") : t("goals-plan-no", "No")) +
        " · " + escapeHtml(t("goals-plan-outreach-authorized", "Outreach authorized")) + ": " +
        (item.outreach_authorized ? t("goals-plan-yes", "Yes") : t("goals-plan-no", "No")) +
        " · " + escapeHtml(t("goals-plan-sent", "Sent")) + ": " +
        (item.sent ? t("goals-plan-yes", "Yes") : t("goals-plan-no", "No")) + "</p></div>";
    }).join("");
  }

  function recipientOptions(draft) {
    const units = draft.org_units || [];
    const seen = {};
    let html = "";
    units.forEach(function (unit) {
      if (!unit.lead_user_id || seen[String(unit.lead_user_id)]) return;
      seen[String(unit.lead_user_id)] = true;
      html += '<label class="growth-plan-check"><input type="checkbox" data-notify-recipient="' +
        escapeHtml(String(unit.lead_user_id)) + '" /> ' +
        escapeHtml(String(unit.lead_name || unit.lead_user_id)) + " — " +
        escapeHtml(String(unit.name || "")) + "</label>";
    });
    if (!html) {
      html = '<p class="form-help">' + escapeHtml(t("goals-plan-no-lead-recipients",
        "No org-unit leads available; add recipient user IDs below.")) + "</p>";
    }
    return html;
  }

  function revenueSummaryHtml(review) {
    const rev = review.revenue || {};
    const rec = review.contribution_reconciliation || {};
    return '<section class="growth-plan-section" data-review-financials><h3>' +
      escapeHtml(t("goals-plan-financial-calculation", "Financial calculation")) + "</h3>" +
      '<p class="growth-plan-notice" data-financial-calculation>' +
      escapeHtml(String(review.financial_calculation || "")) + "</p>" +
      '<dl class="growth-plan-summary">' +
      G.summaryRow(t("goals-plan-baseline", "Baseline"), money(rev.baseline && rev.baseline.amount, rev.currency)) +
      G.summaryRow(t("goals-plan-target", "Target"),
        money(rev.absolute_target && rev.absolute_target.amount, rev.currency)) +
      G.summaryRow(t("goals-plan-change", "Relative change"), G.humanValue(rev.requested_relative_change)) +
      G.summaryRow(t("goals-plan-target-delta", "Approved delta"), money(rec.approved_delta, rev.currency)) +
      G.summaryRow(t("goals-plan-allocated", "Allocated incremental"),
        money(rec.allocated_incremental, rev.currency)) +
      G.summaryRow(t("goals-plan-uncovered", "Uncovered"), money(rec.uncovered, rev.currency)) +
      G.summaryRow(t("goals-plan-overallocated", "Over-allocated"), money(rec.over_allocated, rev.currency)) +
      G.summaryRow(t("goals-plan-plan-hash", "Plan hash"), escapeHtml(String(review.plan_hash || ""))) +
      "</dl></section>";
  }

  function treeHtml(units) {
    const list = Array.isArray(units) ? units : [];
    if (!list.length) {
      return '<p class="form-help" data-review-no-units>' +
        escapeHtml(t("goals-plan-no-org-units",
          "No authorized org units were returned. Departments cannot be proposed and accountability is missing.")) +
        "</p>";
    }
    return '<ul class="growth-plan-tree" data-review-department-tree>' + list.map(function (unit) {
      return '<li data-review-unit="' + escapeHtml(String(unit.id || "")) + '">' +
        escapeHtml(String(unit.name || "")) + " (" + escapeHtml(String(unit.kind || "")) + ")" +
        (unit.lead_name ? " — " + escapeHtml(String(unit.lead_name)) : "") +
        (unit.included === false ? " — " + escapeHtml(t("goals-plan-excluded-unit", "Excluded")) : "") +
        (unit.restricted ? " — " + escapeHtml(t("goals-plan-restricted-unit", "Restricted")) : "") +
        "</li>";
    }).join("") + "</ul>";
  }

  function ownersHtml(rows) {
    const list = Array.isArray(rows) ? rows : [];
    if (!list.length) return '<p class="form-help">' + escapeHtml(t("goals-plan-none", "None")) + "</p>";
    return '<div class="growth-plan-list" data-review-owners>' + list.map(function (row) {
      return '<div class="growth-plan-row"' +
        (row.missing_accountability || !row.owner_id ? ' data-review-owner-missing="true"' : "") + ">" +
        "<strong>" + escapeHtml(String(row.unit_name || "")) + "</strong>" +
        "<span>" + (row.owner_id ? escapeHtml(String(row.owner_name || row.owner_id))
          : '<span class="growth-plan-missing">' +
            escapeHtml(t("goals-plan-owner-missing", "Missing accountable owner")) +
            (row.reason ? " (" + escapeHtml(String(row.reason)) + ")" : "") + "</span>") + "</span></div>";
    }).join("") + "</div>";
  }

  function plannedHtml(projects, draft) {
    const list = Array.isArray(projects) ? projects : [];
    if (!list.length) return '<p class="form-help">' + escapeHtml(t("goals-plan-none", "None")) + "</p>";
    let html = '<div class="growth-plan-list" data-review-planned-projects>';
    list.forEach(function (item) {
      const link = G.initiativeProjectLink(item, draft) || (G.initiativeLinks && G.initiativeLinks(draft).goals_return_link);
      html += '<div class="growth-plan-row" data-review-project="' +
        escapeHtml(String(item.item_key || "")) + '" data-review-project-included="' +
        (item.included === false ? "false" : "true") + '">' +
        "<strong>" + escapeHtml(String(item.title || "")) + "</strong>" +
        ' <span class="growth-plan-badge">' + escapeHtml(String(item.kind || "")) + "</span>" +
        '<p class="form-help">' + escapeHtml(String(item.why_needed || "")) + "</p>" +
        "<span>" + escapeHtml(t("goals-plan-owner", "Accountable owner")) + ": " +
        escapeHtml(String(item.accountable_sponsor_id || t("goals-plan-owner-missing", "Missing accountable owner"))) +
        " · " + escapeHtml(t("goals-plan-when", "When it contributes")) + ": " +
        escapeHtml([item.start_date, item.finish_date].filter(Boolean).join(" → ") ||
          t("goals-plan-not-provided", "Not provided")) + "</span>" +
        '<p class="form-help">' + escapeHtml(t("goals-plan-reused-work", "Reused work")) + ": " +
        (item.existing_project_id ? escapeHtml(String(item.existing_project_id)) :
          t("goals-plan-no", "No")) + " · " + escapeHtml(t("goals-plan-budget", "Cost to start")) + ": " +
        escapeHtml(String(item.budget == null || item.budget === "" ? t("goals-plan-not-provided", "Not provided")
          : item.budget)) + "</p>" +
        (item.infeasible_reason ? '<p class="growth-plan-warning">' +
          escapeHtml(String(item.infeasible_reason)) + "</p>" : "") +
        (link ? '<a href="' + escapeHtml(String(link)) + '">' + escapeHtml(t("goals-plan-drill-down", "Drill down")) +
        "</a>" : "") + "</div>";
    });
    return html + "</div>";
  }

  function tasksHtml(tasks, draft) {
    const list = Array.isArray(tasks) ? tasks : [];
    if (!list.length) return '<p class="form-help">' + escapeHtml(t("goals-plan-none", "None")) + "</p>";
    return '<div class="growth-plan-list" data-review-tasks>' + list.map(function (item) {
      const id = item.linked_task_id || item.stable_task_id;
      return '<div class="growth-plan-row" data-review-task="' + escapeHtml(String(item.item_key || "")) + '">' +
        "<strong>" + escapeHtml(String(item.title || "")) + "</strong>" +
        '<span>' + escapeHtml(t("goals-plan-owner", "Accountable owner")) + ": " +
        escapeHtml(String(item.accountable_owner_id || item.unassigned_reason ||
          t("goals-plan-unassigned", "Unassigned"))) + " · " +
        escapeHtml(t("goals-plan-effort-hours", "Effort (hours)")) + ": " +
        escapeHtml(String(item.effort_hours == null ? "" : item.effort_hours)) + " · " +
        escapeHtml(t("goals-plan-deadline", "Deadline")) + ": " +
        escapeHtml(String(item.due_date || t("goals-plan-not-provided", "Not provided"))) + "</span>" +
        (item.unassigned_reason ? '<p class="growth-plan-warning">' +
          escapeHtml(String(item.unassigned_reason)) + "</p>" : "") +
        '<a href="' + escapeHtml(id ? "app://tasks?task_id=" + id : "app://tasks") +
        '" data-review-task-link="' + escapeHtml(String(id || "")) + '">' +
        escapeHtml(t("goals-plan-open-task", "Open task")) + "</a></div>";
    }).join("") + "</div>";
  }

  function deadlinesHtml(rows) {
    const list = Array.isArray(rows) ? rows : [];
    if (!list.length) return '<p class="form-help">' + escapeHtml(t("goals-plan-none", "None")) + "</p>";
    return '<div class="growth-plan-table-wrap"><table class="growth-plan-table" data-review-deadlines>' +
      "<thead><tr><th>" + escapeHtml(t("goals-plan-item", "Item")) + "</th><th>" +
      escapeHtml(t("goals-plan-app", "App")) + "</th><th>" +
      escapeHtml(t("goals-plan-deadline", "Deadline")) + "</th><th>" +
      escapeHtml(t("goals-plan-owner", "Accountable owner")) + "</th></tr></thead><tbody>" +
      list.map(function (row) {
        return "<tr><td>" + escapeHtml(String(row.title || row.item_key || "")) + "</td><td>" +
          escapeHtml(String(row.app || "")) + "</td><td>" +
          escapeHtml(String(row.due_date || t("goals-plan-not-provided", "Not provided"))) + "</td><td>" +
          escapeHtml(String(row.owner_id || t("goals-plan-unassigned", "Unassigned"))) + "</td></tr>";
      }).join("") + "</tbody></table></div>";
  }

  function capacityHtml(rows) {
    const list = Array.isArray(rows) ? rows : [];
    if (!list.length) return '<p class="form-help" data-review-unfilled-empty>' +
      escapeHtml(t("goals-plan-none", "None")) + "</p>";
    return '<ul class="growth-plan-detail-list" data-review-unfilled-capacity>' + list.map(function (row) {
      return "<li>" + escapeHtml(String(row.work_item_key || "")) + " — " +
        escapeHtml(String(row.hours == null ? "" : row.hours)) + "h — " +
        escapeHtml(String(row.reason || "")) + " (" + escapeHtml(String(row.queue || "")) + ")</li>";
    }).join("") + "</ul>";
  }

  function costsHtml(rows) {
    const list = Array.isArray(rows) ? rows : [];
    if (!list.length) return '<p class="form-help">' + escapeHtml(t("goals-plan-none", "None")) + "</p>";
    return '<ul class="growth-plan-detail-list" data-review-estimated-costs>' + list.map(function (row) {
      return "<li>" + escapeHtml(String(row.label || row.item_key || "")) + " — " +
        escapeHtml(String(row.amount || "")) + " " + escapeHtml(String(row.currency || "")) +
        " — " + escapeHtml(String(row.assumption || "")) + "</li>";
    }).join("") + "</ul>";
  }

  function diffByAppHtml(review, draft) {
    const grouped = review.diff_by_app || {};
    const apps = Object.keys(grouped);
    if (!apps.length) {
      return '<p class="form-help">' + escapeHtml(t("goals-plan-none", "None")) + "</p>";
    }
    return apps.map(function (appName) {
      return '<details class="growth-plan-diff-app" data-review-diff-app-group="' +
        escapeHtml(appName) + '" open><summary>' + escapeHtml(appName) +
        " (" + String((grouped[appName] || []).length) + ")</summary>" +
        diffRowsHtml(grouped[appName], draft) + "</details>";
    }).join("");
  }

  function approvalHtml(review) {
    const approval = review.approval;
    if (!approval) {
      return '<p class="form-help" data-review-no-approval>' +
        escapeHtml(t("goals-plan-no-approval", "No approval is bound to this revision yet.")) + "</p>";
    }
    const currentRevision = review.revision != null ? review.revision : null;
    const stale = approval.valid === false ||
      (currentRevision != null && Number(approval.bound_revision) !== Number(currentRevision));
    let html = '<div class="growth-plan-row" data-review-approval data-approval-valid="' +
      (approval.valid ? "true" : "false") + '">' +
      '<dl class="growth-plan-summary">' +
      G.summaryRow(t("goals-plan-bound-revision", "Bound revision"), String(approval.bound_revision)) +
      (currentRevision != null ? G.summaryRow(t("goals-plan-revision", "Revision"), String(currentRevision)) : "") +
      G.summaryRow(t("goals-plan-approver", "Approver"),
        escapeHtml(String(approval.approver_id || "") + " (" + String(approval.approver_role || "") + ")")) +
      G.summaryRow(t("goals-plan-approved-at", "Approved at"), G.humanValue(approval.approved_at)) +
      G.summaryRow(t("goals-plan-plan-hash", "Plan hash"), escapeHtml(String(approval.plan_hash || ""))) +
      G.summaryRow(t("goals-plan-diff-hash", "Diff hash"), escapeHtml(String(approval.diff_hash || ""))) +
      G.summaryRow(t("goals-plan-approval-valid", "Approval valid"),
        stale ? t("goals-plan-no", "No") : t("goals-plan-yes", "Yes")) +
      G.summaryRow(t("goals-plan-invalidated-reason", "Invalidated reason"),
        escapeHtml(String(approval.invalidated_reason || t("goals-plan-none", "None")))) +
      G.summaryRow(t("goals-plan-approval-note", "Note"), G.humanValue(approval.note)) +
      "</dl>";
    if (stale) {
      html += '<p class="growth-plan-warning" data-approval-stale-difference>' +
        escapeHtml(t("goals-plan-revalidation-failed",
          "Approval revalidation failed ({reason}). Reapprove the current revision.", {
            reason: String(approval.invalidated_reason || "plan_diff_changed"),
          })) +
        (currentRevision != null ? " (" +
          escapeHtml(String(approval.bound_revision)) + " ≠ " +
          escapeHtml(String(currentRevision)) + ")" : "") + "</p>";
    }
    return html + "</div>";
  }

  function consentHtml(history) {
    const rows = Array.isArray(history) ? history : [];
    if (!rows.length) return '<p class="form-help">' + escapeHtml(t("goals-plan-none", "None")) + "</p>";
    return '<div class="growth-plan-list" data-review-consent-history>' + rows.map(function (row) {
      return '<div class="growth-plan-row" data-consent-kind="' + escapeHtml(String(row.kind || "")) + '"' +
        ' data-consent-implies="' + (row.implies_consent ? "true" : "false") + '">' +
        "<strong>" + escapeHtml(String(row.kind || "")) + "</strong> · rev " +
        escapeHtml(String(row.revision == null ? "" : row.revision)) + " · " +
        escapeHtml(String(row.actor_role || "")) + " · " + escapeHtml(String(row.actor_id || "")) +
        '<p class="form-help">' + escapeHtml(String(row.at || "")) +
        (row.note ? " — " + escapeHtml(String(row.note)) : "") +
        " · " + escapeHtml(row.implies_consent ? t("goals-plan-consent-implied", "Implies consent")
          : t("goals-plan-consent-not-implied", "Does not imply consent")) + "</p></div>";
    }).join("") + "</div>";
  }

  function publicationHtml(pub, draft) {
    if (!pub || pub.status === "not_started") {
      return '<p class="form-help" data-review-publication="not_started">' +
        escapeHtml(t("goals-plan-publication-not-started", "Not published yet.")) + "</p>";
    }
    const items = Array.isArray(pub.items) ? pub.items : [];
    const failed = items.filter(function (item) {
      return item && item.status !== "created" && item.status !== "reused" && item.status !== "skipped";
    });
    let html = '<div data-review-publication="' + escapeHtml(String(pub.status || "")) + '">' +
      '<dl class="growth-plan-summary">' +
      G.summaryRow(t("goals-plan-publication-status", "Publication status"),
        escapeHtml(String(pub.status || ""))) +
      G.summaryRow(t("goals-plan-publication-revision", "Revision"), String(pub.revision == null ? "" : pub.revision)) +
      G.summaryRow(t("goals-plan-incomplete", "Incomplete"),
        pub.incomplete ? t("goals-plan-yes", "Yes") : t("goals-plan-no", "No")) +
      G.summaryRow(t("goals-plan-resumable-action", "Resumable action"),
        escapeHtml(String(pub.resumable_action || t("goals-plan-none", "None")))) +
      G.summaryRow(t("goals-plan-notifications-sent", "Notifications sent"), String(pub.notifications_sent || 0)) +
      G.summaryRow(t("goals-plan-cancelled", "Cancelled"),
        pub.cancelled ? t("goals-plan-yes", "Yes") : t("goals-plan-no", "No")) +
      "</dl>";
    if (pub.status === "partial" || pub.status === "incomplete") {
      html += '<p class="growth-plan-warning" data-partial-coverage-warning>' +
        escapeHtml(t("goals-plan-partial-warning",
          "Partial coverage: this publication is not the full plan; uncovered gaps remain.")) + "</p>";
    }
    if (failed.length || pub.status === "incomplete") {
      html += '<p class="growth-plan-warning" data-publication-failed-count="' + failed.length + '">' +
        escapeHtml(t("goals-plan-publication-incomplete-detail",
          "Publication incomplete: {failed} item(s) failed. Retry or resume only the missing work; existing records are kept.",
          { failed: failed.length })) + "</p>";
      if (failed.length) {
        html += '<ul class="growth-plan-detail-list" data-publication-failures>' +
          failed.slice(0, 25).map(function (item) {
            return '<li data-publication-failed-item="' + escapeHtml(String(item.item_key || "")) +
              '" data-publication-failed-app="' + escapeHtml(String(item.app || "")) + '">' +
              escapeHtml(String(item.title || item.item_key || "")) + " (" +
              escapeHtml(String(item.app || "")) + ") — " +
              escapeHtml(String(item.error || item.status || "failed")) + "</li>";
          }).join("") + "</ul>";
      }
    }
    if (pub.cancelled) {
      html += '<p class="growth-plan-warning" data-publication-cancelled-note>' +
        escapeHtml(t("goals-plan-publication-cancelled-note",
          "Publication cancelled. Existing live records are kept; nothing further will be sent or created.")) + "</p>";
    }
    if (items.length) {
      html += '<div class="growth-plan-table-wrap"><table class="growth-plan-table" data-review-publication-items>' +
        "<thead><tr><th>" + escapeHtml(t("goals-plan-item", "Item")) + "</th><th>" +
        escapeHtml(t("goals-plan-app", "App")) + "</th><th>" +
        escapeHtml(t("goals-plan-publication-status", "Publication status")) + "</th><th>" +
        escapeHtml(t("goals-plan-created-id", "Created ID")) + "</th><th>" +
        escapeHtml(t("goals-plan-attempts", "Attempts")) + "</th></tr></thead><tbody>";
      items.forEach(function (item) {
        html += "<tr><td>" + escapeHtml(String(item.title || item.item_key || "")) + "</td><td>" +
          escapeHtml(String(item.app || "")) + "</td><td>" + escapeHtml(String(item.status || "")) +
          (item.error ? " (" + escapeHtml(String(item.error)) + ")" : "") + "</td><td>" +
          escapeHtml(String(item.created_id || t("goals-plan-none", "None"))) + "</td><td>" +
          String(item.attempts || 0) + "</td></tr>";
      });
      html += "</tbody></table></div>";
    }
    return html + "</div>";
  }

  G.reviewHtml = function (draft) {
    const review = draft.review || {};
    const canEdit = G.canEditDraft(draft);
    const currency = (review.revenue && review.revenue.currency) || draft.currency || "";
    let html = '<div class="growth-plan-review" data-review-panel>' +
      '<div class="form-actions">' +
      (canEdit ? '<button type="button" class="btn-secondary" data-review-refresh>' +
      escapeHtml(t("goals-plan-refresh-review", "Refresh review")) + "</button>" : "") +
      '<span class="form-help" data-review-role>' +
      escapeHtml(canEdit ? t("goals-plan-role-edit", "Your role can edit this plan.")
        : t("goals-plan-role-readonly", "Read-only role: editing, approval and publishing are disabled.")) +
      "</span></div>" +
      '<div id="growth-plan-review-status" class="status-text" role="status" aria-live="polite"></div>';
    if (review.restricted_finance) {
      html += '<p class="growth-plan-notice" data-restricted-finance>' +
        escapeHtml(t("goals-plan-restricted-finance-note",
          "Restricted financial detail is hidden for your role.")) + "</p>";
    }
    html += revenueSummaryHtml(review);
    html += '<section class="growth-plan-section"><h3>' +
      escapeHtml(t("goals-plan-department-tree", "Department tree")) + "</h3>" +
      treeHtml(review.department_tree) +
      '<h4>' + escapeHtml(t("goals-plan-accountability", "Accountability and managers")) + "</h4>" +
      ownersHtml(review.owners) + "</section>";
    html += '<section class="growth-plan-section"><h3>' +
      escapeHtml(t("goals-plan-planned-projects", "Planned projects")) + "</h3>" +
      plannedHtml(review.planned_projects, draft) +
      '<h4>' + escapeHtml(t("goals-plan-reused-work", "Reused work")) + "</h4>" +
      diffRowsHtml(review.reused_work, draft) + "</section>";
    html += '<section class="growth-plan-section"><h3>' +
      escapeHtml(t("goals-plan-work-items", "Work items and assignments")) + "</h3>" +
      tasksHtml(review.tasks, draft) +
      '<h4>' + escapeHtml(t("goals-plan-deadlines", "Deadlines")) + "</h4>" +
      deadlinesHtml(review.deadlines) +
      '<h4>' + escapeHtml(t("goals-plan-unfilled-capacity", "Unfilled capacity")) + "</h4>" +
      capacityHtml(review.unfilled_capacity) +
      '<h4>' + escapeHtml(t("goals-plan-estimated-costs", "Estimated costs")) + "</h4>" +
      costsHtml(review.estimated_costs) + "</section>";
    html += '<section class="growth-plan-section" data-review-diff><h3>' +
      escapeHtml(t("goals-plan-diff-by-app", "Created, changed, unchanged and excluded records by app")) +
      "</h3>" + diffByAppHtml(review, draft) + "</section>";
    html += (G.reviewControlsHtml ? G.reviewControlsHtml(draft, review, canEdit, currency) : "");
    html += '<section class="growth-plan-section"><h3>' +
      escapeHtml(t("goals-plan-publication", "Publication")) + "</h3>" +
      publicationHtml(draft.publication, draft) + "</section>";
    html += '<section class="growth-plan-section"><h3>' +
      escapeHtml(t("goals-plan-consent-history", "Consent history")) + "</h3>" +
      consentHtml(review.consent_history || draft.consent_history) + "</section>";
    return html + "</div>";
  };

  G.notificationPreviewHtml = notificationPreviewHtml;
  G.approvalHtml = approvalHtml;
  G.recipientOptions = recipientOptions;
})(window.__gbGoals = window.__gbGoals || {});
