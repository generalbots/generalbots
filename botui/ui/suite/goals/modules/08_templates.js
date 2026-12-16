// #3253 — template library: gallery, preview, apply and admin CRUD.
// Loaded after 05_crud.js (uses the same notification/modal conventions).
(function (app) {
  "use strict";

  const { escapeHtml, showNotification } = app;

  function t(key, fallback) {
    return typeof window.gbT === "function" ? window.gbT(key, fallback) : fallback;
  }

  function apiUrl(path) {
    return path;
  }

  function currentPeriod() {
    const select = document.getElementById("period-select");
    const value = (select && select.value) || "";
    // #3251 — "all" is a filter, not a period key; applying a template needs a
    // concrete period.
    if (value && value !== "all") return value;
    return "q" + (Math.floor(new Date().getMonth() / 3) + 1) + "-" + new Date().getFullYear();
  }

  function ask(message, fallback) {
    return new Promise(function (resolve) {
      if (window.GBModal && typeof window.GBModal.confirm === "function") {
        let settled = false;
        const result = window.GBModal.confirm(
          message,
          t("modal-confirm-title", "Confirm Action"),
          function () { settled = true; resolve(true); },
          function () { settled = true; resolve(false); }
        );
        if (!settled && typeof result === "boolean") resolve(result);
        return;
      }
      if (window.gbLogError) window.gbLogError(new Error("GBModal unavailable"), "goals-confirm");
      resolve(false);
    });
  }

  function notice(message, type) {
    showNotification(message, type || "info");
  }

  async function readError(response) {
    try {
      const body = await response.json();
      return {
        status: response.status,
        code: body && body.code,
        field: body && body.field,
      };
    } catch (error) {
      return { status: response.status, code: null, field: null };
    }
  }

  function periodKindLabel(kind) {
    const labels = {
      month: t("goals-template-kind-month", "Monthly"),
      quarter: t("goals-template-kind-quarter", "Quarterly"),
      half: t("goals-template-kind-half", "Half-yearly"),
      annual: t("goals-template-kind-annual", "Annual"),
    };
    return labels[kind] || kind || "";
  }

  function renderGallery(templates) {
    const host = document.getElementById("goal-template-gallery");
    if (!host) return;
    if (!templates.length) {
      host.innerHTML = '<p class="template-empty">' +
        escapeHtml(t("goals-template-empty", "No templates yet")) + "</p>";
      return;
    }
    host.innerHTML = templates.map(function (template) {
      const system = template.is_system
        ? '<span class="template-badge">' + escapeHtml(t("goals-template-system", "System")) + "</span>"
        : "";
      const tags = (template.tags || []).map(function (tag) {
        return '<span class="template-tag">' + escapeHtml(tag) + "</span>";
      }).join("");
      const actions = [
        '<button type="button" class="template-action" data-template-apply="' + template.id + '">' +
          escapeHtml(t("goals-template-apply", "Apply")) + "</button>",
      ];
      if (!template.is_system) {
        actions.push('<button type="button" class="template-action" data-template-edit="' + template.id + '">' +
          escapeHtml(t("goals-template-edit", "Edit template")) + "</button>");
        actions.push('<button type="button" class="template-action template-action-danger" data-template-delete="' + template.id + '">' +
          escapeHtml(t("goals-template-delete", "Delete template")) + "</button>");
      }
      return '<article class="template-card">' +
        '<header class="template-card-header"><h3>' + escapeHtml(template.name) + "</h3>" + system + "</header>" +
        '<p class="template-card-description">' + escapeHtml(template.description || "") + "</p>" +
        '<div class="template-meta">' +
          '<span class="template-category">' + escapeHtml(template.category || "") + "</span>" +
          '<span class="template-kind">' + escapeHtml(periodKindLabel(template.period_kind)) + "</span>" +
          '<span class="template-count">' + escapeHtml(String((template.key_result_templates || []).length)) + " KR</span>" +
          '<span class="template-usage">' + escapeHtml(t("goals-template-usage", "Usage count")) + ": " + escapeHtml(String(template.usage_count || 0)) + "</span>" +
        "</div>" +
        (tags ? '<div class="template-tags">' + tags + "</div>" : "") +
        '<footer class="template-actions">' + actions.join("") + "</footer>" +
        "</article>";
    }).join("");
  }

  async function loadTemplates() {
    const host = document.getElementById("goal-template-gallery");
    if (host) {
      host.innerHTML = '<p class="template-empty">' + escapeHtml(t("status-loading", "Loading...")) + "</p>";
    }
    try {
      const response = await fetch(apiUrl("/api/goals/templates"), {
        headers: { Accept: "application/json" },
      });
      if (!response.ok) throw new Error("templates: HTTP " + response.status);
      const templates = await response.json();
      app.templates = Array.isArray(templates) ? templates : [];
      renderGallery(app.templates);
      populateTemplatePicker();
    } catch (error) {
      if (host) {
        host.innerHTML = '<p class="template-empty">' +
          escapeHtml(t("goals-template-load-failed", "Templates could not be loaded.")) + "</p>";
      }
      console.error("goals templates load failed", error);
    }
  }

  function findTemplate(id) {
    return (app.templates || []).find(function (template) { return template.id === id; });
  }

  async function applyTemplate(id) {
    const template = findTemplate(id);
    if (!template) return;
    const period = currentPeriod();
    const confirmed = await ask(
      t("goals-template-apply-period", "Apply to period") + " " + period + " — " + template.name,
      period
    );
    if (!confirmed) return;
    let response = await postApply(id, { period: period });
    if (response.status === 409 && response.code === "template_already_applied") {
      const copy = await ask(
        t("goals-template-copy-confirm", "This template was already applied to this period. Create an independent copy?"),
        template.name
      );
      if (!copy) return;
      response = await postApply(id, { period: period, copy: true });
    }
    if (response.ok) {
      notice(t("goals-template-applied", "Template applied."), "success");
      document.body.dispatchEvent(new Event("objectiveCreated"));
      if (typeof app.loadObjectives === "function") app.loadObjectives();
      if (typeof window.loadGoalsStats === "function") window.loadGoalsStats();
      loadTemplates();
      return;
    }
    if (response.code === "template_permission") {
      notice(t("goals-template-permission", "Only the creator or an admin can change this template."), "error");
    } else if (response.code === "template_invalid" || response.code === "template_invalid_skeleton") {
      notice(t("goals-template-invalid", "The template is not valid."), "error");
    } else {
      notice(t("goals-template-duplicate", "Already applied to this period."), "error");
    }
  }

  async function postApply(id, body) {
    try {
      const response = await fetch(apiUrl("/api/goals/templates/" + id + "/apply"), {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify(body),
      });
      const parsed = await readError(response);
      return Object.assign({ ok: response.ok }, parsed);
    } catch (error) {
      console.error("goals template apply failed", error);
      return { ok: false, status: 0, code: null };
    }
  }

  function formatKeyResultLine(kr) {
    return [
      kr.title,
      (kr.metric_type || "number"),
      kr.suggested_target == null ? "" : kr.suggested_target,
      kr.weight == null ? 1 : kr.weight,
      kr.scoring_type || "linear",
    ].join(" | ");
  }

  function openEditor(template) {
    const host = document.getElementById("goals-modal");
    if (!host) return;
    const isEdit = Boolean(template && template.id);
    const originalKeyResults = isEdit
      ? (template.key_result_templates || []).map(function (kr) { return Object.assign({}, kr); })
      : [];
    const keyResults = isEdit
      ? originalKeyResults.map(formatKeyResultLine).join("\n")
      : "First key result | number | 100 | 1 | linear";
    host.classList.add("open");
    host.innerHTML =
      '<div class="modal-header"><h3>' +
      escapeHtml(isEdit ? t("goals-template-edit", "Edit template") : t("goals-template-new", "New template")) +
      '</h3><button class="btn-close" type="button" data-template-cancel>&times;</button></div>' +
      '<form class="objective-form" id="goal-template-form">' +
      field(t("goals-template-name", "Name"), '<input type="text" name="name" required value="' + escapeHtml(isEdit ? template.name : "") + '" />') +
      field(t("goals-template-description", "Description"), '<textarea name="description" rows="2">' + escapeHtml(isEdit ? (template.description || "") : "") + "</textarea>") +
      field(t("goals-template-category", "Category"), '<input type="text" name="category" value="' + escapeHtml(isEdit ? (template.category || "") : "") + '" />') +
      field(t("goals-template-period-kind", "Period"), periodSelect(isEdit ? template.period_kind : "quarter")) +
      field(t("goals-template-tags", "Tags") + " (" + t("goals-template-tags-help", "Comma separated") + ")", '<input type="text" name="tags" value="' + escapeHtml(isEdit ? (template.tags || []).join(", ") : "") + '" />') +
      field(t("goals-template-objective-title", "Objective title"), '<input type="text" name="objective_title" required value="' + escapeHtml(isEdit ? template.objective_template.title : "") + '" />') +
      field(t("goals-template-objective-description", "Objective description"), '<textarea name="objective_description" rows="2">' + escapeHtml(isEdit ? template.objective_template.description : "") + "</textarea>") +
      field(t("goals-template-key-results", "Key results") + " (" + t("goals-template-key-result-help", "title | metric | target | weight | scoring") + ")", '<textarea name="key_results" rows="5" required>' + escapeHtml(keyResults) + "</textarea>") +
      '<div class="form-actions"><button type="button" class="btn btn-secondary" data-template-cancel>' +
      escapeHtml(t("goals-template-cancel", "Cancel")) + "</button>" +
      '<button type="submit" class="btn btn-primary">' + escapeHtml(t("goals-template-save", "Save template")) + "</button></div></form>";
    host.querySelectorAll("[data-template-cancel]").forEach(function (button) {
      button.addEventListener("click", function () { host.innerHTML = ""; host.classList.remove("open"); });
    });
    const form = document.getElementById("goal-template-form");
    if (form) {
      form.__templateKeyResults = originalKeyResults;
      form.__initialKeyResults = keyResults;
      form.addEventListener("submit", function (event) {
        event.preventDefault();
        saveTemplate(isEdit ? template.id : null, form);
      });
    }
  }

  function field(label, input) {
    return '<div class="form-group"><label>' + escapeHtml(label) + "</label>" + input + "</div>";
  }

  function periodSelect(selected) {
    const kinds = [
      ["month", t("goals-template-kind-month", "Monthly")],
      ["quarter", t("goals-template-kind-quarter", "Quarterly")],
      ["half", t("goals-template-kind-half", "Half-yearly")],
      ["annual", t("goals-template-kind-annual", "Annual")],
    ];
    return '<select name="period_kind">' + kinds.map(function (kind) {
      return '<option value="' + kind[0] + '"' + (kind[0] === selected ? " selected" : "") + ">" +
        escapeHtml(kind[1]) + "</option>";
    }).join("") + "</select>";
  }

  function optionalNumber(raw, fallback) {
    const text = String(raw == null ? "" : raw).trim();
    if (text === "") return fallback;
    const value = Number(text);
    return Number.isFinite(value) ? value : fallback;
  }

  function splitKeyResultLine(line) {
    const raw = String(line || "");
    let rest = raw;
    const tail = [];
    for (let i = 0; i < 4; i += 1) {
      const at = rest.lastIndexOf(" | ");
      if (at === -1) break;
      tail.unshift(rest.slice(at + 3).trim());
      rest = rest.slice(0, at);
    }
    if (tail.length === 4) {
      return {
        title: rest.trim(),
        metric_type: tail[0] || "number",
        suggested_target: optionalNumber(tail[1], null),
        weight: optionalNumber(tail[2], 1),
        scoring_type: tail[3] || "linear",
      };
    }
    const parts = raw.split("|").map(function (part) { return part.trim(); });
    return {
      title: parts[0] || raw,
      metric_type: parts[1] || "number",
      suggested_target: optionalNumber(parts[2], null),
      weight: optionalNumber(parts[3], 1),
      scoring_type: parts[4] || "linear",
    };
  }

  function keyResultProjection(item) {
    return [
      String(item.title || "").trim(),
      item.metric_type || "number",
      item.suggested_target == null ? "" : Number(item.suggested_target),
      item.weight == null ? 1 : Number(item.weight),
      item.scoring_type || "linear",
    ].join("|");
  }

  function keyResultMatch(row, original) {
    const nonTitle = [
      (original.metric_type || "number") === row.metric_type,
      (original.suggested_target == null ? "" : Number(original.suggested_target)) ===
        (row.suggested_target == null ? "" : Number(row.suggested_target)),
      (original.weight == null ? 1 : Number(original.weight)) === Number(row.weight),
      (original.scoring_type || "linear") === row.scoring_type,
    ].filter(Boolean).length;
    const title = String(original.title || "").trim() === String(row.title || "").trim();
    return { score: nonTitle + (title ? 1 : 0), nonTitle: nonTitle };
  }

  function parseKeyResults(raw, originals) {
    const rows = String(raw || "").replace(/\r\n?/g, "\n").split("\n")
      .map(function (line) { return line.trim(); })
      .filter(Boolean).map(splitKeyResultLine);
    const remaining = (originals || []).map(function (kr, index) {
      return { kr: kr || {}, index: index, used: false };
    });
    const matches = new Array(rows.length).fill(null);
    // Exact visible projections first, independent of row order. Nearest
    // original index breaks ties between duplicate rows so editing one of
    // them keeps the hidden metadata on the other one intact.
    rows.forEach(function (row, rowIndex) {
      const key = keyResultProjection(row);
      let best = null;
      let bestDistance = Infinity;
      remaining.forEach(function (entry) {
        if (entry.used || keyResultProjection(entry.kr) !== key) return;
        const distance = Math.abs(entry.index - rowIndex);
        if (!best || distance < bestDistance) { best = entry; bestDistance = distance; }
      });
      if (best) { best.used = true; matches[rowIndex] = best.kr; }
    });
    // Changed rows are paired one-to-one by resemblance; a title match alone
    // never counts, so a replaced row cannot silently inherit hidden fields.
    const candidates = [];
    rows.forEach(function (row, rowIndex) {
      if (matches[rowIndex]) return;
      remaining.forEach(function (entry) {
        if (entry.used) return;
        const match = keyResultMatch(row, entry.kr);
        if (match.nonTitle < 2) return;
        candidates.push({
          rowIndex: rowIndex,
          entry: entry,
          score: match.score,
          distance: Math.abs(entry.index - rowIndex),
        });
      });
    });
    candidates.sort(function (left, right) {
      return (right.score - left.score) ||
        (left.distance - right.distance) ||
        (left.rowIndex - right.rowIndex) ||
        (left.entry.index - right.entry.index);
    });
    candidates.forEach(function (candidate) {
      if (matches[candidate.rowIndex] || candidate.entry.used) return;
      candidate.entry.used = true;
      matches[candidate.rowIndex] = candidate.entry.kr;
    });
    return rows.map(function (row, index) {
      const original = matches[index];
      if (!original) return row;
      return Object.assign({}, original, {
        title: row.title,
        metric_type: row.metric_type,
        suggested_target: row.suggested_target,
        weight: row.weight,
        scoring_type: row.scoring_type,
      });
    });
  }

  async function saveTemplate(id, form) {
    const data = new FormData(form);
    const rawKeyResults = data.get("key_results");
    const keyResults = parseKeyResults(rawKeyResults, form.__templateKeyResults);
    const payload = {
      name: String(data.get("name") || "").trim(),
      description: String(data.get("description") || "").trim(),
      category: String(data.get("category") || "").trim(),
      period_kind: String(data.get("period_kind") || "quarter"),
      tags: String(data.get("tags") || "").split(",").map(function (tag) { return tag.trim(); }).filter(Boolean),
      objective: {
        title: String(data.get("objective_title") || "").trim(),
        description: String(data.get("objective_description") || "").trim(),
      },
    };
    if (!id || rawKeyResults !== form.__initialKeyResults) payload.key_results = keyResults;
    try {
      const response = await fetch(id ? "/api/goals/templates/" + id : "/api/goals/templates", {
        method: id ? "PUT" : "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify(payload),
      });
      if (!response.ok) {
        const parsed = await readError(response);
        notice(
          parsed.code === "template_not_owner" || parsed.code === "template_system_read_only"
            ? t("goals-template-permission", "Only the creator or an admin can change this template.")
            : t("goals-template-invalid", "The template is not valid."),
          "error"
        );
        return;
      }
      notice(t("goals-template-saved", "Template saved."), "success");
      const host = document.getElementById("goals-modal");
      if (host) { host.innerHTML = ""; host.classList.remove("open"); }
      loadTemplates();
    } catch (error) {
      console.error("goals template save failed", error);
      notice(t("goals-template-invalid", "The template is not valid."), "error");
    }
  }

  async function deleteTemplate(id) {
    const confirmed = await ask(
      t("goals-template-delete-confirm", "Delete this template? Objectives already created from it stay."),
      "delete"
    );
    if (!confirmed) return;
    try {
      const response = await fetch("/api/goals/templates/" + id, { method: "DELETE" });
      if (!response.ok) {
        const parsed = await readError(response);
        notice(
          parsed.code === "template_not_owner" || parsed.code === "template_system_read_only"
            ? t("goals-template-permission", "Only the creator or an admin can change this template.")
            : t("goals-template-invalid", "The template is not valid."),
          "error"
        );
        return;
      }
      notice(t("goals-template-deleted", "Template deleted."), "success");
      loadTemplates();
    } catch (error) {
      console.error("goals template delete failed", error);
    }
  }

  function populateTemplatePicker() {
    const select = document.getElementById("goal-template-select");
    if (!select || !app.templates) return;
    const blank = '<option value="">' + escapeHtml(t("goals-template-none", "Blank objective")) + "</option>";
    select.innerHTML = blank + app.templates.map(function (template) {
      return '<option value="' + template.id + '">' + escapeHtml(template.name) + "</option>";
    }).join("");
  }

  function prefillFromTemplate(templateId) {
    const template = findTemplate(templateId);
    if (!template) return;
    const form = document.querySelector("#goals-modal .objective-form");
    if (!form) return;
    const title = form.querySelector('[name="title"]');
    const description = form.querySelector('[name="description"]');
    if (title) title.value = template.objective_template.title;
    if (description) description.value = template.objective_template.description;
  }

  document.addEventListener("click", function (event) {
    const apply = event.target.closest("[data-template-apply]");
    if (apply) { applyTemplate(apply.getAttribute("data-template-apply")); return; }
    const edit = event.target.closest("[data-template-edit]");
    if (edit) { openEditor(findTemplate(edit.getAttribute("data-template-edit"))); return; }
    const remove = event.target.closest("[data-template-delete]");
    if (remove) { deleteTemplate(remove.getAttribute("data-template-delete")); }
  });

  document.addEventListener("change", function (event) {
    if (event.target && event.target.id === "goal-template-select") {
      prefillFromTemplate(event.target.value);
    }
  });

  document.body.addEventListener("htmx:afterSwap", function (event) {
    if (event.target && event.target.id === "goals-modal") {
      populateTemplatePicker();
    }
  });

  function createGoalTemplate() {
    openEditor(null);
  }

  Object.assign(app, {
    templates: [],
    loadTemplates,
    applyTemplate,
    openEditor,
    createGoalTemplate,
    deleteTemplate,
    populateTemplatePicker,
  });
  window.createGoalTemplate = createGoalTemplate;
  window.loadGoalTemplates = loadTemplates;
})(window.__gbGoals = window.__gbGoals || {});
