"use strict";
/*
 * #4110 — dependency editor markup.
 *
 * Pure string builders: the controller owns state, this module owns the
 * picker, the upstream/downstream lists and the pre-commit preview. Every
 * user-facing string goes through gbT, so the ten catalogs stay in sync.
 */
(function (window) {
  var M = window.GBTasksDependenciesModel;

  function t(key, fallback, params) { return M.t(key, fallback, params); }

  function esc(value) {
    return String(value == null ? "" : value)
      .replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;").replace(/'/g, "&#39;");
  }

  function shortId(id) {
    return String(id || "").slice(0, 8);
  }

  function linkItems(links, mode, index) {
    if (!links.length) {
      return '<li class="gb-dep-empty">' + esc(mode === "upstream"
        ? t("tasks-dependency-empty-upstream", "No upstream tasks.")
        : t("tasks-dependency-empty-downstream", "This task does not block any other task.")) + "</li>";
    }
    return links.map(function (entry) {
      var label = entry.available && entry.title ? entry.title
        : t("tasks-dependency-unavailable", "Unavailable task");
      var actions = "";
      if (entry.available) {
        actions += '<button type="button" class="gb-dep-btn ghost" data-gb-dep-goto="' + esc(entry.id) +
          '" aria-label="' + esc(t("tasks-dependency-goto", "Go to {task}", { task: label })) + '">' +
          esc(t("tasks-dependency-goto-short", "Open")) + "</button>";
      }
      if (mode === "upstream") {
        actions += '<button type="button" class="gb-dep-btn ghost" data-gb-dep-remove="' + esc(entry.id) +
          '" aria-label="' + esc(t("tasks-dependency-remove", "Remove prerequisite {task}", { task: label })) +
          '">&times;</button>';
      }
      return '<li class="gb-dep-link"><span class="gb-dep-link-main"><span class="gb-dep-link-name">' +
        esc(label) + '</span><span class="gb-dep-link-id">' + (entry.available ? esc(shortId(entry.id)) : "") +
        '</span></span><span class="gb-dep-link-status">' + esc(entry.status) + "</span>" +
        '<span class="gb-dep-link-actions">' + actions + "</span></li>";
    }).join("");
  }

  function noticeHtml(draft) {
    if (!draft.notice) return "";
    var role = draft.noticeKind === "error" ? "alert" : "status";
    return '<p class="gb-dep-notice ' + esc(draft.noticeKind || "") + '" role="' + role +
      '" aria-live="polite">' + esc(draft.notice) + "</p>";
  }

  function resultsHtml(index, task, draft) {
    var query = String(draft.query || "").trim();
    if (!query) {
      return '<p class="gb-dep-muted">' + esc(t("tasks-dependency-search-hint",
        "Type at least one letter to find a task.")) + "</p>";
    }
    var results = M.searchTasks(index, task.id, draft.links, query);
    if (!results.length) {
      return '<p class="gb-dep-muted" role="status">' +
        esc(t("tasks-dependency-no-results", "No matching tasks.")) + "</p>";
    }
    return '<ul class="gb-dep-results" role="list">' + results.map(function (candidate) {
      var name = candidate.title || candidate.id;
      return '<li><button type="button" class="gb-dep-option" data-gb-dep-pick="' +
        esc(candidate.id) + '"><span class="gb-dep-option-name">' + esc(name) +
        '</span><span class="gb-dep-option-meta">' + esc(shortId(candidate.id)) + " · " +
        esc(candidate.status) + "</span></button></li>";
    }).join("") + "</ul>";
  }

  function previewHtml(task, draft, index) {
    var candidateId = draft.previewId;
    if (!candidateId) return "";
    var candidate = index[candidateId];
    var cancel = '<button type="button" class="gb-dep-btn" data-gb-dep-cancel="1">' +
      esc(t("tasks-dependency-preview-cancel", "Cancel")) + "</button>";
    if (!candidate) {
      return '<div class="gb-dep-preview" role="status" aria-live="polite">' +
        '<p class="gb-dep-preview-title">' + esc(t("tasks-dependency-preview-title", "Dependency preview")) + "</p>" +
        '<p class="gb-dep-preview-text">' + esc(t("tasks-dependency-unavailable", "Unavailable task")) + "</p>" +
        '<div class="gb-dep-preview-actions">' + cancel + "</div></div>";
    }
    var valid = M.validateAdd(index, task.id, draft.links, candidateId);
    var taskName = task.title || task.id;
    var candidateName = candidate.title || candidate.id;
    if (!valid.ok && valid.code === "cycle") {
      var middle = valid.cycle.slice(1, -1);
      var gotos = middle.map(function (id) {
        return '<button type="button" class="gb-dep-btn ghost" data-gb-dep-goto="' + esc(id) + '">' +
          esc(t("tasks-dependency-goto", "Go to {task}", { task: M.cycleText(index, [id]) })) + "</button>";
      }).join("");
      return '<div class="gb-dep-preview cycle" role="alert">' +
        '<p class="gb-dep-preview-title">' + esc(t("tasks-dependency-cycle-title", "Circular dependency")) + "</p>" +
        '<p class="gb-dep-preview-text">' + esc(t("tasks-dependency-cycle",
          "This link would create a cycle: {path}", { path: M.cycleText(index, valid.cycle) })) + "</p>" +
        '<p class="gb-dep-preview-hint">' + esc(t("tasks-dependency-no-autorun",
          "Manual dependency changes update readiness only; they never start an automation retry.")) + "</p>" +
        '<div class="gb-dep-preview-actions">' + gotos + cancel + "</div></div>";
    }
    if (!valid.ok) {
      var codeText = valid.code === "self"
        ? t("tasks-dependency-self", "A task cannot be blocked by itself.")
        : t("tasks-dependency-duplicate", "This task is already a prerequisite.");
      return '<div class="gb-dep-preview" role="alert">' +
        '<p class="gb-dep-preview-title">' + esc(t("tasks-dependency-preview-title", "Dependency preview")) + "</p>" +
        '<p class="gb-dep-preview-text">' + esc(codeText) + "</p>" +
        '<div class="gb-dep-preview-actions">' + cancel + "</div></div>";
    }
    return '<div class="gb-dep-preview" role="status" aria-live="polite">' +
      '<p class="gb-dep-preview-title">' + esc(t("tasks-dependency-preview-title", "Dependency preview")) + "</p>" +
      '<p class="gb-dep-preview-text">' + esc(t("tasks-dependency-preview-add",
        "This link makes {task} wait for {candidate}.", { task: taskName, candidate: candidateName })) + "</p>" +
      '<p class="gb-dep-preview-hint">' + esc(t("tasks-dependency-no-autorun",
        "Manual dependency changes update readiness only; they never start an automation retry.")) + "</p>" +
      '<div class="gb-dep-preview-actions">' +
      '<button type="button" class="gb-dep-btn primary" data-gb-dep-confirm="1">' +
      esc(t("tasks-dependency-preview-confirm", "Add prerequisite")) + "</button>" + cancel + "</div></div>";
  }

  function returnDraftHtml(index, taskId, returnTo, dirty) {
    if (!returnTo || returnTo === String(taskId) || !dirty) return "";
    var found = index[returnTo];
    var name = found && found.title ? found.title : returnTo;
    return '<div class="gb-dep-return" role="status" aria-live="polite"><button type="button" ' +
      'class="gb-dep-btn" data-gb-dep-return="' + esc(returnTo) + '">' +
      esc(t("tasks-dependency-return", "Return to unsaved draft for {task}", { task: name })) + "</button></div>";
  }

  function sectionHtml(options) {
    var task = options.task;
    var draft = options.draft;
    var index = options.index;
    var model = M.linkModel(index, task.id);
    var upstream = draft.links.map(function (id) { return M.linkFor(index, id); });
    var dirty = options.dirty;
    var html = '<section class="gb-task-deps" aria-labelledby="gb-task-deps-title">' +
      '<div class="gb-task-deps-head"><h4 id="gb-task-deps-title" class="gb-task-deps-title">' +
      esc(t("tasks-dependency-title", "Dependencies")) + "</h4>" +
      '<p class="gb-dep-muted">' + esc(t("tasks-dependency-no-autorun",
        "Manual dependency changes update readiness only; they never start an automation retry.")) + "</p></div>";
    html += returnDraftHtml(index, task.id, options.returnTo, options.returnDirty);
    if (options.error) {
      html += '<p class="gb-dep-notice error" role="alert">' + esc(t("tasks-dependency-load-failed",
        "Could not load dependencies.")) + ' <button type="button" class="gb-dep-btn ghost" ' +
        'data-gb-dep-reload="1">' + esc(t("tasks-dependency-retry", "Retry")) + "</button></p>";
    }
    html += '<div class="gb-task-deps-columns">' +
      '<div class="gb-task-deps-column"><h5 class="gb-dep-subtitle">' +
      esc(t("tasks-dependency-upstream", "Blocked by (upstream)")) + '</h5><ul class="gb-dep-list">' +
      linkItems(upstream, "upstream", index) + "</ul></div>" +
      '<div class="gb-task-deps-column"><h5 class="gb-dep-subtitle">' +
      esc(t("tasks-dependency-downstream", "Blocks (downstream)")) + '</h5><ul class="gb-dep-list">' +
      linkItems(model.downstream, "downstream", index) + "</ul></div></div>";
    html += '<div class="gb-dep-picker" role="search">' +
      '<label class="gb-dep-label" for="gb-dep-search">' +
      esc(t("tasks-dependency-picker-label", "Add prerequisite")) + "</label>" +
      '<input type="search" id="gb-dep-search" class="gb-dep-search" data-gb-dep-search="1" ' +
      'value="' + esc(draft.query) + '" autocomplete="off" placeholder="' +
      esc(t("tasks-dependency-search-placeholder", "Search tasks by title or ID")) + '" ' +
      'aria-describedby="gb-dep-search-hint" />' +
      '<p class="gb-dep-muted" id="gb-dep-search-hint">' +
      esc(t("tasks-dependency-search-hint", "Type at least one letter to find a task.")) + "</p>" +
      '<div id="gb-dep-results" class="gb-dep-search-results">' + resultsHtml(index, task, draft) + "</div></div>";
    html += previewHtml(task, draft, index) + noticeHtml(draft);
    html += '<div class="gb-dep-actions"><button type="button" class="gb-dep-btn primary" ' +
      'data-gb-dep-save="1"' + (dirty && !draft.saving ? "" : " disabled") +
      (draft.saving ? ' aria-busy="true"' : "") + ">" +
      esc(t("tasks-dependency-save", "Save dependencies")) + "</button>" +
      (dirty ? '<span class="gb-dep-draft">' + esc(t("tasks-dependency-draft",
        "Unsaved changes ({count})", { count: M.draftCount(draft) })) + "</span>" : "") + "</div>";
    return html + "</section>";
  }

  window.GBTasksDependenciesView = {
    sectionHtml: sectionHtml,
    resultsHtml: resultsHtml,
    previewHtml: previewHtml,
    linkItems: linkItems
  };
})(window);
