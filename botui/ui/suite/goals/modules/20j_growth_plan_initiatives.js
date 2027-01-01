// #4299 — Goals initiative preview rendering: rich charters, schedules,
// WBS/Gantt rows, owners, teams and bidirectional Project/Goals links.
(function (app) {
  "use strict";

  const { t, escapeHtml } = app;
  const G = window.__gbGoalsGrowthPlan = window.__gbGoalsGrowthPlan || {};

  G.initiativeKindLabel = function (kind) {
    const value = String(kind || "");
    if (value === "reuse_existing") return t("goals-plan-kind-reuse", "Reuse existing project");
    if (value === "extend_existing") return t("goals-plan-kind-extend", "Extend existing project");
    if (value === "simple_task") return t("goals-plan-kind-simple-task", "Simple task (no project)");
    if (value === "new_project") return t("goals-plan-kind-new", "New project");
    return value || t("goals-plan-not-provided", "Not provided");
  };

  G.initiativeUnitName = function (draft, id) {
    const units = draft && Array.isArray(draft.org_units) ? draft.org_units : [];
    const found = units.find(function (unit) { return String(unit && unit.id) === String(id); });
    return found ? String(found.name || id) : String(id || "");
  };

  G.initiativeTeamText = function (item, draft) {
    const ids = Array.isArray(item && item.team_ids) ? item.team_ids : [];
    if (!ids.length) return t("goals-plan-none", "None");
    return ids.map(function (id) { return G.initiativeUnitName(draft, id); }).join(", ");
  };

  G.initiativeOwnerText = function (item, draft) {
    const id = item && item.accountable_sponsor_id;
    if (id) {
      const units = draft && Array.isArray(draft.org_units) ? draft.org_units : [];
      const unit = units.find(function (entry) { return String(entry && entry.lead_user_id) === String(id); });
      const owners = draft && draft.review && Array.isArray(draft.review.owners) ? draft.review.owners : [];
      const owner = owners.find(function (entry) { return String(entry && entry.owner_id) === String(id); });
      return String((unit && unit.lead_name) || (owner && owner.owner_name) || id);
    }
    return t("goals-plan-owner-missing", "Missing accountable owner");
  };

  G.initiativeLinks = function (draft) {
    if (!draft || !draft.draft_id || !Number.isSafeInteger(draft.revision)) {
      return { project_preview_link: "", goals_return_link: "" };
    }
    const id = encodeURIComponent(draft.draft_id);
    const project = "app://project?growth_plan_id=" + id + "&revision=" + draft.revision + "&preview=wbs";
    const base = "app://goals?tab=growth-plan&plan_id=" + id + "&revision=" + draft.revision;
    const preview = draft.initiative_preview || {};
    const goals = [preview.goals_return_link, draft.deep_link].find(function (link) {
      return typeof link === "string" && link.startsWith(base) &&
        /^&period=[^&#\s]*&branch_id=[a-f0-9-]+(&detail_unit=[^&#\s]*)?$/i.test(link.slice(base.length));
    }) || base;
    if (window.location?.pathname === "/suite/goals/goals.html") {
      return {
        project_preview_link: project.replace("app://project?", "/suite/project/project.html?"),
        goals_return_link: goals.replace("app://goals?", "/suite/goals/goals.html?")
      };
    }
    return { project_preview_link: project, goals_return_link: goals };
  };

  // Read the current strategy under the same workspace session as the draft.
  // A response from a replaced draft must never populate the next workspace.
  G.loadInitiativeStrategy = async function (root, draft) {
    const panel = root.querySelector("[data-initiative-strategy]");
    if (!panel || !draft.review?.can_edit || draft.review.restricted_finance) return;
    const language = document.getElementById("business-plan-language")?.value || "en";
    try {
      const response = await fetch("/api/goals/business-plan?language=" + encodeURIComponent(language), {
        credentials: "same-origin", headers: G.headers(), cache: "no-store"
      });
      if (!response.ok) return;
      const plan = (await response.json()).current;
      if (!panel.isConnected || G.currentDraft !== draft || !plan?.is_current ||
          !draft.org_id || !draft.branch_id || plan.org_id !== draft.org_id ||
          plan.branch_id !== draft.branch_id || plan.language !== language ||
          !Number.isInteger(plan.version)) return;
      panel.querySelector("summary").textContent = t("goals-business-plan", "Business Plan") +
        " · " + plan.title + " · v" + plan.version;
      panel.querySelector("p").textContent = plan.body;
      panel.hidden = false;
    } catch (_) {
      // The optional strategy must not block a local schedule preview.
    }
  };

  G.initiativePreviewNavHtml = function (draft) {
    const links = G.initiativeLinks(draft);
    const preview = (draft && draft.initiative_preview) || {};
    let html = '<div class="growth-plan-initiative-preview" data-initiative-preview-nav>';
    if (draft?.review?.can_edit && !draft.review.restricted_finance) {
      html += '<details hidden data-initiative-strategy><summary></summary><p></p></details>';
    }
    if (preview.zero_live_records !== false) {
      html += '<p class="growth-plan-notice" data-initiative-preview-notice>' +
        escapeHtml(t("goals-plan-preview-no-live",
          "Preview only: no projects, tasks, assignments or messages are created until the plan revision is approved.")) + "</p>";
    }
    if (links.project_preview_link || links.goals_return_link) {
      html += '<nav class="growth-plan-preview-links" aria-label="' +
        escapeHtml(t("goals-plan-preview-links-label", "Initiative preview navigation")) + '">';
      if (links.project_preview_link) {
        html += '<a data-initiative-project-preview href="' + escapeHtml(links.project_preview_link) + '">' +
          escapeHtml(t("goals-plan-open-wbs-preview", "Open WBS and Gantt preview in Project")) + "</a>";
      }
      if (links.goals_return_link) {
        html += '<a data-initiative-goals-return href="' + escapeHtml(links.goals_return_link) + '">' +
          escapeHtml(t("goals-plan-return-to-goals", "Return to this Goals draft")) + "</a>";
      }
      html += "</nav>";
    }
    return html + "</div>";
  };

  G.initiativeCharterDetailsHtml = function (item, objectives, draft) {
    const key = String(item.item_key || "");
    const title = escapeHtml(String(item.title || ""));
    let html = '<div class="growth-plan-initiative-charter" data-initiative-charter="' + escapeHtml(key) + '">' +
      '<div class="growth-plan-initiative-head"><strong>' + title + "</strong>" +
      ' <span class="growth-plan-badge" data-initiative-kind="' + escapeHtml(String(item.kind || "")) + '">' +
      escapeHtml(G.initiativeKindLabel(item.kind)) + "</span>" +
      (item.pinned ? ' <span class="growth-plan-badge" data-initiative-pinned="true">' +
        escapeHtml(t("goals-plan-pinned", "Pinned")) + "</span>" : "") +
      (item.included === false ? ' <span class="growth-plan-badge" data-initiative-excluded="true">' +
        escapeHtml(t("goals-plan-excluded", "Excluded")) +
        (item.excluded_reason ? " (" + escapeHtml(String(item.excluded_reason)) + ")" : "") + "</span>" : "") +
      "</div>";
    if (item.why_needed) {
      html += '<p class="form-help">' + escapeHtml(String(item.why_needed)) + "</p>";
    }
    const keys = Array.isArray(item.key_result_keys) ? item.key_result_keys : [];
    const titles = keys.slice();
    if (Array.isArray(objectives)) {
      objectives.forEach(function (objective) {
        (objective.key_results || []).forEach(function (kr) {
          if (keys.indexOf(kr.item_key) !== -1 && kr.title) titles[titles.indexOf(kr.item_key)] = kr.title;
        });
      });
    }
    const keyLine = '<p class="form-help"><strong>' +
      escapeHtml(t("goals-plan-key-results", "Key results")) + ":</strong> " +
      escapeHtml(titles.join(", ") || t("goals-plan-none", "None")) + "</p>";
    if (item.match_explanation) {
      html += '<p class="form-help" data-initiative-match><strong>' +
        escapeHtml(t("goals-plan-match-explanation", "Scope match")) + ":</strong> " +
        escapeHtml(String(item.match_explanation)) + "</p>";
    }
    if (item.existing_project_id) {
      html += '<p class="form-help" data-initiative-existing-project><strong>' +
        escapeHtml(t("goals-plan-existing-project", "Existing project")) + ":</strong> " +
        escapeHtml(String(item.existing_project_id)) + "</p>";
    }
    const impact = [item.expected_impact_low, item.expected_impact_high]
      .filter(function (value) { return value != null && String(value).trim() !== ""; })
      .map(String).join(" → ") || t("goals-plan-not-provided", "Not provided");
    const dependencies = Array.isArray(item.dependencies) && item.dependencies.length
      ? item.dependencies.map(String).join(", ") : t("goals-plan-none", "None");
    const assumptions = Array.isArray(item.assumptions) ? item.assumptions : [];
    const when = [item.start_date, item.finish_date].filter(Boolean).map(String).join(" → ") ||
      t("goals-plan-not-provided", "Not provided");
    const cost = item.budget == null || item.budget === ""
      ? t("goals-plan-not-provided", "Not provided") : String(item.budget);
    html += '<dl class="growth-plan-summary">' +
      G.summaryRow(t("goals-plan-owner", "Accountable owner"), G.initiativeOwnerText(item, draft)) +
      G.summaryRow(t("goals-plan-sponsor-missing", "Sponsor status"),
        item.sponsor_missing ? t("goals-plan-owner-missing", "Missing accountable owner") :
          t("goals-plan-provided", "Provided")) +
      G.summaryRow(t("goals-plan-impact", "Expected impact range"), impact) +
      G.summaryRow(t("goals-plan-scope", "Scope"), G.humanValue(item.scope)) +
      G.summaryRow(t("goals-plan-dependencies", "Dependencies"), dependencies) +
      G.summaryRow(t("goals-plan-teams", "Teams"), G.initiativeTeamText(item, draft)) +
      G.summaryRow(t("goals-plan-cost", "Cost to start"), cost) +
      G.summaryRow(t("goals-plan-when", "When it contributes"), when) +
      G.summaryRow(t("goals-plan-attribution", "Attribution rule"),
        item.attribution_once ? t("goals-plan-attribution-once", "Counted once even when teams collaborate") +
          (item.financial_attribution_key ? " (" + String(item.financial_attribution_key) + ")" : "")
          : t("goals-plan-attribution-unknown", "Confirm attribution before approval")) +
      "</dl>" + keyLine;
    html += '<p class="form-help" data-initiative-assumptions><strong>' +
      escapeHtml(t("goals-plan-assumptions", "Assumptions")) + ":</strong> " +
      (assumptions.length ? assumptions.map(function (value) {
        return escapeHtml(String(value));
      }).join("; ") : escapeHtml(t("goals-plan-none", "None"))) + "</p>";
    if (item.infeasible_reason) {
      html += '<p class="growth-plan-warning" data-initiative-infeasible><strong>' +
        escapeHtml(t("goals-plan-infeasible", "Cannot be delivered as proposed")) + ":</strong> " +
        escapeHtml(String(item.infeasible_reason)) + "</p>";
    }
    const deliverables = Array.isArray(item.deliverables) ? item.deliverables : [];
    if (deliverables.length) {
      html += '<p class="form-help"><strong>' + escapeHtml(t("goals-plan-deliverables", "Deliverables")) +
        ":</strong></p><ul class=\"growth-plan-detail-list\" data-initiative-deliverables>";
      deliverables.forEach(function (deliverable) {
        html += '<li data-deliverable-key="' + escapeHtml(String(deliverable.item_key || "")) + '">' +
          escapeHtml(String(deliverable.name || "")) +
          (deliverable.expected_output ? " — " + escapeHtml(String(deliverable.expected_output)) : "") +
          (deliverable.due_date ? " (" + escapeHtml(String(deliverable.due_date)) + ")" : "") +
          (deliverable.milestone ? " [" + escapeHtml(t("goals-plan-milestone", "Milestone")) + "]" : "") +
          "</li>";
      });
      html += "</ul>";
    }
    const milestones = Array.isArray(item.milestones) ? item.milestones : [];
    if (milestones.length) {
      html += '<p class="form-help"><strong>' + escapeHtml(t("goals-plan-milestones", "Milestones")) +
        ":</strong></p><ul class=\"growth-plan-detail-list\" data-initiative-milestones>";
      milestones.forEach(function (milestone) {
        html += '<li data-milestone-kind="' + escapeHtml(String(milestone.kind || "")) + '"' +
          ' data-realized-revenue="' + (milestone.realized_revenue === true ? "true" : "false") + '">' +
          escapeHtml(String(milestone.name || "")) +
          (milestone.kind ? " — " + escapeHtml(String(milestone.kind)) : "") +
          (milestone.due_date ? " (" + escapeHtml(String(milestone.due_date)) + ")" : "") + "</li>";
      });
      html += "</ul>";
    }
    const wbs = Array.isArray(item.wbs) ? item.wbs : [];
    if (wbs.length) {
      html += '<div class="growth-plan-table-wrap"><table class="growth-plan-table" data-initiative-wbs="' +
        escapeHtml(key) + '" aria-label="' + escapeHtml(t("goals-plan-wbs-label",
          "Work breakdown and Gantt schedule")) + '"><thead><tr>' +
        '<th scope="col">' + escapeHtml(t("goals-plan-wbs-item", "Work item")) + "</th>" +
        '<th scope="col">' + escapeHtml(t("goals-plan-start", "Start")) + "</th>" +
        '<th scope="col">' + escapeHtml(t("goals-plan-finish", "Finish")) + "</th>" +
        '<th scope="col">' + escapeHtml(t("goals-plan-effort-hours", "Effort (hours)")) + "</th>" +
        '<th scope="col">' + escapeHtml(t("goals-plan-owner", "Accountable owner")) + "</th>" +
        '<th scope="col">' + escapeHtml(t("goals-plan-dependencies", "Dependencies")) + "</th>" +
        "</tr></thead><tbody>";
      wbs.forEach(function (row) {
        const owner = row.owner_id ? G.initiativeOwnerText({ accountable_sponsor_id: row.owner_id }, draft)
          : G.initiativeOwnerText(item, draft);
        const rowDeps = Array.isArray(row.dependency_keys) && row.dependency_keys.length
          ? row.dependency_keys.map(String).join(", ") : t("goals-plan-none", "None");
        html += '<tr data-wbs-row="' + escapeHtml(String(row.item_key || "")) + '"' +
          ' data-gantt-start="' + escapeHtml(String(row.start_date || "")) + '"' +
          ' data-gantt-finish="' + escapeHtml(String(row.finish_date || "")) + '">' +
          "<td>" + escapeHtml(String(row.name || "")) + "</td>" +
          "<td>" + escapeHtml(String(row.start_date || "")) + "</td>" +
          "<td>" + escapeHtml(String(row.finish_date || "")) + "</td>" +
          "<td>" + escapeHtml(String(row.effort_hours == null ? "" : row.effort_hours)) + "</td>" +
          "<td>" + escapeHtml(owner) + "</td>" +
          "<td>" + escapeHtml(rowDeps) + "</td></tr>";
      });
      html += "</tbody></table></div>";
    }
    html += '<p class="form-help" data-initiative-revenue-note>' +
      escapeHtml(t("goals-plan-milestones-not-revenue",
        "Delivery milestones and leading indicators are not realized revenue; closing work items never recognizes income.")) + "</p>";
    const links = G.initiativeLinks(draft);
    const returnLink = links.goals_return_link;
    const projectLink = G.initiativeProjectLink(item, draft);
    if (returnLink || projectLink) {
      html += '<p class="growth-plan-initiative-links">';
      if (projectLink) {
        html += '<a data-initiative-project-link href="' + escapeHtml(projectLink) + '">' +
          escapeHtml(t("goals-plan-open-project", "Open in Project")) + "</a>";
      }
      if (item.kind === "simple_task" && !projectLink) {
        html += '<span data-initiative-standalone-task>' +
          escapeHtml(t("goals-plan-standalone-task", "Standalone task; no project is created")) + "</span>";
      }
      if (returnLink) {
        html += '<a data-initiative-return-link href="' + escapeHtml(returnLink) + '">' +
          escapeHtml(t("goals-plan-return-to-goals", "Return to this Goals draft")) + "</a>";
      }
      html += "</p>";
    }
    return html + "</div>";
  };

  G.initiativesSectionHtml = function (draft, objectives) {
    const list = Array.isArray(draft && draft.initiatives) ? draft.initiatives : [];
    const seen = {};
    const unique = list.filter(function (item) {
      const key = String((item && (item.item_key || item.initiative_id)) || "");
      if (!key) return true;
      if (seen[key]) return false;
      seen[key] = true;
      return true;
    });
    let html = '<section class="growth-plan-section" data-growth-plan-initiatives><h3>' +
      escapeHtml(t("goals-plan-initiatives", "Initiatives and projects")) + "</h3>" +
      '<div class="growth-plan-initiative-actions">' + G.proposeInitiativesButtonHtml() + "</div>" +
      G.initiativePreviewNavHtml(draft);
    if (!unique.length) {
      return html + '<p class="form-help" data-empty-initiatives>' +
        escapeHtml(t("goals-plan-empty-initiatives", "No initiatives yet.")) + "</p></section>";
    }
    html += '<div class="growth-plan-list" data-initiative-list role="list">';
    unique.forEach(function (item) {
      const key = String(item.item_key || "");
      const label = String(item.title || key || t("goals-plan-initiative", "Initiative"));
      html += '<div class="growth-plan-row growth-plan-initiative" role="listitem" data-initiative-row="' +
        escapeHtml(key) + '"><label class="growth-plan-check"><input type="checkbox" data-initiative-key="' +
        escapeHtml(key) + '" aria-label="' +
        escapeHtml(t("goals-plan-initiative-include-label", "Include initiative: {title}", { title: label })) + '"' +
        (item.included === false ? "" : " checked") + " /><span>" +
        escapeHtml(t("goals-plan-include-initiative", "Include in plan")) + "</span></label>" +
        G.initiativeCharterHtml(item, objectives, draft) + "</div>";
    });
    return html + "</div></section>";
  };

})(window.__gbGoals = window.__gbGoals || {});
