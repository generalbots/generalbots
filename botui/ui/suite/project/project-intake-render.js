/* #4287 — render helpers for the plain-language Project schedule draft panel. */
(function (window, document) {
  "use strict";

  function t(key, fallback, params) {
    var text = window.gbT ? window.gbT(key, fallback, params) : fallback;
    if (text == null || text === "") text = fallback == null ? key : fallback;
    return String(text).replace(/\{\s*\$?\s*([^{}]+?)\s*\}/g, function (token, name) {
      return params && Object.prototype.hasOwnProperty.call(params, name)
        ? String(params[name]) : token;
    });
  }

  function esc(value) {
    return String(value == null ? "" : value)
      .replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;").replace(/'/g, "&#39;");
  }

  function el(id) {
    return document.getElementById(id);
  }

  function exampleFallback(key) {
    var map = {
      "project-intake-example-schedule-prompt": "Build a development schedule for a commercial aircraft with 200 engineers in 36 months.",
      "project-intake-example-allocate-prompt": "Allocate the team by role and show who is overloaded.",
      "project-intake-example-delay-prompt": "Explain the project delay and what is blocking the deadline.",
      "project-intake-example-compare-prompt": "Compare the revised deadline with the current forecast and show the gap."
    };
    return map[key] || "";
  }

  function shellHtml() {
    return '<div class="project-intake-backdrop" onclick="projectPlanningClose()"></div>' +
      '<section class="project-intake-dialog" role="dialog" aria-modal="true" aria-labelledby="project-intake-title">' +
        '<header class="project-intake-header">' +
          '<h2 id="project-intake-title">' + esc(t("project-intake-title", "Build schedule with AI")) + '</h2>' +
          '<button type="button" class="btn-icon" id="project-intake-close" onclick="projectPlanningClose()" title="' +
            esc(t("action-close", "Close")) + '" aria-label="' + esc(t("action-close", "Close")) + '">&#x2715;</button>' +
        '</header>' +
        '<p class="project-intake-hint">' + esc(t("project-intake-hint", "Describe the project in plain language. The planner creates an editable draft; nothing is committed to Project, assignments or notifications until you publish it.")) + '</p>' +
        '<div class="project-intake-suggestions" role="group" aria-label="' + esc(t("project-intake-suggestions-label", "Example prompts")) + '">' +
          '<button type="button" class="btn-secondary project-intake-example" onclick="projectPlanningExample(this)" data-prompt-key="project-intake-example-schedule-prompt">' + esc(t("project-intake-example-schedule", "Create a schedule")) + '</button>' +
          '<button type="button" class="btn-secondary project-intake-example" onclick="projectPlanningExample(this)" data-prompt-key="project-intake-example-allocate-prompt">' + esc(t("project-intake-example-allocate", "Allocate a team")) + '</button>' +
          '<button type="button" class="btn-secondary project-intake-example" onclick="projectPlanningExample(this)" data-prompt-key="project-intake-example-delay-prompt">' + esc(t("project-intake-example-delay", "Explain a delay")) + '</button>' +
          '<button type="button" class="btn-secondary project-intake-example" onclick="projectPlanningExample(this)" data-prompt-key="project-intake-example-compare-prompt">' + esc(t("project-intake-example-compare", "Compare a revised deadline")) + '</button>' +
        '</div>' +
        '<div class="form-group"><label for="project-intake-brief">' + esc(t("project-intake-brief-label", "Project brief")) + '</label>' +
          '<textarea id="project-intake-brief" class="form-textarea" rows="3" placeholder="' + esc(t("project-intake-brief-placeholder", "Example: Build a development schedule for a commercial aircraft with 200 engineers in 36 months.")) + '"></textarea></div>' +
        '<div class="project-intake-actions">' +
          '<button type="button" class="btn-primary" id="project-intake-submit" onclick="projectPlanningSubmit()">' + esc(t("project-intake-submit", "Create draft")) + '</button>' +
          '<button type="button" class="btn-secondary" id="project-intake-manual" onclick="projectPlanningManual()">' + esc(t("project-intake-manual", "Continue manually with this brief")) + '</button>' +
        '</div>' +
        '<div id="project-intake-status" class="project-intake-status" role="status" aria-live="polite" aria-atomic="true"></div>' +
        '<section class="project-intake-section"><h3>' + esc(t("project-intake-drafts", "Drafts")) + '</h3><div id="project-intake-drafts" class="project-intake-drafts"></div></section>' +
        '<section id="project-intake-draft" class="project-intake-draft" hidden>' +
          '<p class="project-intake-note">' + esc(t("project-intake-nothing-committed", "Intake creates no Project rows, assignments or notifications.")) + '</p>' +
          '<div id="project-intake-summary" class="project-intake-summary"></div>' +
          '<h3>' + esc(t("project-intake-constraints", "Known constraints")) + '</h3>' +
          '<form id="project-intake-constraints" onsubmit="event.preventDefault(); projectPlanningSaveConstraints();">' +
            '<div class="form-group"><label for="pp-name">' + esc(t("project-intake-name", "Draft name")) + '</label><input id="pp-name" class="form-input" type="text" /></div>' +
            '<div class="form-row"><div class="form-group"><label for="pp-start">' + esc(t("project-intake-start-date", "Start date")) + '</label><input id="pp-start" class="form-input" type="date" /></div>' +
            '<div class="form-group"><label for="pp-target">' + esc(t("project-intake-target-finish", "Finish date")) + '</label><input id="pp-target" class="form-input" type="date" /></div></div>' +
            '<div class="form-row"><div class="form-group"><label for="pp-horizon">' + esc(t("project-intake-horizon", "Horizon (months)")) + '</label><input id="pp-horizon" class="form-input" type="number" min="1" max="600" /></div>' +
            '<div class="form-group"><label for="pp-headcount">' + esc(t("project-intake-headcount", "Headcount ceiling")) + '</label><input id="pp-headcount" class="form-input" type="number" min="1" /></div></div>' +
            '<div class="form-row"><div class="form-group"><label for="pp-budget">' + esc(t("project-intake-budget", "Budget")) + '</label><input id="pp-budget" class="form-input" type="number" min="0" step="any" /></div>' +
            '<div class="form-group"><label for="pp-currency">' + esc(t("project-intake-currency", "Currency")) + '</label><input id="pp-currency" class="form-input" type="text" maxlength="8" /></div></div>' +
            '<div class="form-group"><label for="pp-calendar">' + esc(t("project-intake-calendar", "Site calendar")) + '</label>' +
              '<select id="pp-calendar" class="form-input"><option value="">' + esc(t("project-intake-calendar-none", "Standard calendar")) + '</option><option value="site">' + esc(t("project-intake-calendar-site", "Site calendar")) + '</option></select></div>' +
            '<div class="form-actions"><button type="submit" class="btn-primary" id="project-intake-save">' + esc(t("project-intake-save-constraints", "Save constraints")) + '</button></div>' +
          '</form>' +
          '<div class="form-group"><label>' + esc(t("project-intake-roster", "Roster")) + '</label><div id="project-intake-roster" class="project-intake-text"></div></div>' +
          '<section class="project-intake-section"><h3>' + esc(t("project-intake-missing-title", "What the planner still needs to verify")) + '</h3><ul id="project-intake-missing" class="project-intake-list"></ul></section>' +
          '<section class="project-intake-section"><h3>' + esc(t("project-intake-assumptions", "Assumptions and limits")) + '</h3><ul id="project-intake-assumptions" class="project-intake-list"></ul></section>' +
          '<section class="project-intake-section"><h3>' + esc(t("project-intake-tasks", "Draft tasks")) + '</h3><ul id="project-intake-tasks" class="project-intake-list"></ul></section>' +
          '<div class="form-group"><label for="project-intake-followup">' + esc(t("project-intake-followup", "Follow-up or change")) + '</label>' +
            '<textarea id="project-intake-followup" class="form-textarea" rows="2" placeholder="' + esc(t("project-intake-followup-placeholder", "Add a constraint or refine the draft without committing it.")) + '"></textarea></div>' +
          '<div class="project-intake-actions"><button type="button" class="btn-primary" id="project-intake-update" onclick="projectPlanningFollowUp()">' + esc(t("project-intake-send", "Update draft")) + '</button>' +
            '<button type="button" class="btn-secondary" id="project-intake-cancel" onclick="projectPlanningCancel()">' + esc(t("project-intake-cancel", "Cancel draft")) + '</button></div>' +
          '<div class="form-group"><label for="project-intake-question">' + esc(t("project-intake-question-label", "Ask without changing the plan")) + '</label>' +
            '<div class="project-intake-inline"><input id="project-intake-question" class="form-input" type="text" placeholder="' + esc(t("project-intake-question-placeholder", "Who is overloaded?")) + '" />' +
            '<button type="button" class="btn-secondary" id="project-intake-ask" onclick="projectPlanningAsk()">' + esc(t("project-intake-ask", "Ask")) + '</button></div></div>' +
          '<div id="project-intake-answer" class="project-intake-answer" role="status" aria-live="polite"></div>' +
        '</section>' +
      '</section>';
  }

  function renderDraftsHtml(drafts) {
    if (!Array.isArray(drafts) || !drafts.length) {
      return '<p class="project-intake-empty">' + esc(t("project-intake-no-drafts", "No planning drafts yet.")) + '</p>';
    }
    return drafts.map(function (item) {
      var id = esc(item.id);
      return '<div class="project-intake-draft-row"><span>' + esc(item.name || item.id) + ' · r' + esc(item.revision) + '</span>' +
        '<button type="button" class="btn-secondary" data-resume-draft="' + id + '">' + esc(t("project-intake-resume", "Resume")) + '</button></div>';
    }).join("");
  }

  function setValue(id, value) {
    var node = el(id);
    if (node) node.value = value == null ? "" : String(value);
  }

  function renderDraft(draft) {
    if (!draft) return;
    var section = el("project-intake-draft");
    if (section) section.hidden = false;
    var briefEl = el("project-intake-brief");
    if (briefEl && !briefEl.value && draft.brief) briefEl.value = draft.brief;
    var tasks = Array.isArray(draft.tasks) ? draft.tasks : [];
    var finish = draft.schedule && draft.schedule.project_finish ? draft.schedule.project_finish : "—";
    var summary = el("project-intake-summary");
    if (summary) {
      var cancelled = draft.status === "cancelled";
      var statusText = cancelled
        ? t("project-intake-cancelled", "Draft cancelled. Nothing was committed to Project.")
        : t("project-intake-status", "Draft status") + ": " + String(draft.status || "draft");
      summary.innerHTML = '<div class="project-intake-summary-line">' +
        esc(t("project-intake-summary", "{ $tasks } task(s), forecast finish { $finish }, revision { $revision }", {
          tasks: tasks.length, finish: finish, revision: draft.revision == null ? "?" : draft.revision
        })) + '</div><div class="project-intake-summary-status">' + esc(statusText) + '</div>';
    }
    var inputs = draft.inputs || {};
    setValue("pp-name", draft.name || "");
    setValue("pp-start", inputs.start_date || "");
    setValue("pp-target", inputs.target_finish || "");
    setValue("pp-horizon", inputs.horizon_months == null ? "" : inputs.horizon_months);
    setValue("pp-headcount", inputs.headcount_ceiling == null ? "" : inputs.headcount_ceiling);
    setValue("pp-budget", inputs.budget == null ? "" : inputs.budget);
    setValue("pp-currency", inputs.currency || "");
    setValue("pp-calendar", inputs.site_calendar || "");
    var roster = el("project-intake-roster");
    if (roster) {
      if (draft.roster && Array.isArray(draft.roster.members) && draft.roster.members.length) {
        roster.textContent = t("project-intake-roster-count", "{ $count } member(s) in roster snapshot", { count: draft.roster.members.length });
      } else {
        roster.textContent = t("project-intake-roster-missing", "No roster supplied: plan by role; named assignments are unavailable.");
      }
    }
    var missing = (Array.isArray(draft.missing_questions) ? draft.missing_questions : []).filter(function (q) {
      return q && q.changes_outcome !== false;
    });
    var missingEl = el("project-intake-missing");
    if (missingEl) {
      var missingHtml = missing.map(function (q) {
        return "<li>" + esc(q.question || q.field || "") + "</li>";
      }).join("");
      if (!missingHtml) missingHtml = '<li>' + esc(t("project-intake-no-missing", "No outcome-changing gaps.")) + '</li>';
      if (draft.validation && Array.isArray(draft.validation.errors)) {
        draft.validation.errors.forEach(function (err) {
          missingHtml += "<li>" + esc(err.message || err.code || "") + "</li>";
        });
      }
      missingEl.innerHTML = missingHtml;
    }
    var assumptionsEl = el("project-intake-assumptions");
    if (assumptionsEl) {
      assumptionsEl.innerHTML = (Array.isArray(draft.assumptions) ? draft.assumptions : [])
        .map(function (item) { return "<li>" + esc(item) + "</li>"; }).join("");
    }
    var tasksEl = el("project-intake-tasks");
    if (tasksEl) {
      tasksEl.innerHTML = tasks.slice(0, 12).map(function (task) {
        var label = (task.wbs ? task.wbs + " · " : "") + (task.name || task.id);
        var duration = task.duration_days != null ? " · " + task.duration_days + "d" : "";
        return "<li>" + esc(label + duration) + "</li>";
      }).join("");
    }
    var answerEl = el("project-intake-answer");
    if (answerEl && draft.status === "cancelled") {
      answerEl.textContent = t("project-intake-cancelled", "Draft cancelled. Nothing was committed to Project.");
    }
  }

  window.GBProjectIntakeRender = {
    t: t, esc: esc, el: el, exampleFallback: exampleFallback,
    shellHtml: shellHtml, renderDraftsHtml: renderDraftsHtml, renderDraft: renderDraft
  };
})(window, document);
