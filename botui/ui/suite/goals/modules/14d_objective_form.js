// #3251 — the level field of the objective forms.
//
// Both writes carry the hierarchy: the New Objective fragment served by
// `/api/ui/goals/new-objective` is enhanced in place (it owns the owner and
// period lists), and editing renders the same level block so an objective can
// be re-levelled. The level is validated before the request with the same
// `unit_required` / `unit_not_allowed` reasons the server answers with, and a
// server refusal is rendered on the field instead of as a generic toast.
(function (app) {
  "use strict";

  const { t, escapeHtml } = app;

  function fieldValue(form, name) {
    const field = form && form.querySelector ? form.querySelector('[name="' + name + '"]') : null;
    if (!field) return "";
    return String(field.value == null ? "" : field.value).trim();
  }

  function collectObjectiveForm(form) {
    return {
      title: fieldValue(form, "title"),
      description: fieldValue(form, "description"),
      level: app.normalizeLevel(fieldValue(form, "level")) || "individual",
      department_id: fieldValue(form, "department_id"),
      team_id: fieldValue(form, "team_id"),
      owner_id: fieldValue(form, "owner_id"),
      period: fieldValue(form, "period"),
      period_start: fieldValue(form, "period_start"),
      period_end: fieldValue(form, "period_end"),
      visibility: fieldValue(form, "visibility"),
    };
  }

  // The body of the write. A create omits an empty unit (the API default is
  // `individual`, which owns none); an update sends `null` so a level change
  // can clear a unit the new level cannot carry.
  function buildObjectivePayload(form, objective) {
    const values = collectObjectiveForm(form);
    const payload = {
      level: values.level,
      title: values.title,
      description: values.description,
    };
    if (objective) {
      payload.department_id = values.department_id || null;
      payload.team_id = values.team_id || null;
      return payload;
    }
    if (values.department_id) payload.department_id = values.department_id;
    if (values.team_id) payload.team_id = values.team_id;
    if (values.owner_id) payload.owner_id = values.owner_id;
    if (values.period) payload.period = values.period;
    if (values.period_start) payload.period_start = values.period_start;
    if (values.period_end) payload.period_end = values.period_end;
    if (values.visibility) payload.visibility = values.visibility;
    return payload;
  }

  function unitDatalist(key, values) {
    if (!values.length) return "";
    return '<datalist id="goal-' + key + '-options">' +
      values.map(function (value) {
        return '<option value="' + escapeHtml(value) + '"></option>';
      }).join("") + "</datalist>";
  }

  function unitGroupHtml(key, labelKey, labelFallback, value) {
    const departments = app.unitSuggestions("department_id");
    const teams = app.unitSuggestions("team_id");
    const values = key === "team_id" ? teams : departments;
    return (
      '<div class="form-group" data-goal-unit="' + key + '">' +
        '<label for="goal-' + key + '">' + escapeHtml(t(labelKey, labelFallback)) + "</label>" +
        '<input type="text" id="goal-' + key + '" name="' + key + '" autocomplete="off"' +
        ' list="goal-' + key + '-options" value="' + escapeHtml(value || "") + '" />' +
        unitDatalist(key, values) +
      "</div>"
    );
  }

  // Level select + help + the two unit fields + the field error region.
  function goalLevelFieldsHtml(objective) {
    const level = app.normalizeLevel(objective && objective.level) || "individual";
    return (
      '<div class="form-group" data-goal-level-group>' +
        '<label for="goal-level">' + escapeHtml(t("goals-level-label", "Level")) + "</label>" +
        '<select id="goal-level" name="level">' + app.levelOptions(level, null) + "</select>" +
        '<p class="form-help" id="goal-level-help">' + escapeHtml(app.levelHelp(level)) + "</p>" +
      "</div>" +
      unitGroupHtml("department_id", "goals-level-field-department", "Department",
        objective && objective.department_id) +
      unitGroupHtml("team_id", "goals-level-field-team", "Team", objective && objective.team_id) +
      '<p class="form-help" data-goal-unit-hint>' +
        escapeHtml(t("goals-level-unit-hint",
          "Paste the id from your organization directory. A company objective carries no unit.")) +
      "</p>" +
      '<p class="goal-field-error" role="alert" hidden></p>'
    );
  }

  function unitRow(form, key) {
    return form.querySelector('[data-goal-unit="' + key + '"]');
  }

  // Show only the units the chosen level may carry and explain why. Switching
  // to a level that cannot own a unit clears the value, so the form never sends
  // a pair the server would refuse with `unit_not_allowed`.
  function syncLevelFields(form) {
    if (!form) return;
    const level = app.normalizeLevel(fieldValue(form, "level")) || "individual";
    const help = form.querySelector("#goal-level-help");
    if (help) help.textContent = app.levelHelp(level);
    const department = unitRow(form, "department_id");
    const team = unitRow(form, "team_id");
    const departmentField = form.querySelector('[name="department_id"]');
    const teamField = form.querySelector('[name="team_id"]');
    const hideDepartment = level === "company";
    const hideTeam = level === "company" || level === "department";
    if (department) department.hidden = hideDepartment;
    if (team) team.hidden = hideTeam;
    if (departmentField) {
      if (hideDepartment) departmentField.value = "";
      departmentField.required = level === "department" || level === "team";
    }
    if (teamField) {
      if (hideTeam) teamField.value = "";
      teamField.required = level === "team";
    }
    return level;
  }

  function errorRegion(form) {
    return form.querySelector(".goal-field-error");
  }

  function clearFieldError(form) {
    const region = errorRegion(form);
    if (region) {
      region.hidden = true;
      region.textContent = "";
    }
    const fields = form.querySelectorAll("[aria-invalid]");
    Array.prototype.forEach.call(fields, function (field) {
      field.removeAttribute("aria-invalid");
    });
  }

  function showFieldError(form, messageKey, fallback, field) {
    const region = errorRegion(form);
    if (region) {
      region.hidden = false;
      region.textContent = t(messageKey, fallback);
    }
    const control = field ? form.querySelector('[name="' + field + '"]') : null;
    if (control) {
      control.setAttribute("aria-invalid", "true");
      if (typeof control.focus === "function") control.focus();
    }
    if (typeof app.announce === "function") app.announce(t(messageKey, fallback));
  }

  // Validate with the server's contract, then write. The refusal the API sends
  // (`422 illegal_hierarchy`, `reason`) lands on the same field error region.
  async function submitObjective(form, objective) {
    clearFieldError(form);
    const values = collectObjectiveForm(form);
    if (!values.title) {
      showFieldError(form, "goals-objective-title-required", "An objective needs a title.", "title");
      return;
    }
    const check = app.validateLevelUnits(values.level, values.department_id, values.team_id);
    if (!check.ok) {
      showFieldError(form, app.levelErrorKey(check.reason), app.levelErrorText(check.reason), check.field);
      return;
    }
    const payload = buildObjectivePayload(form, objective);
    if (typeof app.createObjective !== "function" || typeof app.updateObjective !== "function") {
      return;
    }
    const result = objective
      ? await app.updateObjective(objective.id, payload)
      : await app.createObjective(payload);
    if (result && result.ok) return;
    if (result && (result.reason || result.code === "illegal_hierarchy")) {
      showFieldError(form, app.levelErrorKey(result.reason),
        app.levelErrorText(result.reason), null);
    }
  }

  function closeForm() {
    if (typeof app.closeCreateObjectiveModal === "function") app.closeCreateObjectiveModal();
  }

  function canRenderForm() {
    return !!document.getElementById("goals-modal");
  }

  // Create is the server fragment (owner list, period list, template picker);
  // only the hierarchy block is added, and the submit is moved to JSON.
  function enhanceCreateForm() {
    const host = document.getElementById("goals-modal");
    if (!host) return false;
    const form = host.querySelector("form.objective-form");
    if (!form || form.getAttribute("data-goal-level-ready") === "true") return false;
    const actions = form.querySelector(".form-actions");
    if (!actions) return false;
    actions.insertAdjacentHTML("beforebegin", goalLevelFieldsHtml(null));
    form.setAttribute("data-goal-level-ready", "true");
    ["hx-post", "hx-swap", "hx-on::after-request", "hx-on::afterRequest"].forEach(function (name) {
      form.removeAttribute(name);
    });
    form.addEventListener("submit", function (event) {
      event.preventDefault();
      submitObjective(form, null);
    });
    form.addEventListener("change", function (event) {
      if (event.target && event.target.getAttribute("name") === "level") syncLevelFields(form);
    });
    syncLevelFields(form);
    return true;
  }

  // Editing renders the same level block with the stored values.
  function openObjectiveForm(objective) {
    if (!canRenderForm()) return false;
    const host = document.getElementById("goals-modal");
    const editing = !!(objective && objective.id);
    host.classList.add("open");
    host.innerHTML =
      '<div class="modal-header"><h3>' +
        escapeHtml(editing
          ? t("goals-objective-form-edit", "Edit objective")
          : t("goals-new-objective", "New Objective")) +
        '</h3><button class="btn-close" type="button" data-goal-form-cancel>&times;</button></div>' +
      '<form class="objective-form" data-goal-level-ready="true">' +
        '<div class="form-group"><label for="goal-title">' +
          escapeHtml(t("goals-objective-title-field", "Title")) + "</label>" +
          '<input type="text" id="goal-title" name="title" required value="' +
            escapeHtml(editing ? objective.title || "" : "") + '" /></div>' +
        '<div class="form-group"><label for="goal-description">' +
          escapeHtml(t("goals-objective-description-field", "Description")) + "</label>" +
          '<textarea id="goal-description" name="description" rows="3">' +
            escapeHtml(editing ? objective.description || "" : "") + "</textarea></div>" +
        goalLevelFieldsHtml(objective) +
        '<div class="form-actions">' +
          '<button type="button" class="btn btn-secondary" data-goal-form-cancel>' +
            escapeHtml(t("goals-objective-cancel", "Cancel")) + "</button>" +
          '<button type="submit" class="btn btn-primary">' +
            escapeHtml(t("goals-objective-save", "Save objective")) + "</button>" +
        "</div>" +
      "</form>";
    const form = host.querySelector("form.objective-form");
    if (!form) return false;
    host.querySelectorAll("[data-goal-form-cancel]").forEach(function (button) {
      button.addEventListener("click", closeForm);
    });
    form.addEventListener("submit", function (event) {
      event.preventDefault();
      submitObjective(form, editing ? objective : null);
    });
    form.addEventListener("change", function (event) {
      if (event.target && event.target.getAttribute("name") === "level") syncLevelFields(form);
    });
    syncLevelFields(form);
    const title = form.querySelector('[name="title"]');
    if (title && typeof title.focus === "function") title.focus();
    return true;
  }

  Object.assign(app, {
    collectObjectiveForm,
    buildObjectivePayload,
    goalLevelFieldsHtml,
    syncLevelFields,
    submitObjective,
    showFieldError,
    clearFieldError,
    enhanceCreateForm,
    openObjectiveForm,
  });

  // The fragment is swapped in by HTMX; enhance it as soon as it settles.
  if (document.body) {
    document.body.addEventListener("htmx:afterSwap", function (event) {
      if (event.target && event.target.id === "goals-modal") enhanceCreateForm();
    });
    document.body.addEventListener("htmx:afterSettle", function (event) {
      if (event.target && event.target.id === "goals-modal") enhanceCreateForm();
    });
  }
})(window.__gbGoals = window.__gbGoals || {});
