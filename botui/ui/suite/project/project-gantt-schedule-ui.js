"use strict";

/*
 * #4828 — DOM surface for the Project Gantt schedule review: status region
 * plus the explicit review panel with old/new dates, warning codes and
 * conflict/refusal messages. Rendering never mutates a task.
 */
(function (root) {
  var core = root.ProjectGanttScheduleCore;
  if (!core) return;
  var t = core.t;
  var esc = core.esc;
  var STATUS_ATTRS = [
    "data-preview-engine", "data-task-id", "data-refusal-code",
    "data-refusal-reason", "data-refusal-task-id", "data-conflict-code",
    "data-expected-revision", "data-current-revision", "data-applied",
    "data-resulting-revision", "data-draft-state"
  ];

  function clearAttr(node, name) {
    if (node && typeof node.removeAttribute === "function") node.removeAttribute(name);
  }
  function statusNode() {
    var document = core.doc();
    if (!document) return null;
    var node = typeof document.getElementById === "function"
      ? document.getElementById("project-gantt-preview-status") : null;
    if (node) return node;
    if (typeof document.createElement !== "function") return null;
    node = document.createElement("div");
    node.id = "project-gantt-preview-status";
    node.className = "project-tracking-status project-gantt-preview-status";
    node.setAttribute("role", "status");
    node.setAttribute("aria-live", "polite");
    node.setAttribute("aria-atomic", "true");
    return node;
  }
  function setStatus(text, tone, attrs) {
    var node = statusNode();
    if (!node) return null;
    node.textContent = String(text == null ? "" : text);
    node.setAttribute("data-tone", tone || "info");
    STATUS_ATTRS.forEach(function (key) { clearAttr(node, key); });
    Object.keys(attrs || {}).forEach(function (key) {
      if (attrs[key] != null && attrs[key] !== "") {
        node.setAttribute(key, String(attrs[key]));
      }
    });
    return node;
  }
  function reviewNode() {
    var document = core.doc();
    if (!document) return null;
    var node = typeof document.getElementById === "function"
      ? document.getElementById("project-gantt-schedule-review") : null;
    if (node) return node;
    if (typeof document.createElement !== "function") return null;
    node = document.createElement("section");
    node.id = "project-gantt-schedule-review";
    node.className = "project-load project-gantt-schedule-review";
    node.setAttribute("role", "region");
    node.setAttribute("aria-live", "polite");
    node.hidden = true;
    return node;
  }
  function hideReview() {
    var node = reviewNode();
    if (!node) return;
    node.hidden = true;
    if (node.style) node.style.display = "none";
    if (typeof node.setAttribute === "function") node.setAttribute("hidden", "");
    node.innerHTML = "";
    clearAttr(node, "data-state");
    clearAttr(node, "data-task-id");
    clearAttr(node, "data-preview-engine");
    clearAttr(node, "data-old-start");
    clearAttr(node, "data-old-end");
    clearAttr(node, "data-new-start");
    clearAttr(node, "data-new-end");
    clearAttr(node, "data-refusal-code");
    clearAttr(node, "data-conflict-code");
    clearAttr(node, "data-busy");
  }
  function conflictMessage(data) {
    var text = t("project-edit-conflict",
      "The project changed elsewhere. Your draft is kept; reload before saving.");
    if (data && data.expected_revision != null && data.current_revision != null) {
      text += " " + t("project-edit-conflict-revisions",
        "Expected revision { $expected }, current revision { $current }.", {
          expected: data.expected_revision,
          current: data.current_revision
        });
    }
    return text;
  }
  function errorText(draft) {
    if (draft.state === "conflict") {
      var data = draft.conflict || {};
      var text = t("project-edit-conflict",
        "The project changed elsewhere. Your draft is kept; reload before saving.");
      if (data.expected_revision != null && data.current_revision != null) {
        text += " " + t("project-edit-conflict-revisions",
          "Expected revision { $expected }, current revision { $current }.", {
            expected: data.expected_revision,
            current: data.current_revision
          });
      }
      return text;
    }
    if (draft.state === "refused") {
      return core.refusalText(draft.refusalCode, draft.refusalReason, draft.refusalMessage);
    }
    if (draft.state === "error") return draft.errorMessage || "";
    return "";
  }
  function renderReview(draft, busy) {
    var node = reviewNode();
    if (!node || !draft) return;
    node.hidden = false;
    if (node.style) node.style.display = "";
    if (typeof node.removeAttribute === "function") node.removeAttribute("hidden");
    var warnings = draft.warnings && draft.warnings.length
      ? '<p class="project-load-muted" data-gantt-review-warnings="' +
        esc(core.codesText(draft.warnings)) + '">' +
        esc(t("project-report-warnings", "Warnings")) + ": " +
        esc(core.codesText(draft.warnings)) + "</p>"
      : "";
    var error = errorText(draft);
    var errorHtml = error
      ? '<p class="project-load-muted" role="alert" data-gantt-review-error="' +
        esc(draft.state || "error") + '">' + esc(error) + "</p>"
      : "";
    var disabled = busy ? " disabled" : "";
    node.setAttribute("data-state", draft.state || "review");
    node.setAttribute("data-task-id", String(draft.taskId));
    node.setAttribute("data-preview-engine", draft.engine || "local");
    node.setAttribute("data-old-start", draft.oldStartDate);
    node.setAttribute("data-old-end", draft.oldEndDate);
    node.setAttribute("data-new-start", draft.proposedStartDate);
    node.setAttribute("data-new-end", draft.proposedEndDate);
    if (draft.refusalCode) node.setAttribute("data-refusal-code", draft.refusalCode);
    else clearAttr(node, "data-refusal-code");
    if (draft.state === "conflict") node.setAttribute("data-conflict-code", "revision_conflict");
    else clearAttr(node, "data-conflict-code");
    if (busy) node.setAttribute("data-busy", "true");
    else clearAttr(node, "data-busy");
    node.innerHTML =
      '<div class="project-load-header"><h3>' +
      esc(t("project-load-preview-title", "Temporary move")) + "</h3>" +
      '<p class="project-load-muted">' +
      esc(t("project-load-hint", "Temporary preview — nothing is saved")) + "</p></div>" +
      '<div class="project-load-grid">' +
      '<div class="project-load-card"><span class="project-load-card-label">' +
      esc(draft.taskName || draft.taskId) + '</span><strong class="project-load-card-value">' +
      esc(draft.oldStartDate + " → " + draft.oldEndDate) + " → " +
      esc(draft.proposedStartDate + " → " + draft.proposedEndDate) + "</strong>" +
      '<span class="project-load-muted">' + esc(t("project-load-before", "Before")) + ": " +
      esc(draft.oldStartDate + " → " + draft.oldEndDate) + " · " +
      esc(t("project-load-after", "After")) + ": " +
      esc(draft.proposedStartDate + " → " + draft.proposedEndDate) + "</span></div></div>" +
      warnings + errorHtml +
      '<div class="project-load-controls">' +
      '<button type="button" class="btn-secondary" data-gantt-schedule-discard>' +
      esc(t("project-load-discard", "Discard preview")) + "</button>" +
      '<button type="button" class="btn-primary" data-gantt-schedule-confirm' + disabled + ">" +
      esc(t("project-task-scheduling-save", "Save scheduling")) + "</button></div>";
  }
  function showReviewStatus(draft) {
    return setStatus(
      t("project-load-hint", "Temporary preview — nothing is saved"),
      "info",
      {
        "data-preview-engine": draft.engine,
        "data-task-id": draft.taskId,
        "data-applied": "false",
        "data-draft-state": draft.state || "review"
      }
    );
  }
  function showPreviewRefusal(result, taskId, engine) {
    return setStatus(
      core.refusalText(result && result.code, result && result.reason),
      "error",
      {
        "data-preview-engine": engine,
        "data-refusal-code": (result && result.code) || "refused",
        "data-refusal-reason": (result && result.reason) || "",
        "data-refusal-task-id": taskId == null ? "" : String(taskId),
        "data-applied": "false"
      }
    );
  }

  root.ProjectGanttScheduleUI = {
    statusNode: statusNode,
    reviewNode: reviewNode,
    setStatus: setStatus,
    clearAttr: clearAttr,
    hideReview: hideReview,
    renderReview: renderReview,
    conflictMessage: conflictMessage,
    errorText: errorText,
    showReviewStatus: showReviewStatus,
    showPreviewRefusal: showPreviewRefusal
  };
})(typeof window !== "undefined" ? window : globalThis);
