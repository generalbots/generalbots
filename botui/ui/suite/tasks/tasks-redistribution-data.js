// #4311 — pure redistribution form/candidate helpers for the Tasks modal.
(function (window) {
  "use strict";

  function toDate(value) {
    if (!value) return null;
    var parsed = new Date(value);
    return isNaN(parsed.getTime()) ? null : parsed;
  }

  function personForUser(people, user) {
    if (!user) return null;
    return (people || []).filter(function (person) {
      if (!person) return false;
      if (person.user_id && String(person.user_id) === String(user.id)) return true;
      return user.email && person.email &&
        String(person.email).toLowerCase() === String(user.email).toLowerCase();
    })[0] || null;
  }

  function skillsFor(person) {
    if (!person) return null;
    var out = [];
    function push(raw) {
      if (Array.isArray(raw)) {
        raw.forEach(function (item) {
          if (item && typeof item === "object") {
            if (item.name) out.push(String(item.name));
          } else if (item) {
            out.push(String(item));
          }
        });
      } else if (typeof raw === "string") {
        raw.split(",").forEach(function (part) {
          if (part.trim()) out.push(part.trim());
        });
      }
    }
    push(person.skills);
    push(person.custom_fields && person.custom_fields.skills);
    return out;
  }

  function onLeave(state, person, from, until) {
    var personId = person && person.id;
    if (!personId) return false;
    return (state.timeOff || []).some(function (entry) {
      if (!entry) return false;
      if (entry.person_id && String(entry.person_id) !== String(personId)) return false;
      var status = String(entry.status || "approved").toLowerCase();
      if (status !== "approved") return false;
      var start = toDate(entry.start_date || entry.date);
      var end = toDate(entry.end_date || entry.start_date || entry.date);
      if (!start || !end) return false;
      return start <= until && end >= from;
    });
  }

  function buildCandidates(state) {
    var now = new Date();
    var due = state.task && toDate(state.task.due_date);
    var until = due && due > now ? due : now;
    var model = window.GBTasksCapacity;
    return (state.users || []).map(function (user) {
      var person = personForUser(state.people, user);
      var weekly = model ? model.weeklyHoursFor(person) : 40;
      var available = weekly;
      if (model) {
        available = model.compute({
          weekStart: now,
          workingHours: weekly,
          personId: person && person.id,
          timeOff: state.timeOff,
        }).totals.capacity;
      }
      var skills = skillsFor(person);
      var teamId = person && (person.team_id || person.department_id);
      return {
        user_id: user.id,
        active: user.is_active !== false,
        on_leave: onLeave(state, person, now, until),
        skills: skills || [],
        skills_known: skills !== null,
        team_id: typeof teamId === "string" && teamId.length === 36 ? teamId : null,
        project_ids: person && Array.isArray(person.project_ids) ? person.project_ids : [],
        weekly_hours: weekly,
        committed_hours: 0,
        available_hours: available,
        hours_before_deadline: available,
        active_work_unknown: false,
        same_branch: true,
        blocked: false,
      };
    });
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
