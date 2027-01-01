"use strict";
/* #4291 — shared helpers for the Project planning review screen. */
(function (window) {
  function parseError(payload, fallback) {
    if (payload) {
      if (payload.message) return String(payload.message);
      if (payload.error) return String(payload.error);
    }
    return fallback;
  }

  async function readJson(response) {
    try {
      return await response.json();
    } catch (parseError) {
      return null;
    }
  }

  function csrfToken() {
    var match = String((document && document.cookie) || "").match(/(?:^|;\s*)csrf_token=([^;]+)/);
    return match ? decodeURIComponent(match[1]) : "";
  }

  function writeHeaders(extra) {
    var headers = Object.assign({ "Content-Type": "application/json" }, extra || {});
    var token = csrfToken();
    if (token && !headers["X-CSRF-Token"]) headers["X-CSRF-Token"] = token;
    return headers;
  }

  function isReadOnlyFailure(payload, status) {
    return status === 403 || !!(payload && (payload.error === "viewer_read_only" || payload.code === "viewer_read_only"));
  }

  function readOnlyMessage(t) {
    return t("project-intake-viewer", "Viewer permissions are read-only. The plan was not changed.");
  }

  function failureMessage(payload, status, fallback, t) {
    return isReadOnlyFailure(payload, status) ? readOnlyMessage(t) : parseError(payload, fallback);
  }

  async function refreshPreview(state, stillCurrent, buildPayload) {
    var draft = state.draft;
    if (!draft || typeof buildPayload !== "function") return;
    try {
      var response = await fetch("/api/project-planning/drafts/" + encodeURIComponent(draft.id) + "/publish-preview", {
        method: "POST",
        credentials: "same-origin",
        headers: writeHeaders(),
        body: JSON.stringify(buildPayload())
      });
      if (!stillCurrent() || !response.ok) return;
      var preview = await readJson(response);
      if (!stillCurrent() || !preview) return;
      if (state.draft && state.draft.revision === draft.revision && !state.requiresReview) {
        state.preview = preview;
      }
    } catch (previewError) {
      if (stillCurrent()) state.preview = null;
    }
  }

  function collectRerunIds(state) {
    var tasks = state.draft && Array.isArray(state.draft.tasks) ? state.draft.tasks : [];
    var selectedSummary = {};
    tasks.forEach(function (task) {
      if (task.kind === "summary" && state.selectedPackages[task.id]) selectedSummary[task.id] = true;
    });
    var byId = {};
    tasks.forEach(function (task) { byId[task.id] = task; });
    return tasks.filter(function (task) {
      var cursor = task;
      var guard = 0;
      while (cursor && guard < 100) {
        if (selectedSummary[cursor.id]) return true;
        cursor = cursor.parent_id ? byId[cursor.parent_id] : null;
        guard += 1;
      }
      return false;
    }).map(function (task) { return task.id; });
  }

  window.ProjectPlanningApi = {
    parseError: parseError,
    readJson: readJson,
    writeHeaders: writeHeaders,
    isReadOnlyFailure: isReadOnlyFailure,
    readOnlyMessage: readOnlyMessage,
    failureMessage: failureMessage,
    refreshPreview: refreshPreview,
    collectRerunIds: collectRerunIds
  };
})(window);
