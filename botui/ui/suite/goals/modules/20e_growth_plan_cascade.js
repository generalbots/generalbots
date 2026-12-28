// #4295 — cascade tree, owners, editable contribution table and gap questions.
(function (app) {
  "use strict";

  const { t, escapeHtml } = app;
  const G = window.__gbGoalsGrowthPlan = window.__gbGoalsGrowthPlan || {};

  const KIND_KEYS = {
    incremental_revenue: ["goals-plan-kind-incremental", "Incremental revenue"],
    avoided_loss: ["goals-plan-kind-avoided", "Avoided loss"],
    bookings: ["goals-plan-kind-bookings", "Bookings"],
    pipeline: ["goals-plan-kind-pipeline", "Pipeline"],
    work_completed: ["goals-plan-kind-work", "Work completed"],
    supporting_indicator: ["goals-plan-kind-supporting", "Supporting indicator"],
    measurement_owner: ["goals-plan-kind-measurement", "Measurement owner"],
  };

  G.contributionKindLabel = function (kind) {
    const entry = KIND_KEYS[String(kind || "")] || ["goals-plan-kind-other", String(kind || "")];
    return t(entry[0], entry[1]);
  };

  function unitLabel(unit) {
    if (!unit) return t("goals-plan-not-provided", "Not provided");
    return escapeHtml(String(unit.name || "")) + " (" +
      escapeHtml(String(unit.kind || "unit")) + ")";
  }

  function treeHtml(units) {
    const list = Array.isArray(units) ? units : [];
    if (!list.length) {
      return '<p class="form-help" data-cascade-no-units>' +
        escapeHtml(t("goals-plan-no-org-units",
          "No authorized org units were returned. Departments cannot be proposed and accountability is missing.")) +
        "</p>";
    }
    const byParent = {};
    list.forEach(function (unit) {
      const key = unit.parent_id ? String(unit.parent_id) : "";
      (byParent[key] = byParent[key] || []).push(unit);
    });
    const counts = {};
    list.forEach(function (unit) {
      const name = String(unit.name || "").trim().toLowerCase();
      counts[name] = (counts[name] || 0) + 1;
    });
    const seen = {};
    function branch(parentKey) {
      return (byParent[parentKey] || []).map(function (unit) {
        const id = String(unit.id || "");
        if (seen[id]) return "";
        seen[id] = true;
        const duplicate = counts[String(unit.name || "").trim().toLowerCase()] > 1;
        const childHtml = branch(id);
        const lead = unit.lead_user_id
          ? escapeHtml(String(unit.lead_name || unit.lead_user_id))
          : '<span class="growth-plan-missing" data-manager-missing="true">' +
            escapeHtml(t("goals-plan-manager-missing", "Missing manager")) + "</span>";
        return '<li data-unit-id="' + escapeHtml(id) + '" data-unit-name="' +
          escapeHtml(String(unit.name || "")) + '"' +
          (duplicate ? ' data-duplicate-name="true"' : "") +
          (unit.included === false ? ' data-excluded-unit="true"' : "") +
          (unit.restricted ? ' data-restricted-unit="true"' : "") + ">" +
          "<strong>" + escapeHtml(String(unit.name || "")) + "</strong> " +
          '<span class="growth-plan-badge">' + escapeHtml(String(unit.kind || "")) + "</span>" +
          (duplicate ? ' <span class="growth-plan-badge" data-duplicate-badge>' +
            escapeHtml(t("goals-plan-duplicate-name", "Duplicate name — use unit ID/slug")) +
            " · " + escapeHtml(String(unit.slug || id)) + "</span>" : "") +
          (unit.included === false ? ' <span class="growth-plan-badge">' +
            escapeHtml(t("goals-plan-excluded-unit", "Excluded")) + "</span>" : "") +
          (unit.restricted ? ' <span class="growth-plan-badge">' +
            escapeHtml(t("goals-plan-restricted-unit", "Restricted")) + "</span>" : "") +
          ' <span class="form-help">' + escapeHtml(t("goals-plan-owner", "Accountable owner")) +
          ": " + lead + "</span>" +
          (childHtml ? "<ul>" + childHtml + "</ul>" : "") +
          "</li>";
      }).join("");
    }
    let html = "<ul class=\"growth-plan-tree\" data-department-tree>" + branch("") + "</ul>";
    const missingRoots = list.filter(function (unit) {
      return unit.parent_id && !list.some(function (candidate) {
        return String(candidate.id) === String(unit.parent_id);
      });
    });
    if (missingRoots.length) {
      html += "<ul class=\"growth-plan-tree\">" + missingRoots.map(function (unit) {
        return '<li data-unit-id="' + escapeHtml(String(unit.id)) + '">' +
          escapeHtml(String(unit.name || "")) + "</li>";
      }).join("") + "</ul>";
    }
    return html;
  }

  function ownersHtml(draft) {
    const rows = (draft.review && Array.isArray(draft.review.owners))
      ? draft.review.owners
      : (draft.org_units || []).filter(function (unit) {
        return unit && unit.kind !== "company";
      }).map(function (unit) {
        return {
          unit_id: unit.id,
          unit_name: unit.name,
          owner_id: unit.lead_user_id,
          owner_name: unit.lead_name,
          missing_accountability: !unit.lead_user_id,
          reason: unit.lead_user_id ? null : "manager_missing",
        };
      });
    if (!rows.length) return "";
    let html = '<section class="growth-plan-section" data-owner-rows><h3>' +
      escapeHtml(t("goals-plan-accountability", "Accountability and managers")) + "</h3>" +
      '<div class="growth-plan-list">';
    rows.forEach(function (row) {
      const missing = row.missing_accountability || !row.owner_id;
      html += '<div class="growth-plan-row" data-owner-unit="' + escapeHtml(String(row.unit_id || "")) + '"' +
        (missing ? ' data-owner-missing="true"' : "") + ">" +
        "<strong>" + escapeHtml(String(row.unit_name || "")) + "</strong>" +
        '<span>' + (missing
          ? '<span class="growth-plan-missing">' +
            escapeHtml(t("goals-plan-owner-missing", "Missing accountable owner")) +
            (row.reason ? " (" + escapeHtml(String(row.reason)) + ")" : "") + "</span>"
          : escapeHtml(String(row.owner_name || row.owner_id))) + "</span></div>";
    });
    return html + "</div></section>";
  }

  function reconciliationHtml(draft) {
    const rec = draft.contribution_reconciliation || {};
    const money = function (value) {
      return value == null || value === "" ? t("goals-plan-not-provided", "Not provided")
        : String(value) + " " + String(draft.currency || "");
    };
    let html = '<section class="growth-plan-section" data-contribution-reconciliation><h3>' +
      escapeHtml(t("goals-plan-contribution-reconciliation", "Contribution reconciliation")) + "</h3>" +
      '<dl class="growth-plan-summary">' +
      G.summaryRow(t("goals-plan-target-delta", "Approved delta"), money(rec.approved_delta || rec.target_delta)) +
      G.summaryRow(t("goals-plan-allocated", "Allocated incremental"), money(rec.allocated_incremental)) +
      G.summaryRow(t("goals-plan-uncovered", "Uncovered"), money(rec.uncovered)) +
      G.summaryRow(t("goals-plan-overallocated", "Over-allocated"), money(rec.over_allocated)) +
      G.summaryRow(t("goals-plan-supporting-total", "Supporting total (not revenue)"), money(rec.supporting_total)) +
      G.summaryRow(t("goals-plan-nonrevenue", "Non-revenue components"),
        (rec.non_revenue_components || []).map(function (kind) {
          return escapeHtml(G.contributionKindLabel(kind));
        }).join(", ") || t("goals-plan-none", "None")) +
      "</dl>";
    if (rec.has_duplicate_coverage) {
      html += '<p class="growth-plan-warning" data-duplicate-coverage>' +
        escapeHtml(t("goals-plan-duplicate-coverage",
          "Duplicate coverage detected: the same delta is attributed more than once.")) + "</p>";
    }
    if (rec.has_over_allocation) {
      html += '<p class="growth-plan-warning" data-over-allocation>' +
        escapeHtml(t("goals-plan-overallocation-detected",
          "Over-allocation detected: contributions exceed the approved delta.")) + "</p>";
    }
    const gap = (rec.gaps || []).find(function (entry) { return entry.reason === "uncovered_delta"; });
    if (rec.has_gap || (rec.has_gap == null && Number(rec.uncovered) > 0)) {
      const question = (gap && gap.question) || t("goals-plan-uncovered-question",
        "How should the uncovered {amount} be closed between departments?",
        { amount: money(rec.uncovered) });
      html += '<p class="growth-plan-gap-question" role="status" data-uncovered-question>' +
        escapeHtml(String(question)) + "</p>";
    }
    ["gaps", "duplicate_coverage", "over_allocations"].forEach(function (field) {
      const rows = rec[field] || [];
      if (!rows.length) return;
      html += '<ul class="growth-plan-detail-list" data-reconciliation-list="' + field + '">';
      rows.forEach(function (row) {
        html += "<li>" + escapeHtml(String(row.reason || field)) +
          (row.amount ? " — " + escapeHtml(money(row.amount)) : "") +
          (row.question ? " — " + escapeHtml(String(row.question)) : "") + "</li>";
      });
      html += "</ul>";
    });
    return html + "</section>";
  }

  function contributionRow(item, index, canEdit) {
    const editable = canEdit && item.editable !== false;
    const amount = item.amount == null ? "" : String(item.amount);
    const owner = item.owner_id
      ? escapeHtml(String(item.owner_id))
      : '<span class="growth-plan-missing">' +
        escapeHtml(t("goals-plan-owner-missing", "Missing accountable owner")) + "</span>";
    const amountCell = editable
      ? '<input type="text" inputmode="decimal" data-contribution-field="amount" aria-label="' +
        escapeHtml(t("goals-plan-amount", "Amount")) + '" value="' + escapeHtml(amount) + '" />'
      : escapeHtml(amount || t("goals-plan-supporting-only", "Supporting only"));
    const rationaleCell = editable
      ? '<input type="text" data-contribution-field="rationale" aria-label="' +
        escapeHtml(t("goals-plan-rationale", "Rationale")) + '" value="' +
        escapeHtml(String(item.rationale || "")) + '" />'
      : escapeHtml(String(item.rationale || ""));
    return '<tr data-contribution-index="' + index + '" data-contribution-key="' +
      escapeHtml(String(item.item_key || "")) + '" data-contribution-unit="' +
      escapeHtml(String(item.unit_id || "")) + '" data-contribution-kind="' +
      escapeHtml(String(item.kind || "")) + '"' +
      (item.counts_toward_revenue === false || String(item.kind) !== "incremental_revenue"
        ? ' data-supports-not-revenue="true"' : "") + ">" +
      "<td><strong>" + escapeHtml(String(item.unit_name || item.scope || "")) + "</strong>" +
      (item.shared_initiative_key ? '<div class="form-help">' +
        escapeHtml(t("goals-plan-shared-initiative", "Shared initiative")) + ": " +
        escapeHtml(String(item.shared_initiative_key)) + "</div>" : "") + "</td>" +
      '<td><span class="growth-plan-badge">' + escapeHtml(G.contributionKindLabel(item.kind)) +
      "</span></td>" +
      "<td>" + escapeHtml(String(item.scope || "")) + "</td>" +
      "<td>" + amountCell + "</td>" +
      "<td>" + escapeHtml(String(item.attribution_rule || "")) + "</td>" +
      "<td>" + owner + "</td>" +
      "<td>" + (item.mutually_exclusive_group
        ? escapeHtml(String(item.mutually_exclusive_group)) : escapeHtml(t("goals-plan-none", "None"))) +
      (item.evidence ? '<div class="form-help">' + escapeHtml(String(item.evidence)) + "</div>" : "") +
      "</td>" +
      "<td>" + rationaleCell + "</td></tr>";
  }

  // The saved reconciliation stays intact until the server accepts an edit.
  // Use minor units and include hidden departments in a detail view.
  G.splitPreview = function (draft, components) {
    const rec = draft.contribution_reconciliation || {};
    const target = String(rec.approved_delta || rec.target_delta || "");
    if (!/^\d+(\.\d{1,3})?$/.test(target) || !G.canEditDraft(draft)) return null;
    const scale = (target.split(".")[1] || "").length;
    const factor = 10n ** BigInt(scale);
    function minor(raw) {
      let text = String(raw || "0").trim().replace(/\s/g, "");
      if (text.includes(",") && text.includes(".")) {
        text = text.lastIndexOf(",") > text.lastIndexOf(".")
          ? text.replace(/\./g, "").replace(",", ".") : text.replace(/,/g, "");
      } else if (/^\d{1,3}([.,]\d{3}){2,}$/.test(text)) {
        text = text.replace(/[.,]/g, "");
      } else text = text.replace(",", ".");
      if (!/^\d{1,19}(\.\d{1,18})?$/.test(text)) return null;
      const [whole, fraction = ""] = text.split(".");
      const digits = fraction.padEnd(scale, "0");
      return BigInt(whole) * factor + BigInt(digits.slice(0, scale) || "0") +
        (Number(digits[scale]) >= 5 ? 1n : 0n);
    }
    const approved = minor(target);
    if (approved == null || approved === 0n) return null;
    let allocated = 0n;
    for (const item of components) {
      if (item.kind !== "incremental_revenue") continue;
      const amount = minor(item.amount);
      if (amount == null || (item.currency && item.currency !== draft.currency)) return null;
      allocated += amount;
    }
    const show = function (n) {
      return String(n / factor) + (scale ? "." + String(n % factor).padStart(scale, "0") : "");
    };
    return {
      allocated: show(allocated),
      uncovered: allocated < approved ? show(approved - allocated) : null,
      over: allocated > approved ? show(allocated - approved) : null,
    };
  };

  G.bindSplitPreview = function (root, table) {
    const output = root.querySelector("[data-split-preview]");
    if (!output) return;
    table.addEventListener("input", function (event) {
      if (event.target.getAttribute("data-contribution-field") !== "amount") return;
      const draft = G.currentDraft;
      const split = G.splitPreview(draft, G.collectContributions());
      if (!split) { output.textContent = ""; return; }
      const currency = " " + draft.currency;
      let text = t("goals-plan-unsaved-split", "Unsaved allocation") + " · " +
        t("goals-plan-allocated", "Allocated incremental") + " " + split.allocated + currency;
      if (split.uncovered) text += " · " + t("goals-plan-uncovered-question",
        "How should the uncovered {amount} be closed between departments?",
        { amount: split.uncovered + currency });
      if (split.over) text += " · " + t("goals-plan-overallocated", "Over-allocated") +
        " " + split.over + currency;
      output.textContent = text;
    });
  };

  function tableHtml(draft, contributions, canEdit) {
    const list = Array.isArray(contributions) ? contributions : [];
    let html = '<section class="growth-plan-section" data-contribution-section><h3>' +
      escapeHtml(t("goals-plan-contributions", "Department contributions")) + "</h3>";
    if (!list.length) {
      return html + '<p class="form-help" data-empty-contributions>' +
        escapeHtml(t("goals-plan-empty-contributions",
          "No departments were added because none were provided.")) + "</p></section>";
    }
    if (canEdit) html += '<div data-split-preview role="status" aria-live="polite"></div>';
    html += '<div class="growth-plan-table-wrap"><table class="growth-plan-table" data-contribution-table>' +
      "<thead><tr>" +
      "<th>" + escapeHtml(t("goals-plan-department", "Department")) + "</th>" +
      "<th>" + escapeHtml(t("goals-plan-kind", "Contribution kind")) + "</th>" +
      "<th>" + escapeHtml(t("goals-plan-scope", "Scope")) + "</th>" +
      "<th>" + escapeHtml(t("goals-plan-amount", "Amount")) + "</th>" +
      "<th>" + escapeHtml(t("goals-plan-attribution", "Attribution rule")) + "</th>" +
      "<th>" + escapeHtml(t("goals-plan-owner", "Accountable owner")) + "</th>" +
      "<th>" + escapeHtml(t("goals-plan-exclusivity", "Exclusivity / evidence")) + "</th>" +
      "<th>" + escapeHtml(t("goals-plan-rationale", "Rationale")) + "</th>" +
      "</tr></thead><tbody>";
    list.forEach(function (item, index) {
      html += contributionRow(item, index, canEdit);
    });
    html += "</tbody></table></div>";
    html += '<p class="form-help">' + escapeHtml(t("goals-plan-pipeline-note",
      "Pipeline, bookings, avoided losses, completed work and supporting indicators do not count toward actual revenue.")) + "</p>";
    return html + "</section>";
  }

  function objectiveTreeHtml(draft, objectives) {
    const list = Array.isArray(objectives) ? objectives : [];
    if (!list.length) {
      return '<section class="growth-plan-section" data-growth-plan-objectives><h3>' +
        escapeHtml(t("goals-plan-objectives", "Objectives and key results")) + "</h3>" +
        '<p class="form-help">' + escapeHtml(t("goals-plan-empty-objectives",
          "No objectives were proposed.")) + "</p></section>";
    }
    const byKey = {};
    list.forEach(function (item) { byKey[String(item.item_key || "")] = item; });
    const children = {};
    const roots = [];
    list.forEach(function (item) {
      const key = String(item.item_key || "");
      const parent = item.parent_key && byKey[String(item.parent_key)];
      if (parent) (children[String(item.parent_key)] = children[String(item.parent_key)] || []).push(item);
      else roots.push(item);
    });
    const unitName = function (unitId) {
      if (!unitId) return t("goals-plan-company-wide", "Company-wide");
      const unit = (draft.org_units || []).find(function (entry) {
        return String(entry.id) === String(unitId);
      });
      return unit ? unit.name : String(unitId);
    };
    const ownerText = function (item) {
      if (item && item.owner_id) return String(item.owner_id);
      const reason = item && item.owner_missing_reason
        ? " (" + String(item.owner_missing_reason) + ")" : "";
      return t("goals-plan-owner-missing", "Missing accountable owner") + reason;
    };
    function renderNode(objective) {
      const key = String(objective.item_key || objective.id || "");
      const dependencies = Array.isArray(objective.dependencies) && objective.dependencies.length
        ? objective.dependencies.map(String).join(", ")
        : t("goals-plan-none", "None");
      const reused = objective.reused_objective_id || objective.state === "reuse";
      let html = '<li data-objective-key="' + escapeHtml(key) + '" data-objective-level="' +
        escapeHtml(String(objective.level || "")) + '"' +
        (reused ? ' data-reused-objective-id="' +
          escapeHtml(String(objective.reused_objective_id || "reuse")) + '"' : "") +
        (objective.owner_id ? "" : ' data-owner-missing="true"') + ">" +
        "<strong>" + escapeHtml(String(objective.title || "")) + "</strong>" +
        (reused ? ' <span class="growth-plan-badge">' +
          escapeHtml(t("goals-plan-reuse-existing", "Reuse existing objective")) + "</span>" : "") +
        '<dl class="growth-plan-summary">' +
        G.summaryRow(t("goals-plan-level", "Level"), G.humanValue(objective.level)) +
        G.summaryRow(t("goals-plan-unit", "Unit"),
          escapeHtml(String(objective.unit_id ? unitName(objective.unit_id) : unitName(null)))) +
        G.summaryRow(t("goals-plan-owner", "Accountable owner"), escapeHtml(ownerText(objective))) +
        G.summaryRow(t("goals-plan-cadence", "Cadence"), G.humanValue(objective.cadence)) +
        G.summaryRow(t("goals-plan-dependencies", "Dependencies"), escapeHtml(dependencies)) +
        G.summaryRow(t("goals-plan-rationale", "Rationale"), G.humanValue(objective.rationale)) +
        "</dl>";
      const keyResults = Array.isArray(objective.key_results) ? objective.key_results : [];
      if (keyResults.length) {
        html += '<ul class="growth-plan-key-results">';
        keyResults.forEach(function (kr) {
          html += '<li data-key-result-key="' + escapeHtml(String(kr.item_key || "")) + '">' +
            "<strong>" + escapeHtml(String(kr.title || "")) + "</strong>" +
            '<dl class="growth-plan-summary">' +
            G.summaryRow(t("goals-plan-baseline", "Baseline"), G.humanValue(kr.baseline)) +
            G.summaryRow(t("goals-plan-target", "Target"), G.humanValue(kr.target)) +
            G.summaryRow(t("goals-plan-unit", "Unit"), G.humanValue(kr.unit)) +
            G.summaryRow(t("goals-plan-owner", "Accountable owner"), escapeHtml(ownerText(kr))) +
            G.summaryRow(t("goals-plan-cadence", "Cadence"), G.humanValue(kr.cadence)) +
            G.summaryRow(t("goals-plan-attribution", "Attribution rule"),
              G.humanValue(kr.attribution_rule)) +
            G.summaryRow(t("goals-plan-rationale", "Rationale"), G.humanValue(kr.rationale)) +
            "</dl></li>";
        });
        html += "</ul>";
      }
      const kids = children[key] || [];
      if (kids.length) {
        html += "<ul>" + kids.map(renderNode).join("") + "</ul>";
      }
      return html + "</li>";
    }
    return '<section class="growth-plan-section" data-growth-plan-objectives><h3>' +
      escapeHtml(t("goals-plan-objectives", "Objectives and key results")) + "</h3>" +
      '<ul class="growth-plan-objective-tree">' + roots.map(renderNode).join("") + "</ul></section>";
  }

  G.cascadeHtml = function (draft, objectives, contributions) {
    const canEdit = G.canEditDraft(draft);
    const units = draft.org_units || [];
    let html = '<section class="growth-plan-section" data-cascade-tree><h3>' +
      escapeHtml(t("goals-plan-department-tree", "Department tree")) + "</h3>" +
      '<p class="form-help">' + escapeHtml(t("goals-plan-org-units-count",
        "{count} authorized org units", { count: units.length })) + "</p>" +
      '<div class="growth-plan-cascade-grid" data-cascade-grid>' +
      '<div data-cascade-tree-column>' + treeHtml(units) + ownersHtml(draft) + "</div>" +
      tableHtml(draft, contributions, canEdit) + "</div></section>";
    html += objectiveTreeHtml(draft, objectives);
    html += reconciliationHtml(draft);
    return html;
  };
})(window.__gbGoals = window.__gbGoals || {});
