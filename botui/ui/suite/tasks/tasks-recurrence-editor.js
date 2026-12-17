// #4087 — manual recurring tasks: the series controls inside the task editor.
//
// The New task form owns creation; this file only decorates an existing
// occurrence with "this occurrence" / "this and following" / "cancel future".
// Completed occurrences are filtered out by the store before any PATCH, so a
// series edit never rewrites their owner, discussion or dates.
"use strict";

(function (root) {
  var R = root.TasksRecurrence;
  var UI = root.TaskRecurrenceUI;
  if (!R || !UI) return;
  var T = UI.T;
  var byId = UI.byId;
  var value = UI.value;

  function editorChanges() {
    var changes = {
      title: value("task-edit-title").trim() || undefined,
      description: value("task-edit-description").trim() || null,
      assignee_id: value("task-edit-assignee") || null,
    };
    var priority = value("task-edit-priority");
    var values = ["low", "medium", "high", "urgent"];
    changes.priority = priority === "" ? null : values[parseInt(priority, 10)] || null;
    var due = value("task-edit-due");
    var allDay = byId("task-edit-all-day");
    if (root.GBTasksDeadline && typeof root.GBTasksDeadline.payload === "function") {
      var deadline = root.GBTasksDeadline.payload(due, !!(allDay && allDay.checked));
      if (deadline) Object.assign(changes, deadline);
    } else if (due) {
      try {
        changes.due_date = typeof root.serializeDueInput === "function"
          ? root.serializeDueInput(due, allDay && allDay.checked ? "date" : "instant")
          : (allDay && allDay.checked ? due : new Date(due).toISOString());
      } catch (_error) {
        changes.due_date = due;
      }
    }
    return changes;
  }

  function decorateEditor(taskId) {
    var box = byId("task-edit-series");
    if (!box) return;
    var found = R.findSeriesByTask(taskId);
    if (!found) {
      box.hidden = true;
      return;
    }
    box.hidden = false;
    box.setAttribute("data-series", found.series.id);
    box.setAttribute("data-occurrence", found.key);
    var summary = byId("task-edit-series-summary");
    if (summary) {
      summary.textContent = R.describeSchedule(
        found.series.schedule,
        (document.documentElement && document.documentElement.lang) || "en",
      );
    }
    var hintEl = byId("task-edit-series-hint");
    if (hintEl) {
      hintEl.textContent = T(
        "tasks-repeat-completed-preserved",
        "Completed occurrences keep their owner, discussion and dates.",
      );
    }
    var complete = byId("task-edit-complete-btn");
    if (complete && complete.style.display === "none") {
      R.setOccurrenceStatus(found.series.id, found.key, "completed");
    }
  }

  function applySeriesSave() {
    var taskId = value("task-edit-id");
    var found = R.findSeriesByTask(taskId);
    if (!found) return;
    if ((value("task-edit-series-scope") || "this") === "this") {
      var base = root.__taskRecurrenceBaseSave;
      if (typeof base === "function") base();
      return;
    }
    var hintEl = byId("task-edit-series-hint");
    if (hintEl) hintEl.textContent = "";
    R.applyEdit(found.series.id, found.series.revision, found.key, "following", editorChanges(), {})
      .then(function () {
        if (typeof root.closeTaskEditor === "function") root.closeTaskEditor();
        if (typeof root.showToast === "function") {
          root.showToast(T("tasks-repeat-saved", "Task saved"), "success");
        }
        if (root.htmx && root.htmx.trigger) root.htmx.trigger(document.body, "taskCreated");
      })
      .catch(function (error) {
        if (hintEl) {
          hintEl.textContent = error.message && /changed/.test(error.message)
            ? T("tasks-repeat-conflict", "The series changed in another window. Reopen the task and try again.")
            : T("tasks-repeat-save-failed", "Could not update the recurring series: { $message }", {
              message: error.message || "",
            });
        }
      });
  }

  function cancelSeriesFuture() {
    var taskId = value("task-edit-id");
    var found = R.findSeriesByTask(taskId);
    if (!found) return;
    var hintEl = byId("task-edit-series-hint");
    R.applyEdit(found.series.id, found.series.revision, found.key, "following", {}, { cancel: true })
      .then(function () {
        if (typeof root.closeTaskEditor === "function") root.closeTaskEditor();
        if (typeof root.showToast === "function") {
          root.showToast(T("tasks-repeat-cancelled", "Future occurrences cancelled"), "success");
        }
        if (root.htmx && root.htmx.trigger) root.htmx.trigger(document.body, "taskCreated");
      })
      .catch(function (error) {
        if (hintEl) {
          hintEl.textContent = T("tasks-repeat-save-failed", "Could not update the recurring series: { $message }", {
            message: error.message || "",
          });
        }
      });
  }

  function wrapEditor() {
    var baseEdit = root.editTask;
    if (typeof baseEdit === "function" && !baseEdit.__taskRecurrence) {
      var edit = function (taskId) {
        var result = baseEdit.apply(this, arguments);
        setTimeout(function () {
          decorateEditor(taskId);
        }, 0);
        return result;
      };
      edit.__taskRecurrence = true;
      root.editTask = edit;
    }
    var baseSave = root.saveTaskEdit;
    if (typeof baseSave === "function" && !baseSave.__taskRecurrence) {
      root.__taskRecurrenceBaseSave = baseSave;
      var save = function () {
        var box = byId("task-edit-series");
        if (box && !box.hidden && value("task-edit-series-scope") === "following") {
          return applySeriesSave();
        }
        return baseSave.apply(this, arguments);
      };
      save.__taskRecurrence = true;
      root.saveTaskEdit = save;
    }
    var modal = byId("task-edit-modal");
    if (modal && typeof MutationObserver === "function") {
      var wasOpen = false;
      new MutationObserver(function () {
        var isOpen = modal.style.display === "flex";
        if (isOpen && !wasOpen) decorateEditor(value("task-edit-id"));
        wasOpen = isOpen;
      }).observe(modal, { attributes: true, attributeFilter: ["style"] });
    }
    [["completeTask", "completed"], ["reopenTask", "materialized"], ["deleteTask", "cancelled"]]
      .forEach(function (pair) {
        var base = root[pair[0]];
        if (typeof base !== "function" || base.__taskRecurrence) return;
        var wrapped = function (taskId) {
          R.statusForTask(taskId, pair[1]);
          return base.apply(this, arguments);
        };
        wrapped.__taskRecurrence = true;
        root[pair[0]] = wrapped;
      });
    var cancel = byId("task-edit-series-cancel");
    if (cancel) cancel.addEventListener("click", cancelSeriesFuture);
  }

  function init() {
    wrapEditor();
  }

  root.TaskRecurrenceEditor = { init: init, decorateEditor: decorateEditor };
  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", init);
  } else {
    init();
  }
})(typeof window !== "undefined" ? window : globalThis);
