// #4280 — pure view rendering for the approved commitment panel.
(function (app) {
  "use strict";

  function tr(key, fallback, params) {
    var value = "";
    try {
      value = typeof app.t === "function" ? app.t(key, fallback, params) : "";
    } catch (error) {
      value = "";
    }
    var text = value == null ? "" : String(value).trim();
    return text && text !== key ? text : (fallback == null ? "" : String(fallback));
  }

  function esc(value) {
    return typeof app.escapeHtml === "function"
      ? app.escapeHtml(value)
      : String(value == null ? "" : value);
  }

  function num(value) {
    if (value === null || value === undefined || value === "") {
      return tr("goals-commitment-none", "—");
    }
    var n = Number(value);
    if (!Number.isFinite(n)) return String(value);
    return String(Math.round(n * 10000) / 10000);
  }

  function pct(value) {
    if (value === null || value === undefined || value === "") return "—";
    var n = Number(value);
    if (!Number.isFinite(n)) return String(value);
    return Math.round(n * 10000) / 100 + "%";
  }

  function dateText(value) {
    if (!value) return tr("goals-commitment-none", "—");
    if (typeof app.formatDate === "function") {
      var formatted = app.formatDate(value);
      if (formatted) return String(formatted);
    }
    return String(value);
  }

  function directionLabel(value) {
    return String(value) === "lower_is_better"
      ? tr("goals-commitment-direction-lower", "Lower is better")
      : tr("goals-commitment-direction-higher", "Higher is better");
  }

  function valueText(field, definition) {
    if (!definition) return tr("goals-commitment-none", "—");
    if (field === "baseline") return num(definition.baseline);
    if (field === "target_value") return num(definition.target_value);
    if (field === "unit") return definition.unit ? String(definition.unit) : tr("goals-commitment-none", "—");
    if (field === "measurement_method") return String(definition.measurement_method || "—");
    if (field === "direction") return directionLabel(definition.direction);
    if (field === "tolerance") return num(definition.tolerance);
    if (field === "weight") return num(definition.weight);
    if (field === "deadline") return dateText(definition.deadline);
    if (field === "owner_id") return definition.owner_id ? String(definition.owner_id) : "—";
    if (field === "evidence_source") return definition.evidence_source ? String(definition.evidence_source) : "—";
    if (field === "project_revision") return definition.project_revision ? String(definition.project_revision) : "—";
    return "—";
  }

  function comparisonHtml(data) {
    var fields = [
      ["baseline", "goals-commitment-field-baseline", "Baseline"],
      ["target_value", "goals-commitment-field-target", "Target"],
      ["unit", "goals-commitment-field-unit", "Unit"],
      ["measurement_method", "goals-commitment-field-method", "Measurement method"],
      ["direction", "goals-commitment-field-direction", "Direction"],
      ["tolerance", "goals-commitment-field-tolerance", "Tolerance"],
      ["weight", "goals-commitment-field-weight", "Weight"],
      ["deadline", "goals-commitment-field-deadline", "Deadline"],
      ["owner_id", "goals-commitment-field-owner", "Owner"],
      ["evidence_source", "goals-commitment-field-evidence-source", "Evidence source"],
      ["project_revision", "goals-commitment-field-project-revision", "Linked project revision"],
    ];
    var rows = fields.map(function (entry) {
      return "<tr><th scope=\"row\">" + esc(tr(entry[1], entry[2])) + "</th>" +
        "<td data-commitment-original>" + esc(valueText(entry[0], data.original)) + "</td>" +
        "<td data-commitment-approved>" + esc(valueText(entry[0], data.approved)) + "</td>" +
        "<td data-commitment-current>" + esc(valueText(entry[0], data.current)) + "</td></tr>";
    }).join("");
    var scores = '<div class="goals-commitment-scores">' +
      '<div class="goals-commitment-score"><span>' +
      esc(tr("goals-commitment-original-score", "Original score")) + "</span><strong>" +
      esc(pct(data.original_score)) + "</strong></div>" +
      '<div class="goals-commitment-score"><span>' +
      esc(tr("goals-commitment-approved-score", "Approved score")) + "</span><strong>" +
      esc(pct(data.approved_score)) + "</strong></div>" +
      '<div class="goals-commitment-score"><span>' +
      esc(tr("goals-commitment-measurement-improvement", "Measurement improvement")) + "</span><strong>" +
      esc(pct(data.measurement_improvement)) + "</strong></div>" +
      '<div class="goals-commitment-score"><span>' +
      esc(tr("goals-commitment-target-change-effect", "Target change effect")) + "</span><strong>" +
      esc(pct(data.target_change_effect)) + "</strong></div></div>";
    var extras = "";
    if (data.manual_override !== null && data.manual_override !== undefined) {
      extras += '<p class="detail-hint">' +
        esc(tr("goals-commitment-manual-override-preserved", "Manual override preserved: { $value }%", {
          value: Math.round(Number(data.manual_override) * 10000) / 100,
        })) + (data.manual_override_reason ? " — " + esc(data.manual_override_reason) : "") +
        "</p>";
    }
    if (data.pinned_grade !== null && data.pinned_grade !== undefined) {
      extras += '<p class="detail-hint">' +
        esc(tr("goals-commitment-pinned-grade", "Pinned grade preserved: { $value }%", {
          value: Math.round(Number(data.pinned_grade) * 10000) / 100,
        })) + "</p>";
    }
    return scores +
      '<table class="goals-commitment-table"><thead><tr>' +
      "<th></th><th>" + esc(tr("goals-commitment-original", "Original")) + "</th>" +
      "<th>" + esc(tr("goals-commitment-approved-col", "Approved")) + "</th>" +
      "<th>" + esc(tr("goals-commitment-current", "Current")) + "</th>" +
      "</tr></thead><tbody>" + rows + "</tbody></table>" + extras;
  }

  function previewHtml(preview) {
    if (!preview) return "";
    var parent = "";
    if (preview.parent_rollup) {
      parent = '<p data-commitment-parent>' +
        esc(preview.parent_rollup.parent_title) + " · " +
        esc(tr("goals-commitment-parent-value", "{ $before }% → { $after }%", {
          before: Math.round(preview.parent_rollup.before_progress * 100) / 100,
          after: Math.round(preview.parent_rollup.after_progress * 100) / 100,
        })) + "</p>";
    } else {
      parent = '<p class="detail-hint">' +
        esc(tr("goals-commitment-parent-none", "No affected parent rollup.")) + "</p>";
    }
    var links = preview.milestone_links && preview.milestone_links.length
      ? '<ul class="kr-history-list">' + preview.milestone_links.map(function (link) {
          return '<li>' + esc(link.kind) + " · " + esc(link.title || link.id) + "</li>";
        }).join("") + "</ul>"
      : '<p class="detail-hint">' + esc(tr("goals-commitment-no-links", "No linked milestones.")) + "</p>";
    var due = preview.due_dates;
    var dueText = due && due.changed
      ? tr("goals-commitment-due-change", "Current { $before }, proposed { $after }", {
          before: dateText(due.current_due_date),
          after: dateText(due.proposed_due_date),
        })
      : tr("goals-commitment-due-same", "Unchanged: { $date }", {
          date: dateText(due ? due.current_due_date : null),
        });
    var impact = preview.reporting_impact || {};
    var impactText = impact.period_closed
      ? tr("goals-commitment-closed-period", "Closed period — historical grade and manual override are preserved.")
      : tr("goals-commitment-open-period", "Open period — the approved grade is recomputed.");
    var overrideLine = impact.manual_override_preserved && impact.manual_override !== null &&
      impact.manual_override !== undefined
      ? '<p class="detail-hint">' + esc(tr("goals-commitment-manual-override-preserved",
          "Manual override preserved: { $value }%", {
            value: Math.round(Number(impact.manual_override) * 10000) / 100,
          })) + (impact.manual_override_reason ? " — " + esc(impact.manual_override_reason) : "") +
        "</p>"
      : "";
    return '<div class="goals-commitment-section" data-commitment-preview>' +
      "<h4>" + esc(tr("goals-commitment-preview-title", "Preview")) + "</h4>" +
      '<div class="goals-commitment-scores">' +
      '<div class="goals-commitment-score"><span>' +
      esc(tr("goals-commitment-grade-original", "Grade under original definition")) +
      "</span><strong>" + esc(pct(preview.grade_under_original)) + "</strong></div>" +
      '<div class="goals-commitment-score"><span>' +
      esc(tr("goals-commitment-grade-proposed", "Grade under proposed definition")) +
      "</span><strong>" + esc(pct(preview.grade_under_proposed)) + "</strong></div>" +
      '<div class="goals-commitment-score"><span>' +
      esc(tr("goals-commitment-measurement-improvement", "Measurement improvement")) +
      "</span><strong>" + esc(pct(preview.measurement_improvement)) + "</strong></div>" +
      '<div class="goals-commitment-score"><span>' +
      esc(tr("goals-commitment-target-change-effect", "Target change effect")) +
      "</span><strong>" + esc(pct(preview.target_change_effect)) + "</strong></div></div>" +
      "<p><strong>" + esc(tr("goals-commitment-parent-rollup", "Parent rollup")) + "</strong></p>" +
      parent +
      "<p><strong>" + esc(tr("goals-commitment-due-dates", "Due dates")) + "</strong> · " +
      esc(dueText) + "</p>" +
      "<p><strong>" + esc(tr("goals-commitment-milestone-links", "Milestone links")) + "</strong></p>" +
      links +
      "<p><strong>" + esc(tr("goals-commitment-reporting-impact", "Reporting impact")) + "</strong> · " +
      esc(impactText) + "</p>" + overrideLine + "</div>";
  }

  function statusLabel(status) {
    if (status === "approved") return tr("goals-commitment-status-approved", "Approved");
    if (status === "rejected") return tr("goals-commitment-status-rejected", "Rejected");
    return tr("goals-commitment-status-pending", "Pending");
  }

  function revisionsHtml(data, busy) {
    if (!data.revisions || !data.revisions.length) {
      return '<p class="empty-message">' +
        esc(tr("goals-commitment-no-revisions", "No revisions yet.")) + "</p>";
    }
    return '<ul class="goals-commitment-revisions">' + data.revisions.slice().reverse().map(function (rev) {
      var def = rev.definition || {};
      var targetLine = "";
      if (rev.preview && rev.preview.approved_definition && rev.preview.proposed_definition) {
        targetLine = tr("goals-commitment-target-change", "Target { $before } → { $after }", {
          before: num(rev.preview.approved_definition.target_value),
          after: num(rev.preview.proposed_definition.target_value),
        });
      } else {
        targetLine = tr("goals-commitment-target-initial", "Initial target { $target }", {
          target: num(def.target_value),
        });
      }
      var changed = rev.changed_fields && rev.changed_fields.length
        ? '<p class="goals-commitment-revision-meta">' +
          esc(tr("goals-commitment-changed-fields", "Changed: { $fields }", {
            fields: rev.changed_fields.join(", "),
          })) + "</p>"
        : "";
      var sensitive = "";
      if (rev.reason || rev.evidence) {
        if (rev.reason) {
          sensitive += "<p><strong>" + esc(tr("goals-commitment-reason", "Reason")) + ":</strong> " +
            esc(rev.reason) + "</p>";
        }
        if (rev.evidence) {
          sensitive += "<p><strong>" + esc(tr("goals-commitment-evidence", "Evidence")) + ":</strong> " +
            esc(rev.evidence) + "</p>";
        }
      } else if (rev.sensitive_restricted) {
        sensitive = '<p class="detail-hint">' +
          esc(tr("goals-commitment-sensitive-restricted", "Reason and evidence are restricted to permitted viewers.")) +
          "</p>";
      }
      var actions = "";
      if (rev.can_decide) {
        actions = '<div class="goals-commitment-actions">' +
          '<button class="btn-primary" type="button" data-commitment-decide="approve" data-revision="' +
          esc(rev.revision) + '"' + (busy ? " disabled" : "") + ">" +
          esc(tr("goals-commitment-accept", "Accept")) + "</button>" +
          '<button class="btn-secondary" type="button" data-commitment-decide="reject" data-revision="' +
          esc(rev.revision) + '"' + (busy ? " disabled" : "") + ">" +
          esc(tr("goals-commitment-reject", "Reject")) + "</button></div>";
      }
      return '<li class="goals-commitment-revision" data-status="' + esc(rev.status) +
        '" data-revision="' + esc(rev.revision) + '">' +
        '<div class="goals-commitment-revision-meta"><strong>' +
        esc(tr("goals-commitment-revision-title", "Revision { $revision }", { revision: rev.revision })) +
        "</strong><span>" + esc(statusLabel(rev.status)) + "</span>" +
        "<span>" + esc(dateText(rev.proposed_at)) + "</span>" +
        (rev.effective_at ? "<span>" + esc(dateText(rev.effective_at)) + "</span>" : "") +
        "</div><p>" + esc(targetLine) + "</p>" + changed + sensitive +
        (rev.preview ? previewHtml(rev.preview) : "") + actions + "</li>";
    }).join("") + "</ul>";
  }

  function proposalFormHtml(data, busy) {
    if (!data.approved || !data.can_approve || data.read_only) return "";
    var def = data.approved;
    var approvedRevision = 0;
    (data.revisions || []).forEach(function (rev) {
      if (rev.status === "approved" && rev.revision > approvedRevision) approvedRevision = rev.revision;
    });
    function input(name, labelKey, fallback, value, type) {
      return '<div class="form-group"><label for="goals-commitment-' + name + '">' +
        esc(tr(labelKey, fallback)) + "</label>" +
        '<input id="goals-commitment-' + name + '" name="' + name + '" type="' + (type || "text") +
        '" value="' + esc(value == null ? "" : value) + '" /></div>';
    }
    return '<form id="goals-commitment-propose-form" class="goals-commitment-section" ' +
      'data-expected-revision="' + esc(approvedRevision) + '">' +
      "<h4>" + esc(tr("goals-commitment-propose-title", "Propose a change")) + "</h4>" +
      '<p class="detail-hint">' +
      esc(tr("goals-commitment-propose-hint",
        "A proposed change needs a reason and evidence. It does not affect the score until approved.")) +
      "</p>" +
      '<div class="goals-commitment-form">' +
      input("baseline", "goals-commitment-field-baseline", "Baseline", def.baseline, "number") +
      input("target_value", "goals-commitment-field-target", "Target", def.target_value, "number") +
      input("unit", "goals-commitment-field-unit", "Unit", def.unit || "") +
      input("measurement_method", "goals-commitment-field-method", "Measurement method", def.measurement_method || "") +
      '<div class="form-group"><label for="goals-commitment-direction">' +
      esc(tr("goals-commitment-field-direction", "Direction")) + "</label>" +
      '<select id="goals-commitment-direction" name="direction">' +
      '<option value="higher_is_better"' + (def.direction !== "lower_is_better" ? " selected" : "") + ">" +
      esc(tr("goals-commitment-direction-higher", "Higher is better")) + "</option>" +
      '<option value="lower_is_better"' + (def.direction === "lower_is_better" ? " selected" : "") + ">" +
      esc(tr("goals-commitment-direction-lower", "Lower is better")) + "</option></select></div>" +
      input("tolerance", "goals-commitment-field-tolerance", "Tolerance", def.tolerance, "number") +
      input("weight", "goals-commitment-field-weight", "Weight", def.weight, "number") +
      input("deadline", "goals-commitment-field-deadline", "Deadline", def.deadline || "", "date") +
      input("owner_id", "goals-commitment-field-owner", "Owner", def.owner_id || "") +
      input("evidence_source", "goals-commitment-field-evidence-source", "Evidence source", def.evidence_source || "") +
      input("project_revision", "goals-commitment-field-project-revision", "Linked project revision", def.project_revision || "") +
      '<div class="form-group form-group-wide"><label for="goals-commitment-reason">' +
      esc(tr("goals-commitment-reason", "Reason")) + "</label>" +
      '<textarea id="goals-commitment-reason" name="reason" rows="2" required></textarea></div>' +
      '<div class="form-group form-group-wide"><label for="goals-commitment-evidence">' +
      esc(tr("goals-commitment-evidence", "Evidence")) + "</label>" +
      '<textarea id="goals-commitment-evidence" name="evidence" rows="2" required></textarea></div>' +
      "</div>" +
      '<div class="goals-commitment-actions">' +
      '<button class="btn-primary" type="submit"' + (busy ? " disabled" : "") + ">" +
      esc(tr("goals-commitment-preview-propose", "Preview and propose")) + "</button></div></form>";
  }

  function modalHtml(data, busy) {
    var body = '<div class="goals-commitment" data-commitment-kr="' + esc(data.key_result_id) + '">' +
      '<div class="goals-commitment-head"><h3>' +
      esc(tr("goals-commitment-title", "Approved commitment")) + "</h3>" +
      '<button class="btn-close" type="button" data-commitment-close aria-label="' +
      esc(tr("goals-commitment-close", "Close")) + '">×</button></div>';
    if (data.read_only || data.archived) {
      body += '<p class="detail-hint" role="status">' +
        esc(tr("goals-commitment-readonly", "Archived goals are read-only.")) + "</p>";
    }
    if (!data.approved) {
      body += '<p class="detail-hint">' +
        esc(tr("goals-commitment-not-approved", "No approved commitment yet.")) + "</p>" +
        '<div class="goals-commitment-actions">' +
        '<button class="btn-primary" type="button" data-commitment-action="approve-initial"' +
        (!data.can_approve || busy ? " disabled" : "") + ">" +
        esc(tr("goals-commitment-approve-baseline", "Approve baseline")) + "</button></div>";
    } else {
      body += '<div class="goals-commitment-section">' + comparisonHtml(data) + "</div>";
    }
    body += proposalFormHtml(data, busy);
    body += '<div class="goals-commitment-section"><h4>' +
      esc(tr("goals-commitment-revisions", "Revision history")) + "</h4>" +
      revisionsHtml(data, busy) + "</div>";
    body += '<p class="goals-commitment-status" role="status" aria-live="polite" aria-atomic="true"></p></div>';
    return body;
  }

  Object.assign(app, { commitmentModalHtml: modalHtml });
})(window.__gbGoals = window.__gbGoals || {});
