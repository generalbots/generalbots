// #4087 — manual recurring tasks: dialog markup and ordered module loader.
//
// tasks.html is already at the 450-line limit, so the repeat controls are
// injected here instead of growing that file. The modules load in dependency
// order (engine → store → create UI → editor UI); the browser translates the
// injected data-i18n attributes through the existing i18n observer.
"use strict";

(function () {
  var CREATE_MARKUP =
    '<div class="form-group task-repeat-group">' +
      '<label for="task-create-repeat" data-i18n="tasks-repeat">Repeat</label>' +
      '<select id="task-create-repeat" name="repeat">' +
        '<option value="none" selected data-i18n="tasks-repeat-none">Does not repeat</option>' +
        '<option value="daily" data-i18n="tasks-repeat-daily">Daily</option>' +
        '<option value="weekly" data-i18n="tasks-repeat-weekly">Weekly</option>' +
        '<option value="monthly" data-i18n="tasks-repeat-monthly">Monthly</option>' +
      "</select>" +
    "</div>" +
    '<div class="task-repeat-fields" id="task-create-repeat-fields" hidden>' +
      '<div class="task-repeat-grid">' +
        '<div class="task-repeat-field form-group">' +
          '<label for="task-create-repeat-start" data-i18n="tasks-repeat-start">Starts</label>' +
          '<input id="task-create-repeat-start" name="repeat_start" type="date" />' +
        "</div>" +
        '<div class="task-repeat-field form-group">' +
          '<label for="task-create-repeat-time" data-i18n="tasks-repeat-time">Time</label>' +
          '<input id="task-create-repeat-time" name="repeat_time" type="time" value="09:00" />' +
        "</div>" +
        '<div class="task-repeat-field form-group">' +
          '<label for="task-create-repeat-weekday" data-i18n="tasks-repeat-weekday">Weekday</label>' +
          '<select id="task-create-repeat-weekday" name="repeat_weekday"></select>' +
        "</div>" +
        '<div class="task-repeat-field form-group">' +
          '<label for="task-create-repeat-monthday" data-i18n="tasks-repeat-monthday">Day of month</label>' +
          '<input id="task-create-repeat-monthday" name="repeat_monthday" type="number" min="1" max="31" />' +
        "</div>" +
        '<div class="task-repeat-field form-group">' +
          '<label for="task-create-repeat-timezone" data-i18n="tasks-repeat-timezone">Time zone</label>' +
          '<select id="task-create-repeat-timezone" name="repeat_timezone"></select>' +
        "</div>" +
        '<div class="task-repeat-field form-group">' +
          '<label for="task-create-repeat-end" data-i18n="tasks-repeat-end">Ends</label>' +
          '<select id="task-create-repeat-end" name="repeat_end">' +
            '<option value="never" selected data-i18n="tasks-repeat-end-never">Never</option>' +
            '<option value="until" data-i18n="tasks-repeat-end-until">On date</option>' +
            '<option value="count" data-i18n="tasks-repeat-end-count">After a number of occurrences</option>' +
          "</select>" +
        "</div>" +
        '<div class="task-repeat-field form-group" hidden>' +
          '<label for="task-create-repeat-end-date" data-i18n="tasks-repeat-end-until">On date</label>' +
          '<input id="task-create-repeat-end-date" name="repeat_end_date" type="date" />' +
        "</div>" +
        '<div class="task-repeat-field form-group" hidden>' +
          '<label for="task-create-repeat-count" data-i18n="tasks-repeat-count-label">Occurrences</label>' +
          '<input id="task-create-repeat-count" name="repeat_count" type="number" min="1" max="366" value="3" />' +
        "</div>" +
      "</div>" +
      '<div class="status-text task-repeat-rule" id="task-create-repeat-rule" role="status" aria-live="polite"></div>' +
      '<div class="task-occurrence-list" id="task-create-occurrences" role="status" aria-live="polite"></div>' +
      '<div class="status-text" id="task-create-repeat-hint" role="status" aria-live="polite"></div>' +
    "</div>";

  var EDITOR_MARKUP =
    '<div class="form-group task-edit-series" id="task-edit-series" hidden>' +
      '<label data-i18n="tasks-repeat-series">Repeats</label>' +
      '<div class="status-text" id="task-edit-series-summary" role="status" aria-live="polite"></div>' +
      '<label for="task-edit-series-scope" data-i18n="tasks-repeat-scope">Apply changes to</label>' +
      '<select id="task-edit-series-scope">' +
        '<option value="this" selected data-i18n="tasks-repeat-scope-this">This occurrence only</option>' +
        '<option value="following" data-i18n="tasks-repeat-scope-following">This and following occurrences</option>' +
      "</select>" +
      '<div class="status-text" id="task-edit-series-hint" role="status" aria-live="polite"></div>' +
      '<button type="button" class="btn-secondary task-series-cancel" id="task-edit-series-cancel" data-i18n="tasks-repeat-cancel-future">Cancel future occurrences</button>' +
    "</div>";

  var SCRIPTS = [
    "/suite/tasks/tasks-recurrence.js?v=1",
    "/suite/tasks/tasks-recurrence-store.js?v=2",
    "/suite/tasks/tasks-recurrence-ui.js?v=2",
    "/suite/tasks/tasks-recurrence-editor.js?v=2",
  ];

  function inject(targetId, markup) {
    var target = document.getElementById(targetId);
    if (target) target.innerHTML = markup;
  }

  function addStyles() {
    if (document.getElementById("task-recurrence-styles")) return;
    var link = document.createElement("link");
    link.id = "task-recurrence-styles";
    link.rel = "stylesheet";
    link.href = "/suite/tasks/tasks-recurrence.css?v=1";
    document.head.appendChild(link);
  }

  function loadScript(index) {
    if (index >= SCRIPTS.length) return;
    var script = document.createElement("script");
    script.src = SCRIPTS[index];
    script.async = false;
    script.onload = function () {
      loadScript(index + 1);
    };
    script.onerror = function () {
      if (window.console) window.console.error("Could not load " + script.src);
    };
    document.head.appendChild(script);
  }

  function start() {
    addStyles();
    inject("task-create-repeat-mount", CREATE_MARKUP);
    inject("task-edit-series-mount", EDITOR_MARKUP);
    loadScript(0);
  }

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", start);
  } else {
    start();
  }
})();
