"use strict";
/*
 * #4110 — dependency editor controller for the Tasks inspector.
 *
 * Keeps a per-task draft, re-reads the latest graph before committing, and
 * never writes a set that is self-linked, duplicated or cyclic. The draft is
 * kept when the user navigates to the offending dependency or when the save
 * fails, so no legitimate edit is lost. See tasks-dependencies-model.js for
 * the pure graph rules and tasks-dependencies-view.js for the markup.
 */
(function (window, document) {
  var D = window.GBTasksTimelineData;
  var M = window.GBTasksDependenciesModel;
  var V = window.GBTasksDependenciesView;
  var CACHE_TTL = 30000;
  var STATE = {
    tasks: [],
    index: {},
    fetchedAt: 0,
    loading: null,
    error: "",
    task: null,
    drafts: {},
    saved: {},
    returnTo: "",
    bound: false
  };

  function t(key, fallback, params) { return M.t(key, fallback, params); }

  function draftFor(task) {
    var id = String(task.id);
    var baseline = M.normalizeDependencies(task);
    var draft = STATE.drafts[id];
    if (!draft) {
      draft = STATE.drafts[id] = {
        links: baseline.slice(),
        baseline: baseline,
        query: "",
        previewId: "",
        notice: "",
        noticeKind: "",
        saving: false
      };
      if (STATE.saved[id]) {
        draft.notice = t("tasks-dependency-saved", "Dependencies saved.");
        draft.noticeKind = "success";
        delete STATE.saved[id];
      }
    } else if (M.sameSet(draft.links, draft.baseline)) {
      draft.links = baseline.slice();
      draft.baseline = baseline;
    }
    return draft;
  }

  function draftDirty(draft) {
    return Boolean(draft) && !M.sameSet(draft.links, draft.baseline);
  }

  function render(task) {
    if (task) STATE.task = task;
    var host = document.getElementById("gb-task-dependencies");
    if (!host) return;
    if (!STATE.task) {
      host.innerHTML = "";
      return;
    }
    if (!STATE.fetchedAt && !STATE.error) {
      host.innerHTML = '<p class="gb-dep-muted" role="status" aria-live="polite">' +
        M.t("tasks-dependency-loading", "Loading dependencies…") + "</p>";
      fetchTasks().then(function () { render(STATE.task); });
      return;
    }
    var draft = draftFor(STATE.task);
    if (STATE.returnTo === String(STATE.task.id)) STATE.returnTo = "";
    var returnDraft = STATE.returnTo ? STATE.drafts[STATE.returnTo] : null;
    host.innerHTML = V.sectionHtml({
      task: STATE.task,
      draft: draft,
      index: STATE.index,
      dirty: draftDirty(draft),
      error: Boolean(STATE.error),
      returnTo: STATE.returnTo,
      returnDirty: draftDirty(returnDraft)
    });
  }

  function refreshResults(draft) {
    var host = document.getElementById("gb-dep-results");
    if (!host || !STATE.task) return;
    host.innerHTML = V.resultsHtml(STATE.index, STATE.task, draft);
  }

  function fetchTasks(force) {
    if (!force && STATE.tasks.length && Date.now() - STATE.fetchedAt < CACHE_TTL) {
      return Promise.resolve(STATE.tasks);
    }
    if (STATE.loading) return STATE.loading;
    STATE.loading = D.request("/api/tasks").then(function (body) {
      var list = Array.isArray(body.tasks) ? body.tasks : (Array.isArray(body) ? body : []);
      STATE.tasks = list;
      STATE.index = M.indexTasks(list);
      STATE.fetchedAt = Date.now();
      STATE.error = "";
      return list;
    }).catch(function () {
      STATE.error = "load-failed";
      return STATE.tasks;
    }).then(function (list) {
      STATE.loading = null;
      return list;
    });
    return STATE.loading;
  }

  function updateCache(task) {
    if (!task || !task.id) return;
    var id = String(task.id);
    var found = false;
    STATE.tasks = STATE.tasks.map(function (entry) {
      if (String(entry.id) !== id) return entry;
      found = true;
      return task;
    });
    if (!found) STATE.tasks.push(task);
    STATE.index = M.indexTasks(STATE.tasks);
  }

  function setValidationNotice(draft, valid, index) {
    if (valid.code === "cycle") {
      draft.notice = t("tasks-dependency-cycle", "This link would create a cycle: {path}",
        { path: M.cycleText(index, valid.cycle) });
      draft.noticeKind = "error";
    } else if (valid.code === "self") {
      draft.notice = t("tasks-dependency-self", "A task cannot be blocked by itself.");
      draft.noticeKind = "error";
    } else if (valid.code === "duplicate") {
      draft.notice = t("tasks-dependency-duplicate", "This task is already a prerequisite.");
      draft.noticeKind = "error";
    } else {
      draft.notice = t("tasks-dependency-unavailable", "Unavailable task");
      draft.noticeKind = "error";
    }
  }

  function stale(draft, task) {
    draft.saving = false;
    draft.notice = t("tasks-dependency-stale",
      "Dependencies changed elsewhere. Review the latest links and save again.");
    draft.noticeKind = "warn";
    render(task);
  }

  function save(task) {
    var draft = draftFor(task);
    if (draft.saving) return;
    var taskId = String(task.id);
    draft.saving = true;
    draft.notice = "";
    draft.noticeKind = "";
    render(task);
    fetchTasks(true).then(function (tasks) {
      if (STATE.error) {
        draft.saving = false;
        draft.notice = t("tasks-dependency-save-failed",
          "Could not save dependencies. Your draft is still here.");
        draft.noticeKind = "error";
        render(task);
        return null;
      }
      var index = M.indexTasks(tasks);
      var latest = index[taskId];
      if (!latest) return stale(draft, task);
      if (!M.sameSet(latest.dependencies, draft.baseline)) {
        /* Another editor committed meanwhile. Keep both sides' legitimate
           links, then validate the combined graph before asking for a save. */
        var merged = draft.links.slice();
        latest.dependencies.forEach(function (id) {
          if (merged.indexOf(id) < 0) merged.push(id);
        });
        draft.links = merged;
        draft.baseline = latest.dependencies.slice();
        var conflict = M.validateSet(index, taskId, merged);
        if (conflict.ok) {
          draft.notice = t("tasks-dependency-stale",
            "Dependencies changed elsewhere. Review the latest links and save again.");
          draft.noticeKind = "warn";
        } else {
          setValidationNotice(draft, conflict, index);
        }
        draft.saving = false;
        render(task);
        return null;
      }
      var kept = [];
      var removed = 0;
      draft.links.forEach(function (id) {
        if (index[id]) kept.push(id);
        else removed += 1;
      });
      draft.links = kept;
      var valid = M.validateSet(index, taskId, draft.links);
      if (!valid.ok) {
        draft.saving = false;
        setValidationNotice(draft, valid, index);
        render(task);
        return null;
      }
      if (removed) {
        draft.notice = t("tasks-dependency-unavailable-removed",
          "Some linked tasks are no longer available and were removed. The remaining links were kept.");
        draft.noticeKind = "warn";
      }
      return fetch("/api/tasks/" + encodeURIComponent(taskId) + "/blocked-by", {
        method: "PUT",
        credentials: "same-origin",
        headers: D.headers(),
        body: JSON.stringify({ dependencies: draft.links })
      }).then(function (response) {
        return response.json().catch(function () { return {}; }).then(function (body) {
          if (!response.ok) {
            var error = new Error(body.error || "save failed");
            error.body = body;
            throw error;
          }
          return body;
        });
      }).then(function (body) {
        delete STATE.drafts[taskId];
        STATE.saved[taskId] = true;
        STATE.fetchedAt = 0;
        if (body && body.task) updateCache(body.task);
        if (window.GBTasksTimeline && typeof window.GBTasksTimeline.load === "function") {
          window.GBTasksTimeline.load(taskId);
        } else {
          render(task);
        }
      }).catch(function (error) {
        var body = error && error.body ? error.body : {};
        if (body.error === "dependency_unavailable" && Array.isArray(body.path) && body.path[0]) {
          draft.links = draft.links.filter(function (id) { return id !== String(body.path[0]); });
          draft.notice = t("tasks-dependency-unavailable-removed",
            "Some linked tasks are no longer available and were removed. The remaining links were kept.");
          draft.noticeKind = "warn";
        } else if (body.error && String(body.error).indexOf("dependency_") === 0) {
          setValidationNotice(draft, {
            code: String(body.error).replace("dependency_", ""),
            cycle: Array.isArray(body.path) ? body.path : []
          }, index);
        } else {
          draft.notice = t("tasks-dependency-save-failed",
            "Could not save dependencies. Your draft is still here.");
          draft.noticeKind = "error";
        }
        draft.saving = false;
        render(task);
      });
    }).catch(function () {
      draft.saving = false;
      draft.notice = t("tasks-dependency-save-failed",
        "Could not save dependencies. Your draft is still here.");
      draft.noticeKind = "error";
      render(task);
    }).then(function () { draft.saving = false; });
  }

  function navigate(taskId) {
    if (!taskId) return;
    if (typeof window.selectTask === "function") {
      window.selectTask(taskId);
      return;
    }
    if (window.GBTasksTimeline && typeof window.GBTasksTimeline.load === "function") {
      window.GBTasksTimeline.load(taskId);
    }
  }

  function onClick(event) {
    var target = event.target.closest ? event.target.closest(
      "[data-gb-dep-pick],[data-gb-dep-confirm],[data-gb-dep-cancel],[data-gb-dep-remove]," +
      "[data-gb-dep-goto],[data-gb-dep-return],[data-gb-dep-save],[data-gb-dep-reload]"
    ) : null;
    if (!target || !STATE.task) return;
    var draft = draftFor(STATE.task);
    if (target.hasAttribute("data-gb-dep-pick")) {
      draft.previewId = target.getAttribute("data-gb-dep-pick");
      draft.notice = "";
      draft.noticeKind = "";
      render(STATE.task);
      return;
    }
    if (target.hasAttribute("data-gb-dep-confirm")) {
      var candidate = draft.previewId;
      var result = M.validateAdd(STATE.index, STATE.task.id, draft.links, candidate);
      if (!result.ok) {
        setValidationNotice(draft, result, STATE.index);
        draft.previewId = "";
      } else {
        draft.links.push(String(candidate));
        draft.previewId = "";
      }
      render(STATE.task);
      return;
    }
    if (target.hasAttribute("data-gb-dep-cancel")) {
      draft.previewId = "";
      render(STATE.task);
      return;
    }
    if (target.hasAttribute("data-gb-dep-remove")) {
      var removed = String(target.getAttribute("data-gb-dep-remove"));
      draft.links = draft.links.filter(function (id) { return id !== removed; });
      draft.previewId = "";
      draft.notice = "";
      render(STATE.task);
      return;
    }
    if (target.hasAttribute("data-gb-dep-goto")) {
      var gotoId = target.getAttribute("data-gb-dep-goto");
      if (draftDirty(draft)) STATE.returnTo = String(STATE.task.id);
      draft.previewId = "";
      navigate(gotoId);
      return;
    }
    if (target.hasAttribute("data-gb-dep-return")) {
      var returnTo = target.getAttribute("data-gb-dep-return");
      STATE.returnTo = "";
      navigate(returnTo);
      return;
    }
    if (target.hasAttribute("data-gb-dep-save")) {
      save(STATE.task);
      return;
    }
    if (target.hasAttribute("data-gb-dep-reload")) {
      STATE.error = "";
      STATE.fetchedAt = 0;
      fetchTasks(true).then(function () { render(STATE.task); });
    }
  }

  function onInput(event) {
    var input = event.target.closest ? event.target.closest("[data-gb-dep-search]") : null;
    if (!input || !STATE.task) return;
    var draft = draftFor(STATE.task);
    draft.query = input.value;
    refreshResults(draft);
  }

  function onKeydown(event) {
    if (!STATE.task) return;
    var draft = draftFor(STATE.task);
    if (event.key === "Escape" && draft.previewId) {
      event.preventDefault();
      draft.previewId = "";
      render(STATE.task);
      return;
    }
    if (event.key === "ArrowDown" && event.target.hasAttribute &&
        event.target.hasAttribute("data-gb-dep-search")) {
      var first = document.querySelector("#gb-dep-results [data-gb-dep-pick]");
      if (first) {
        event.preventDefault();
        first.focus();
      }
      return;
    }
    if (event.key === "Enter" && event.target.hasAttribute &&
        event.target.hasAttribute("data-gb-dep-search")) {
      var option = document.querySelector("#gb-dep-results [data-gb-dep-pick]");
      if (option) {
        event.preventDefault();
        option.click();
      }
    }
  }

  function boot() {
    var host = document.getElementById("task-detail-content");
    if (!host) return false;
    if (!STATE.bound) {
      STATE.bound = true;
      host.addEventListener("click", onClick);
      host.addEventListener("input", onInput);
      host.addEventListener("keydown", onKeydown);
    }
    return true;
  }

  window.GBTasksDependencies = {
    render: render,
    boot: boot,
    save: save,
    draftFor: draftFor,
    draftDirty: draftDirty
  };

  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", boot);
  else boot();
  var tries = 0;
  var retry = window.setInterval(function () {
    if (boot() || ++tries > 40) window.clearInterval(retry);
  }, 120);
})(window, document);
