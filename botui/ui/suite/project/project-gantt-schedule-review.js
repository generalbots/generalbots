"use strict";

/*
 * #4828 — Project Gantt drag/keyboard schedule preview + explicit confirm.
 *
 * Previews never mutate tasks and never issue network requests. The bounded
 * WASM worker client is preferred when available, with a fail-closed local
 * parity fallback. Only the explicit Confirm action posts to
 * /api/projects/:project_id/tasks/:task_id/schedule-change with
 * confirm=true and the preview's base_revision; stale conflicts and refusals
 * keep the draft and original task untouched.
 */
(function (root) {
  var core = root.ProjectGanttScheduleCore;
  var ui = root.ProjectGanttScheduleUI;
  if (!core || !ui) return;
  var t = core.t;
  var clone = core.clone;
  var state = {
    draft: null,
    confirmPromise: null,
    seq: 0,
    drag: null,
    bound: false
  };

  function renderDraft(draft, busy) {
    ui.renderReview(draft, !!busy || !!state.confirmPromise);
    if (draft.state === "review") ui.showReviewStatus(draft);
  }
  function applyPreview(taskId, task, uid, startDay, endDay, engineInfo, options) {
    var optionsValue = options || {};
    var result = engineInfo.result;
    var engine = engineInfo.engine;
    if (!result || result.refused || result.ok === false) {
      state.draft = null;
      ui.hideReview();
      ui.showPreviewRefusal(result || { code: "refused" }, taskId, engine);
      return {
        ok: false, refused: true, applied: false, preview_only: true,
        requires_explicit_commit: true, engine: engine,
        code: (result && result.code) || "refused",
        reason: (result && result.reason) || ""
      };
    }
    var days = core.taskDays(task, uid);
    var oldStartDay = days ? days.start : null;
    var oldEndDay = days ? days.end : null;
    var oldStartDate = core.dateOnly(core.taskValue(task, ["start_date", "startDate"])) ||
      core.dateFromGanttDay(oldStartDay);
    var oldEndDate = core.dateOnly(core.taskValue(task, ["end_date", "endDate"])) ||
      oldStartDate;
    var newStartDay = result.start_day != null ? result.start_day : startDay;
    var newEndDay = result.end_day != null ? result.end_day : endDay;
    var newStartDate = core.dateFromGanttDay(newStartDay);
    var newEndDate = core.dateFromGanttDay(newEndDay);
    var calendar = optionsValue.calendar || core.ganttCalendar();
    var warnings = core.warningsFor(task, newStartDay, newEndDay, calendar);
    var draft = {
      projectId: core.projectId(),
      taskId: String(taskId),
      taskName: task.name || String(taskId),
      taskUid: uid > 0 ? uid : null,
      uid: uid > 0 ? uid : 0,
      oldStartDay: oldStartDay,
      oldEndDay: oldEndDay,
      oldStartDate: oldStartDate,
      oldEndDate: oldEndDate,
      proposedStartDay: newStartDay,
      proposedEndDay: newEndDay,
      startDay: newStartDay,
      endDay: newEndDay,
      proposedStartDate: newStartDate,
      proposedEndDate: newEndDate,
      newStartDate: newStartDate,
      newEndDate: newEndDate,
      baseRevision: core.baseRevision(),
      warnings: warnings,
      engine: engine,
      source: optionsValue.source || "nudge",
      state: "review",
      refusalCode: "",
      refusalReason: "",
      conflict: null
    };
    state.draft = draft;
    renderDraft(draft, false);
    return {
      ok: true, refused: false, applied: false, preview_only: true,
      requires_explicit_commit: true, engine: engine,
      task_uid: uid > 0 ? uid : null, uid: uid > 0 ? uid : 0,
      start_day: newStartDay, end_day: newEndDay,
      draft: clone(draft)
    };
  }
  function previewProposal(taskId, startDay, endDay, options) {
    if (state.confirmPromise) return Promise.resolve(null);
    var task = core.findTask(taskId);
    if (!task) return Promise.resolve(null);
    var uid = core.uidForTask(taskId);
    var calendar = (options && options.calendar) || core.ganttCalendar();
    var seq = state.seq + 1;
    state.seq = seq;
    return core.previewWithEngine(task, uid, startDay, endDay, calendar)
      .then(function (engineInfo) {
        if (seq !== state.seq || state.confirmPromise) return null;
        return applyPreview(taskId, task, uid, startDay, endDay, engineInfo, options);
      });
  }
  function previewNudge(taskId, direction) {
    var task = core.findTask(taskId);
    if (!task) return Promise.resolve(null);
    var raw = Number(direction);
    var delta = raw < 0 ? -Math.max(1, Math.abs(Math.round(raw || 0)))
      : Math.max(1, Math.round(raw || 0));
    var shifted = core.shiftedDates(task, delta);
    if (!shifted) {
      ui.setStatus(t("project-load-status-invalid", "Cannot preview"), "error", {
        "data-refusal-code": "invalid_range",
        "data-refusal-task-id": String(taskId),
        "data-applied": "false"
      });
      return Promise.resolve({
        ok: false, refused: true, code: "invalid_range", applied: false,
        preview_only: true, requires_explicit_commit: true
      });
    }
    var startDay = core.dateToGanttDay(shifted.startDate);
    var endDay = core.dateToGanttDay(shifted.endDate);
    return previewProposal(taskId, startDay, endDay, {
      source: "keyboard",
      proposedStartDate: shifted.startDate,
      proposedEndDate: shifted.endDate
    });
  }

  function requestHeaders(extra) {
    var headers = Object.assign({ "Content-Type": "application/json" }, extra || {});
    if (typeof root.projectCsrfHeaders === "function") {
      return root.projectCsrfHeaders(headers);
    }
    try {
      var document = core.doc();
      var cookie = document ? document.cookie : "";
      var match = String(cookie || "").match(/(?:^|;\s*)csrf_token=([^;]+)/);
      if (match) headers["X-CSRF-Token"] = decodeURIComponent(match[1]);
    } catch (error) { /* cookie access unavailable */ }
    return headers;
  }
  function postJson(url, body) {
    var fetchFn = root.fetch || (typeof fetch === "function" ? fetch : null);
    if (typeof fetchFn !== "function") {
      return Promise.reject(core.errorWith("network_unavailable"));
    }
    return Promise.resolve(fetchFn(url, {
      method: "POST",
      headers: requestHeaders(),
      credentials: "same-origin",
      body: JSON.stringify(body)
    })).then(function (response) {
      if (!response) return { ok: false, status: 0, data: null };
      if (typeof response.text === "function") {
        return response.text().then(function (text) {
          var data = null;
          try { data = text ? JSON.parse(text) : null; } catch (error) { data = null; }
          return { ok: !!response.ok, status: response.status, data: data };
        });
      }
      if (typeof response.json === "function") {
        return response.json().then(function (data) {
          return { ok: !!response.ok, status: response.status, data: data };
        });
      }
      return { ok: !!response.ok, status: response.status, data: null };
    });
  }
  function serverCode(data) {
    if (!data || typeof data !== "object") return "";
    if (data.code) return String(data.code);
    if (data.refusal && data.refusal.code) return String(data.refusal.code);
    return "";
  }
  function applyConfirmed(draft, task, previous, data) {
    var saved = data.task && data.task.id ? data.task : clone(task);
    if (!data.task || !data.task.id) {
      var next = data.new || {};
      if (next.start_date) saved.start_date = next.start_date;
      if (next.end_date) saved.end_date = next.end_date;
      if (next.duration_days != null) saved.duration_days = next.duration_days;
      if (task.startDate != null) saved.startDate = saved.start_date;
      if (task.endDate != null) saved.endDate = saved.end_date;
    }
    if (saved.start_date && task.startDate != null) saved.startDate = saved.start_date;
    if (saved.end_date && task.endDate != null) saved.endDate = saved.end_date;
    var resulting = data.resulting_revision != null
      ? Number(data.resulting_revision) : null;
    var edit = root.ProjectTaskSheetEdit;
    if (edit && typeof edit.applyScheduleResult === "function") {
      edit.applyScheduleResult(saved, resulting, previous);
    } else {
      var list = core.taskList();
      var index = list.findIndex(function (item) {
        return String(item && item.id) === String(saved.id);
      });
      if (index >= 0) list[index] = saved;
      if (root.currentProjectData && resulting != null && isFinite(resulting)) {
        root.currentProjectData.revision = resulting;
      }
      if (typeof root.renderGantt === "function") {
        root.renderGantt(list, root.currentZoom || "week");
      }
    }
    state.draft = null;
    ui.hideReview();
    ui.setStatus(t("project-task-scheduling-saved", "Scheduling saved."), "success", {
      "data-task-id": draft.taskId,
      "data-applied": "true",
      "data-resulting-revision": resulting != null && isFinite(resulting) ? resulting : ""
    });
  }
  function confirmDraft() {
    if (!state.draft) {
      return Promise.resolve({ ok: false, refused: true, code: "no_draft" });
    }
    if (state.confirmPromise) return state.confirmPromise;
    var draft = state.draft;
    var task = core.findTask(draft.taskId);
    if (!task) {
      return Promise.resolve({ ok: false, refused: true, code: "task_not_found" });
    }
    var pid = draft.projectId || core.projectId();
    var body = {
      confirm: true,
      proposed_start_day: draft.proposedStartDay,
      proposed_end_day: draft.proposedEndDay
    };
    if (draft.taskUid != null && draft.taskUid > 0) body.task_uid = draft.taskUid;
    if (draft.baseRevision != null) body.base_revision = draft.baseRevision;
    var url = "/api/projects/" + encodeURIComponent(pid) +
      "/tasks/" + encodeURIComponent(draft.taskId) + "/schedule-change";
    var previous = clone(core.taskList());
    draft.state = "saving";
    renderDraft(draft, true);
    state.confirmPromise = postJson(url, body).then(function (response) {
      var data = response.data;
      if (response.ok && data && data.applied === true) {
        applyConfirmed(draft, task, previous, data);
        return { ok: true, applied: true, data: data, draftCleared: true };
      }
      var code = serverCode(data);
      if (response.status === 409 || code === "revision_conflict") {
        var conflictData = data || {};
        if (conflictData.code == null) conflictData.code = "revision_conflict";
        draft.state = "conflict";
        draft.refusalCode = "revision_conflict";
        draft.conflict = {
          code: "revision_conflict",
          expected_revision: conflictData.expected_revision,
          current_revision: conflictData.current_revision
        };
        renderDraft(draft, false);
        ui.setStatus(ui.conflictMessage(conflictData), "error", {
          "data-task-id": draft.taskId,
          "data-conflict-code": "revision_conflict",
          "data-expected-revision": conflictData.expected_revision,
          "data-current-revision": conflictData.current_revision,
          "data-draft-state": "conflict",
          "data-applied": "false"
        });
        return {
          ok: false, conflict: true, refused: true, code: "revision_conflict",
          status: response.status, data: conflictData, draftKept: true
        };
      }
      var reason = data && (
        (data.refusal && data.refusal.reason) || data.reason || data.error
      );
      draft.state = "refused";
      draft.refusalCode = code || "refused";
      draft.refusalReason = reason || "";
      draft.refusalMessage = reason || "";
      renderDraft(draft, false);
      ui.setStatus(core.refusalText(draft.refusalCode, draft.refusalReason, reason), "error", {
        "data-task-id": draft.taskId,
        "data-refusal-code": draft.refusalCode,
        "data-refusal-reason": draft.refusalReason,
        "data-refusal-task-id": draft.taskId,
        "data-draft-state": "refused",
        "data-applied": "false"
      });
      return {
        ok: false, refused: true, code: draft.refusalCode,
        reason: draft.refusalReason, status: response.status, data: data,
        draftKept: true
      };
    }).catch(function (error) {
      draft.state = "error";
      draft.errorMessage = t("project-error", "Error: {error}", {
        error: error && error.message ? error.message : String(error)
      });
      renderDraft(draft, false);
      ui.setStatus(draft.errorMessage, "error", {
        "data-task-id": draft.taskId,
        "data-draft-state": "error",
        "data-applied": "false"
      });
      return {
        ok: false, refused: true, code: (error && error.code) || "network_error",
        error: draft.errorMessage, draftKept: true
      };
    }).then(function (result) {
      state.confirmPromise = null;
      if (state.draft) renderDraft(state.draft, false);
      else ui.clearAttr(ui.reviewNode(), "data-busy");
      return result;
    });
    return state.confirmPromise;
  }
  function discardDraft() {
    state.draft = null;
    state.seq += 1;
    ui.hideReview();
    ui.setStatus("", "info", { "data-draft-state": "discarded", "data-applied": "false" });
    return { ok: true, discarded: true };
  }

  function onDragStart(event) {
    if (!event || state.confirmPromise || state.drag) return;
    if (event.button != null && event.button !== 0) return;
    var target = event.target;
    var bar = target && typeof target.closest === "function"
      ? target.closest(".gantt-bar, .gantt-milestone") : null;
    if (!bar) return;
    var row = typeof bar.closest === "function" ? bar.closest(".gantt-row") : null;
    var taskId = bar.getAttribute("data-task-id") ||
      (row && row.getAttribute ? row.getAttribute("data-task-id") : null);
    if (!taskId || !core.findTask(taskId)) return;
    var api = core.geometry();
    var px = api && api.PX_PER_DAY
      ? (api.PX_PER_DAY[root.currentZoom || "week"] || 18) : 18;
    state.drag = {
      taskId: String(taskId),
      startX: Number(event.clientX) || 0,
      lastX: Number(event.clientX) || 0,
      pxPerDay: px > 0 ? px : 18,
      pointerId: event.pointerId
    };
  }
  function onDragMove(event) {
    if (!state.drag || !event) return;
    if (state.drag.pointerId != null && event.pointerId != null &&
        state.drag.pointerId !== event.pointerId) return;
    state.drag.lastX = Number(event.clientX) || state.drag.startX;
  }
  function onDragEnd(event) {
    var drag = state.drag;
    if (!drag || !event) return;
    if (drag.pointerId != null && event.pointerId != null &&
        drag.pointerId !== event.pointerId) return;
    state.drag = null;
    var x = Number(event.clientX);
    if (!isFinite(x)) x = drag.lastX;
    var delta = Math.round((x - drag.startX) / drag.pxPerDay);
    if (!delta) return;
    var task = core.findTask(drag.taskId);
    if (!task) return;
    var uid = core.uidForTask(drag.taskId);
    var days = core.taskDays(task, uid);
    if (!days) return;
    previewProposal(drag.taskId, days.start + delta, days.end + delta, {
      source: "drag"
    });
  }
  function onDragCancel() { state.drag = null; }
  function onClick(event) {
    var target = event && event.target;
    if (!target || typeof target.closest !== "function") return;
    var confirm = target.closest("[data-gantt-schedule-confirm]");
    if (confirm) {
      if (event.preventDefault) event.preventDefault();
      confirmDraft();
      return;
    }
    var discard = target.closest("[data-gantt-schedule-discard]");
    if (discard) {
      if (event.preventDefault) event.preventDefault();
      discardDraft();
    }
  }
  function installBindings() {
    if (state.bound) return;
    var document = core.doc();
    if (!document || typeof document.addEventListener !== "function") return;
    document.addEventListener("click", onClick, false);
    document.addEventListener("pointerdown", onDragStart, true);
    document.addEventListener("pointermove", onDragMove, true);
    document.addEventListener("pointerup", onDragEnd, true);
    document.addEventListener("pointercancel", onDragCancel, true);
    document.addEventListener("mousedown", onDragStart, true);
    document.addEventListener("mousemove", onDragMove, true);
    document.addEventListener("mouseup", onDragEnd, true);
    state.bound = true;
  }
  function configure(options) {
    var result = core.configure(options);
    state.draft = null;
    state.confirmPromise = null;
    state.seq = 0;
    state.drag = null;
    ui.hideReview();
    return result;
  }
  function reset() {
    state.draft = null;
    state.confirmPromise = null;
    state.seq = 0;
    state.drag = null;
    core.resetWasm();
    ui.hideReview();
    var node = ui.statusNode();
    if (node) {
      node.textContent = "";
      ui.clearAttr(node, "data-tone");
    }
  }

  installBindings();
  root.ProjectGanttScheduleReview = {
    WORKER_URL: core.WORKER_URL,
    WASM_URL: core.WASM_URL,
    DEFAULT_TIMEOUT_MS: core.DEFAULT_TIMEOUT_MS,
    previewNudge: previewNudge,
    previewProposal: previewProposal,
    confirmDraft: confirmDraft,
    confirm: confirmDraft,
    discardDraft: discardDraft,
    discard: discardDraft,
    currentDraft: function () { return clone(state.draft); },
    configure: configure,
    reset: reset,
    installBindings: installBindings,
    ganttCalendar: core.ganttCalendar
  };
})(typeof window !== "undefined" ? window : globalThis);
