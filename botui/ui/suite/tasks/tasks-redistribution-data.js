// #4311 — pure redistribution form/candidate helpers for the Tasks modal.
(function (window) {
  "use strict";

  function buildCandidates() {
    // Candidates are expanded and re-derived from storage by the preview and
    // execute endpoints; sending a directory-sized candidate array froze the
    // tab and exceeded the request limit at production scale.
    return [];
  }

  function numberValue(id, fallback) {
    var field = window.document.getElementById(id);
    var parsed = field ? Number(field.value) : NaN;
    return isFinite(parsed) ? parsed : fallback;
  }

  function selectedValues(id) {
    var field = window.document.getElementById(id);
    if (!field) return [];
    return Array.prototype.slice.call(field.selectedOptions || []).map(function (option) {
      return option.value;
    }).filter(function (value) { return !!value; });
  }

  function listValue(id) {
    var field = window.document.getElementById(id);
    if (!field || !field.value) return [];
    return field.value.split(",").map(function (part) { return part.trim(); }).filter(function (part) {
      return !!part;
    });
  }

  function policyFromForm(state) {
    var modeField = window.document.getElementById("task-redistribute-mode");
    var activeField = window.document.getElementById("task-redistribute-active");
    var triggerField = window.document.getElementById("task-redistribute-trigger");
    var mode = modeField ? modeField.value : "propose";
    var automatic = mode === "automatic" && !!(activeField && activeField.checked) && !!state.actorId;
    var requiredSkills = listValue("task-redistribute-skills");
    var now = new Date();
    return {
      mode: mode,
      active: automatic,
      authorized_by: automatic ? state.actorId : null,
      authorized_at: automatic ? now.toISOString() : null,
      expires_at: automatic ? new Date(now.getTime() + 7 * 86400000).toISOString() : null,
      trigger: triggerField ? triggerField.value : "overdue",
      grace_business_days: numberValue("task-redistribute-grace", 1),
      permitted_team_ids: selectedValues("task-redistribute-teams"),
      permitted_project_ids: selectedValues("task-redistribute-projects"),
      required_skills: requiredSkills,
      backup_pool: selectedValues("task-redistribute-pool"),
      max_moves: numberValue("task-redistribute-max-moves", 1),
      cooldown_days: numberValue("task-redistribute-cooldown", 7),
      moves_in_window: 0,
      require_skills: requiredSkills.length > 0,
    };
  }

  function fillOptions(id, items, labelFor) {
    var select = window.document.getElementById(id);
    if (!select) return;
    var previous = selectedValues(id);
    select.textContent = "";
    (items || []).forEach(function (item) {
      var option = window.document.createElement("option");
      option.value = item.id;
      option.textContent = labelFor(item);
      if (previous.indexOf(String(item.id)) !== -1) option.selected = true;
      select.appendChild(option);
    });
  }

  window.GBTasksRedistributionData = {
    buildCandidates: buildCandidates,
    policyFromForm: policyFromForm,
    fillOptions: fillOptions,
  };
})(window);
