// #4294 — editable growth-plan draft rendering and edit collection.
(function (app) {
  "use strict";

  const { t, escapeHtml } = app;
  const G = window.__gbGoalsGrowthPlan = window.__gbGoalsGrowthPlan || {};

  function contributionsHtml(list) {
    let html = '<section class="growth-plan-section"><h3>' +
      escapeHtml(t("goals-plan-contributions", "Department contributions")) + "</h3>";
    if (!list.length) {
      return html + '<p class="form-help">' +
        escapeHtml(t("goals-plan-empty-contributions",
          "No departments were added because none were provided.")) + "</p></section>";
    }
    html += '<div class="growth-plan-list">';
    list.forEach(function (item, index) {
      html += '<div class="growth-plan-row" data-contribution-index="' + index + '">' +
        '<strong>' + escapeHtml(String(item.unit_name || item.scope || "")) + "</strong>" +
        '<label>' + escapeHtml(t("goals-plan-amount", "Amount")) +
          '<input type="text" inputmode="decimal" data-contribution-field="amount" value="' +
            escapeHtml(item.amount == null ? "" : String(item.amount)) + '" /></label>' +
        '<label>' + escapeHtml(t("goals-plan-rationale", "Rationale")) +
          '<input type="text" data-contribution-field="rationale" value="' +
            escapeHtml(String(item.rationale || "")) + '" /></label>' +
        "</div>";
    });
    return html + "</div></section>";
  }

  function objectivesHtml(list) {
    let html = '<section class="growth-plan-section" data-growth-plan-objectives><h3>' +
      escapeHtml(t("goals-plan-objectives", "Objectives and key results")) + "</h3>";
    if (!list.length) {
      return html + '<p class="form-help">' +
        escapeHtml(t("goals-plan-empty-objectives",
          "No objectives were proposed.")) + "</p></section>";
    }
    const ownerText = function (item) {
      if (item && item.owner_id) return String(item.owner_id);
      const reason = item && item.owner_missing_reason ? " (" + String(item.owner_missing_reason) + ")" : "";
      return t("goals-plan-owner-missing", "Missing accountable owner") + reason;
    };
    html += '<div class="growth-plan-list">';
    list.forEach(function (objective) {
      const objectiveKey = objective.item_key || objective.id || "";
      const dependencies = Array.isArray(objective.dependencies) && objective.dependencies.length
        ? objective.dependencies.map(String).join(", ")
        : t("goals-plan-none", "None");
      html += '<div class="growth-plan-row" data-objective-key="' +
        escapeHtml(String(objectiveKey)) + '"><strong>' +
        escapeHtml(String(objective.title || "")) + "</strong>" +
        '<dl class="growth-plan-summary">' +
        G.summaryRow(t("goals-plan-level", "Level"), G.humanValue(objective.level)) +
        G.summaryRow(t("goals-plan-unit", "Unit"), G.humanValue(objective.unit_id)) +
        G.summaryRow(t("goals-plan-owner", "Accountable owner"), ownerText(objective)) +
        G.summaryRow(t("goals-plan-cadence", "Cadence"), G.humanValue(objective.cadence)) +
        G.summaryRow(t("goals-plan-dependencies", "Dependencies"), dependencies) +
        G.summaryRow(t("goals-plan-rationale", "Rationale"), G.humanValue(objective.rationale)) +
        "</dl>";
      const keyResults = Array.isArray(objective.key_results) ? objective.key_results : [];
      if (!keyResults.length) {
        html += '<p class="form-help">' +
          escapeHtml(t("goals-plan-empty-key-results",
            "No key results were proposed.")) + "</p>";
      } else {
        html += '<ul class="growth-plan-key-results">';
        keyResults.forEach(function (kr) {
          html += '<li data-key-result-key="' +
            escapeHtml(String(kr.item_key || "")) + '"><strong>' +
            escapeHtml(String(kr.title || "")) + "</strong>" +
            '<dl class="growth-plan-summary">' +
            G.summaryRow(t("goals-plan-baseline", "Baseline"), G.humanValue(kr.baseline)) +
            G.summaryRow(t("goals-plan-target", "Target"), G.humanValue(kr.target)) +
            G.summaryRow(t("goals-plan-unit", "Unit"), G.humanValue(kr.unit)) +
            G.summaryRow(t("goals-plan-owner", "Accountable owner"), ownerText(kr)) +
            G.summaryRow(t("goals-plan-cadence", "Cadence"), G.humanValue(kr.cadence)) +
            G.summaryRow(t("goals-plan-attribution", "Attribution rule"), G.humanValue(kr.attribution_rule)) +
            G.summaryRow(t("goals-plan-rationale", "Rationale"), G.humanValue(kr.rationale)) +
            "</dl></li>";
        });
        html += "</ul>";
      }
      html += "</div>";
    });
    return html + "</div></section>";
  }

  function initiativesHtml(list, objectives) {
    let html = '<section class="growth-plan-section"><h3>' +
      escapeHtml(t("goals-plan-initiatives", "Initiatives and projects")) + "</h3>" +
      G.proposeInitiativesButtonHtml();
    if (!list.length) {
      return html + '<p class="form-help">' +
        escapeHtml(t("goals-plan-empty-initiatives", "No initiatives yet.")) + "</p></section>";
    }
    html += '<div class="growth-plan-list">';
    list.forEach(function (item) {
      html += '<label class="growth-plan-check"><input type="checkbox" data-initiative-key="' +
        escapeHtml(String(item.item_key || "")) + '"' + (item.included === false ? "" : " checked") + " />" +
        G.initiativeCharterHtml(item, objectives) + "</label>";
    });
    return html + "</div></section>";
  }

  function workItemsHtml(list, draft, canEdit) {
    let html = '<section class="growth-plan-section"><h3>' +
      escapeHtml(t("goals-plan-work-items", "Work items and assignments")) + "</h3>";
    if (!list.length) {
      return html + '<p class="form-help">' +
        escapeHtml(t("goals-plan-empty-work", "No work items yet.")) + "</p></section>";
    }
    const preview = draft.assignment_preview || {};
    const assignments = Array.isArray(preview.assignments) ? preview.assignments : [];
    const unassigned = Array.isArray(preview.unassigned) ? preview.unassigned : [];
    const units = new Map((draft.org_units || []).map(unit => [unit.id, unit.name]));
    const effort = hours => escapeHtml(t("goals-plan-effort-hours", "Effort (hours)")) + " " + escapeHtml(String(hours));
    const people = Array.isArray(preview.people) ? preview.people : [];
    html += '<div class="growth-plan-list">';
    list.forEach(function (item, index) {
      const rows = assignments.filter(function (row) { return row.work_item_key === item.item_key; });
      const gaps = unassigned.filter(function (row) { return row.work_item_key === item.item_key; });
      // A department-only rerun can omit preserved assignments from the preview.
      if (!rows.length && !gaps.length && item.assignment && item.assignment.user_id) {
        rows.push(item.assignment);
      }
      const recommendation = rows.length ? rows.map(function (row) {
        const person = people.find(function (entry) { return entry.user_id === row.user_id; });
        return '<li data-work-assignee data-assignment-recommendation="' + escapeHtml(String(row.user_id)) + '">' +
          escapeHtml(person && person.name || String(row.user_id)) + ' · ' +
          (row.hours == null ? "" : effort(row.hours)) +
          (row.reason ? " — " + escapeHtml(String(row.reason)) : "") + '</li>';
      }).join("") : '<li>' + escapeHtml(t("goals-plan-unassigned", "Unassigned")) + '</li>';
      const gapHtml = gaps.map(function (row) {
        return '<li data-work-unassigned data-assignment-gap>' + escapeHtml(t("goals-plan-unassigned", "Unassigned")) +
          " · " + effort(row.hours) + " · " +
          escapeHtml(String(row.reason || "")) + '</li>';
      }).join("");
      html += '<div class="growth-plan-row" data-work-index="' + index + '">' +
        '<label>' + escapeHtml(t("goals-plan-work-title", "Work item")) +
          '<input type="text" data-work-field="title" value="' +
            escapeHtml(String(item.title || "")) + '" /></label>' +
        (item.unit_id ? "<strong>" + escapeHtml(String(units.get(item.unit_id) || item.unit_id)) + "</strong> " : "") +
        (item.due_date ? escapeHtml(t("goals-plan-deadline", "Deadline")) + " " + escapeHtml(String(item.due_date)) : "") +
        '<ul class="growth-plan-assignment-recommendations" aria-label="' +
          escapeHtml(t("goals-plan-assignment-recommendations", "Suggested assignments")) + '">' +
          recommendation + gapHtml + '</ul>' +
        "</div>";
    });
    const uncovered = Number(preview.uncovered_hours || 0);
    html += '</div><p class="form-help" data-assignment-ownership>' +
      escapeHtml(t("goals-plan-assignment-owner-rule",
        "Tasks owns assignment, due date and completion. Task completion does not credit revenue.")) + '</p>';
    if (uncovered > 0) {
      html += '<p class="growth-plan-warning" data-uncovered-hours>' +
        escapeHtml(t("goals-plan-uncovered-hours", "Hours awaiting manager assignment") + ": " + uncovered) +
        '</p>';
    }
    if (canEdit) {
      const includedUnits = (draft.org_units || []).filter(function (unit) {
        return unit && unit.id && unit.included !== false && !unit.restricted &&
          (unit.kind === "department" || unit.kind === "team");
      });
      if (includedUnits.length) {
        html += '<div class="form-actions" data-department-redistribution>' +
          '<label>' + escapeHtml(t("goals-plan-rerun-department", "Redistribute one department")) +
          '<select data-assignment-rerun-department><option value="">' +
          escapeHtml(t("goals-plan-select-department", "Select department")) + '</option>' +
          includedUnits.map(function (unit) {
            return '<option value="' + escapeHtml(String(unit.id)) + '">' +
              escapeHtml(String(unit.name || unit.id)) + '</option>';
          }).join("") + '</select></label>' +
          '<button type="button" class="btn-secondary" data-assignment-rerun>' +
          escapeHtml(t("goals-plan-rerun", "Redistribute department")) + '</button></div>';
      }
    }
    return html + "</section>";
  }
  G.workItemsHtml = G.assignmentHtml = function (draft, canEdit) {
    return workItemsHtml(Array.isArray(draft.work_items) ? draft.work_items : [], draft, canEdit);
  };

  G.renderDraft = function (draft) {
    const root = G.rootBody();
    if (!root) return;
    if (!draft || typeof draft !== "object") {
      G.status(G.errorMessage(null));
      return;
    }
    G.currentReadOnly = null;
    G.currentDraft = draft;
    G.initiativePreview = draft.initiative_preview || null;
    if (G.lastPublishPayload && (G.lastPublishDraftId !== draft.draft_id ||
      G.lastPublishPayload.expected_revision !== draft.revision)) {
      G.lastPublishPayload = null;
      G.lastPublishDraftId = null;
    }
    G.saveSelection({
      view: "growth-plan",
      plan_id: draft.draft_id || "",
      revision: draft.revision != null ? String(draft.revision) : "",
      period: draft.period || "",
      branch_id: draft.branch_id || "",
      detail_unit: (draft.intent && draft.intent.detail_unit) || "",
      currency: draft.currency || "",
      mode: draft.status === "cancelled" ? "manual" : "",
    });
    if (draft.status === "read_only") {
      G.renderReadOnly({
        metric: (draft.intent && draft.intent.metric) || (draft.revenue && draft.revenue.metric),
        period: draft.period,
        currency: draft.currency,
        baseline: draft.revenue && draft.revenue.baseline,
        actual: draft.revenue && draft.revenue.absolute_target,
        unresolved: draft.unresolved_inputs || [],
      });
      return;
    }
    if (draft.status === "cancelled") {
      G.renderCancelled(draft);
      return;
    }
    const intent = draft.intent || {};
    const revenue = draft.revenue || {};
    const provisional = revenue.provisional === true || !revenue.baseline ||
      (Array.isArray(draft.unresolved_inputs) && draft.unresolved_inputs.some(function (item) {
        return item && item.provisional_allowed && item.material;
      }));
    const degraded = draft.degraded;
    let html = '<div class="growth-plan-draft">';
    html += '<header class="growth-plan-head"><h3>' +
      escapeHtml(String(intent.original_intent || "")) + "</h3>";
    html += '<div class="growth-plan-badges">';
    if (provisional) {
      html += '<span class="growth-plan-badge growth-plan-badge-provisional">' +
        escapeHtml(t("goals-plan-provisional",
          "Provisional plan: baseline or scope is missing.")) + "</span>";
    }
    html += '<span class="growth-plan-badge">' +
      escapeHtml(t("goals-plan-revision", "Revision")) + " " +
      escapeHtml(String(draft.revision || 1)) + "</span></div></header>";
    html += '<p class="growth-plan-notice">' + escapeHtml(t("goals-plan-no-live-records",
      "Preview only: no objectives, projects, assignments, messages or AutoTasks are created before approval.")) + "</p>";
    if (degraded && degraded.reason) {
      html += '<div class="growth-plan-degraded" role="note"><p>' +
        escapeHtml(G.degradedMessage(String(degraded.reason))) + "</p></div>";
    }
    html += '<dl class="growth-plan-summary">' +
      G.revenueSummary(draft) +
      G.summaryRow(t("goals-plan-branch", "Branch"), G.humanValue(draft.branch_id)) +
      G.summaryRow(t("goals-plan-period", "Period"), G.humanValue(draft.period)) +
      "</dl>";
    if (!revenue.baseline) {
      html += '<p class="form-help">' + escapeHtml(t("goals-plan-baseline-missing",
        "Baseline not provided; amounts stay provisional until you add an authorized source.")) + "</p>";
    }
    html += G.unresolvedHtml(draft.unresolved_inputs);
    // #4294 — a detail-scoped draft marks unrelated org units included=false.
    // Keep the editable plan scoped to the included units instead of showing
    // every department's proposal as if it were part of the focus.
    const includedUnitIds = new Set((draft.org_units || [])
      .filter(function (unit) { return unit && unit.included !== false; })
      .map(function (unit) { return String(unit.id); }));
    const hasScopedUnits = Array.isArray(draft.org_units) && draft.org_units.some(function (unit) {
      return unit && unit.included === false;
    });
    const inScope = function (item) {
      if (!hasScopedUnits) return true;
      if (!item || !item.unit_id) return true;
      return includedUnitIds.has(String(item.unit_id));
    };
    const visibleObjectives = (draft.objectives || []).filter(inScope);
    const visibleContributions = (draft.contributions || []).filter(inScope);
    const canEdit = G.canEditDraft(draft);
    const activeTab = ["plan", "review", "reconcile"].indexOf(G.activeTab || "plan") >= 0
      ? (G.activeTab || "plan") : "plan";
    const hide = function (name) { return activeTab === name ? "" : ' style="display:none"'; };
    html += '<div class="growth-plan-tabs" role="tablist" aria-label="' +
      escapeHtml(t("goals-plan-views-label", "Plan views")) + '">' +
      [["plan", t("goals-plan-tab-plan", "Plan and cascade")],
        ["review", t("goals-plan-tab-review", "Review and publish")],
        ["reconcile", t("goals-plan-tab-reconcile", "Revenue reconciliation")]].map(function (entry) {
        return '<button type="button" class="view-btn' + (activeTab === entry[0] ? " active" : "") +
          '" role="tab" aria-selected="' + (activeTab === entry[0] ? "true" : "false") +
          '" data-growth-plan-tab="' + entry[0] + '">' + escapeHtml(entry[1]) + "</button>";
      }).join("") + "</div>";
    if (!canEdit) {
      html += '<p class="growth-plan-notice" data-growth-plan-readonly>' +
        escapeHtml(t("goals-plan-role-readonly",
          "Read-only role: editing, approval and publishing are disabled.")) + "</p>";
    }
    html += '<div class="growth-plan-panel" data-growth-plan-panel="plan"' + hide("plan") + ">";
    const manualEdit = canEdit && draft.review.can_edit_revenue &&
      ["manual", "unconnected", "key_result"].includes(revenue.source_kind);
    if (manualEdit) html += '<div class="growth-plan-form">' + G.manualFields(revenue) + '</div>';
    if (G.cascadeHtml) {
      html += G.cascadeHtml(draft, visibleObjectives, visibleContributions);
    } else {
      html += objectivesHtml(visibleObjectives);
      html += contributionsHtml(visibleContributions);
    }
    html += typeof G.initiativesSectionHtml === "function"
      ? G.initiativesSectionHtml(draft, visibleObjectives)
      : initiativesHtml(draft.initiatives || [], visibleObjectives);
    html += workItemsHtml(draft.work_items || [], draft, canEdit);
    html += '<div class="growth-plan-refine">' +
      '<label for="growth-plan-refine-input">' +
        escapeHtml(t("goals-plan-refine-placeholder",
          "Refine this plan, e.g. detail only Marketing or cancel")) +
      "</label>" +
      '<div class="form-row">' +
        '<input id="growth-plan-refine-input" type="text" />' +
        '<button type="button" class="btn-secondary" data-growth-plan-refine>' +
          escapeHtml(t("goals-plan-refine", "Apply")) +
        "</button>" +
      "</div></div>";
    html += '<div class="form-actions">' +
      '<button type="button" class="btn-secondary" data-growth-plan-new>' +
        escapeHtml(t("goals-plan-create", "Create editable plan")) + "</button>";
    if (canEdit) {
      html += '<button type="button" class="btn-secondary" data-growth-plan-cancel>' +
        escapeHtml(t("goals-plan-cancel", "Cancel plan")) + "</button>" +
        '<button type="button" class="btn-primary" id="growth-plan-save">' +
        escapeHtml(t("goals-plan-save", "Save changes")) + "</button>";
    }
    html += "</div>";
    html += G.manualFallbackHtml();
    html += "</div>";
    html += '<div class="growth-plan-panel" data-growth-plan-panel="review"' + hide("review") + ">" +
      (G.reviewHtml ? G.reviewHtml(draft) : "") + "</div>";
    html += '<div class="growth-plan-panel" data-growth-plan-panel="reconcile"' + hide("reconcile") + ">" +
      (G.reconcileHtml ? G.reconcileHtml(draft) : "") + "</div>";
    html += "</div>";
    root.innerHTML = html;
    if (G.loadInitiativeStrategy) G.loadInitiativeStrategy(root, draft);
    if (manualEdit) {
      const synced = revenue.source_kind === "key_result";
      root.querySelector("#base-sync").value = synced ? revenue.source_ref || "" : "";
      root.querySelector("#base-amount").value = synced ? "" : revenue.baseline?.amount || "";
      root.querySelector("#base-forecast").value = revenue.annual_forecast || "";
      root.querySelector("#base-season").value = revenue.seasonality_assumption || "";
      root.querySelector("#base-metric").value = revenue.metric || "";
      root.querySelector("#base-report").value = synced ? "" : revenue.baseline_provenance || "";
      root.querySelector("#base-revision").value = synced ? "" : revenue.source_revision || "";
    }
    if (!canEdit) {
      root.querySelectorAll("input, select, textarea, [data-growth-plan-propose-initiatives], " +
        "[data-growth-plan-refine], [data-growth-plan-panel=reconcile] button")
        .forEach(function (control) { control.disabled = true; });
    }
    G.status("");
    G.bindDraftEvents(root);
    if (G.bindReviewEvents) G.bindReviewEvents(root);
    if (G.bindReconcileEvents) G.bindReconcileEvents(root);
  };

  G.bindDraftEvents = function (root) {
    const table = root.querySelector("[data-contribution-table]");
    if (table && G.bindSplitPreview) G.bindSplitPreview(root, table);
    const save = root.querySelector("#growth-plan-save");
    if (save) save.addEventListener("click", function () { G.saveDraftEdits(); });
    const refine = root.querySelector("[data-growth-plan-refine]");
    if (refine) refine.addEventListener("click", function () { G.refineDraft(); });
    const cancel = root.querySelector("[data-growth-plan-cancel]");
    if (cancel) cancel.addEventListener("click", function () { G.cancelDraft(); });
    const propose = root.querySelector("[data-growth-plan-propose-initiatives]");
    if (propose) propose.addEventListener("click", function () { G.proposeInitiatives(); });
    const rerun = root.querySelector("[data-assignment-rerun]");
    const department = root.querySelector("[data-assignment-rerun-department]");
    if (rerun && department) rerun.addEventListener("click", function () {
      const departmentId = String(department.value || "").trim();
      if (departmentId) G.rerunAssignmentDepartment(departmentId, rerun);
    });
    root.querySelectorAll("[data-growth-plan-new]").forEach(function (button) {
      button.addEventListener("click", function () {
        G.clearSelection();
        G.currentDraft = null;
        G.renderForm();
      });
    });
    root.querySelectorAll("[data-growth-plan-manual]").forEach(function (button) {
      button.addEventListener("click", G.openManualFallback);
    });
    root.querySelectorAll("[data-growth-plan-tab]").forEach(function (tab) {
      tab.addEventListener("click", function () {
        const name = String(tab.getAttribute("data-growth-plan-tab") || "plan");
        G.activeTab = name;
        root.querySelectorAll("[data-growth-plan-tab]").forEach(function (other) {
          const active = other === tab;
          other.classList.toggle("active", active);
          other.setAttribute("aria-selected", active ? "true" : "false");
        });
        root.querySelectorAll("[data-growth-plan-panel]").forEach(function (panel) {
          panel.style.display = panel.getAttribute("data-growth-plan-panel") === name ? "" : "none";
        });
      });
    });
  };

  G.collectContributions = function () {
    const root = G.rootBody();
    if (!root || !G.currentDraft) {
      return G.currentDraft ? G.currentDraft.contributions : [];
    }
    const base = Array.isArray(G.currentDraft.contributions) ? G.currentDraft.contributions : [];
    const rows = Array.from(root.querySelectorAll("[data-contribution-index]"));
    return base.map(function (item, index) {
      // A filtered row's display index need not match its position in the draft.
      const row = rows.find(function (candidate) {
        const key = candidate.getAttribute("data-contribution-key");
        return key ? key === item.item_key : candidate.getAttribute("data-contribution-index") === String(index);
      });
      if (!row) return item;
      const amount = row.querySelector('[data-contribution-field="amount"]');
      const rationale = row.querySelector('[data-contribution-field="rationale"]');
      const next = Object.assign({}, item);
      if (amount) {
        const value = String(amount.value || "").trim();
        next.amount = value ? value : null;
      }
      if (rationale) next.rationale = String(rationale.value || "").trim();
      return next;
    });
  };

  G.collectWorkItems = function () {
    const root = G.rootBody();
    if (!root || !G.currentDraft) {
      return G.currentDraft ? G.currentDraft.work_items : [];
    }
    const base = Array.isArray(G.currentDraft.work_items) ? G.currentDraft.work_items : [];
    return base.map(function (item, index) {
      const row = root.querySelector('[data-work-index="' + index + '"]');
      const title = row ? row.querySelector('[data-work-field="title"]') : null;
      if (!title) return item;
      return Object.assign({}, item, { title: String(title.value || "").trim() });
    });
  };

  G.collectIncludedInitiatives = function () {
    const root = G.rootBody();
    if (!root) return [];
    const keys = [];
    root.querySelectorAll("[data-initiative-key]").forEach(function (box) {
      if (box.checked) keys.push(String(box.getAttribute("data-initiative-key") || ""));
    });
    return keys.filter(Boolean);
  };
})(window.__gbGoals = window.__gbGoals || {});
