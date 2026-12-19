"use strict";

/* #4292 — side-by-side rendering and pin/reject binding for leveling. */

(function (root) {
  var core =
    root.GBProjectSimulation ||
    (typeof globalThis !== "undefined" && globalThis.GBProjectSimulation) ||
    null;
  function toNumber(value, fallback) {
    var parsed = Number(value);
    return isFinite(parsed) ? parsed : fallback;
  }
  function roundHours(value) { return Math.round(toNumber(value, 0) * 100) / 100; }
  function esc(value) {
    return String(value == null ? "" : value)
      .replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;").replace(/'/g, "&#39;");
  }
  function t(key, fallback, params) {
    if (typeof root.gbT === "function") return root.gbT(key, fallback, params);
    return String(fallback).replace(/\{\s*\$?([\w]+)\s*\}/g, function (token, name) {
      return params && params[name] != null ? params[name] : token;
    });
  }
  function hours(value) { return t("project-load-hours", "{ $hours }h", { hours: core ? core.roundHours(value) : roundHours(value) }); }
  function days(value) { return t("project-days-value", "{ $days }d", { days: Math.round(Number(value) || 0) }); }

  function statusBadge(result) {
    if (result.proven_infeasible) return t("project-load-level-infeasible", "Proven infeasible");
    if (result.stopped_at_time_limit) return t("project-load-level-limit", "Search stopped at the time limit");
    return t("project-load-level-feasible", "Overloads resolved");
  }
  function renderLeveling(result) {
    if (!result) {
      return '<p class="project-load-muted" role="status">' +
        esc(t("project-load-status-invalid", "Cannot preview")) + '</p>';
    }
    var moves = (result.moves || []).map(function (move) {
      return '<tr data-task-id="' + esc(move.task_id) + '" data-move-id="' + esc(move.id) + '">' +
        '<td>' + esc(move.task_name) + (move.pinned ? ' <span class="project-load-badge">' +
          esc(t("project-load-level-pinned", "Pinned")) + '</span>' : '') + '</td>' +
        '<td>' + esc(move.resource_name) + '</td>' +
        '<td>' + esc(move.original_start) + ' → ' + esc(move.proposed_start) + '</td>' +
        '<td>' + esc(move.original_finish) + ' → ' + esc(move.proposed_finish) + '</td>' +
        '<td class="num">' + esc(hours(move.daily_hours_before)) + ' → ' + esc(hours(move.daily_hours_after)) + '</td>' +
        '<td class="num">' + esc(days(move.float_before_days)) + ' → ' + esc(days(move.float_after_days)) + '</td>' +
        '<td>' + esc(move.reason) + '</td>' +
        '<td>' +
          '<button type="button" class="btn-secondary project-load-pin" data-task-id="' + esc(move.task_id) + '">' +
            esc(t("project-load-level-pin", "Pin")) + '</button> ' +
          '<button type="button" class="btn-secondary project-load-reject" data-task-id="' + esc(move.task_id) + '">' +
            esc(t("project-load-level-reject", "Reject")) + '</button>' +
        '</td></tr>';
    }).join('');
    var unresolved = (result.unresolved || []).map(function (item) {
      return '<li><strong>' + esc(item.resource_name) + '</strong>: ' +
        esc(item.reason) + ' <span class="project-load-muted">' +
        esc(t("project-load-level-scarce-role", "Scarce role: {role}", { role: item.scarce_role })) +
        '</span></li>';
    }).join('');
    var milestones = (result.affected_milestones || []).map(function (item) {
      var name = typeof item === "string" ? item : (item.name || item.id);
      var dates = typeof item === "string" ? ""
        : " (" + esc(item.original_date || "") + " → " + esc(item.proposed_date || "") + ")";
      return '<li>' + esc(name) + dates + '</li>';
    }).join('');
    return '<div class="project-load-result" data-status="' + esc(result.status) + '">' +
      '<h4 class="project-load-result-title">' +
        esc(t("project-load-level-title", "Proposed leveling")) + ' · ' + esc(statusBadge(result)) + '</h4>' +
      '<div class="project-load-grid">' +
        '<div class="project-load-card"><span class="project-load-card-label">' +
          esc(t("project-load-level-before-total", "Excess before")) + '</span><strong class="project-load-card-value">' +
          esc(hours(result.overloaded_hours_before)) + '</strong></div>' +
        '<div class="project-load-card"><span class="project-load-card-label">' +
          esc(t("project-load-level-after-total", "Excess after")) + '</span><strong class="project-load-card-value">' +
          esc(hours(result.overloaded_hours_after)) + '</strong></div>' +
        '<div class="project-load-card"><span class="project-load-card-label">' +
          esc(t("project-load-level-moves", "Proposed moves")) + '</span><strong class="project-load-card-value">' +
          esc(String((result.moves || []).length)) + '</strong></div>' +
      '</div>' +
      (moves ? '<div class="project-load-impact-wrap"><table class="task-list-table project-load-impact">' +
        '<caption>' + esc(t("project-load-level-moves", "Proposed moves")) + '</caption>' +
        '<thead><tr>' +
        '<th scope="col">' + esc(t("project-load-level-task", "Task")) + '</th>' +
        '<th scope="col">' + esc(t("project-load-level-owner", "Owner")) + '</th>' +
        '<th scope="col">' + esc(t("project-load-level-original", "Original")) + ' → ' +
          esc(t("project-load-level-proposed", "Proposed")) + '</th>' +
        '<th scope="col">' + esc(t("project-load-finish", "Finish")) + '</th>' +
        '<th scope="col">' + esc(t("project-load-level-daily-hours", "Daily hours")) + '</th>' +
        '<th scope="col">' + esc(t("project-load-level-float", "Float")) + '</th>' +
        '<th scope="col">' + esc(t("project-load-level-reason", "Reason")) + '</th>' +
        '<th scope="col"></th></tr></thead><tbody>' + moves + '</tbody></table></div>'
        : '<p class="project-load-muted" role="status">' +
          esc(t("project-load-level-none", "No overload to level.")) + '</p>') +
      (milestones ? '<div class="project-load-unresolved"><h5>' +
        esc(t("project-load-level-milestones", "Affected milestones")) + '</h5><ul>' +
        milestones + '</ul></div>' : '') +
      (unresolved ? '<div class="project-load-unresolved"><h5>' +
        esc(t("project-load-level-unresolved", "Unresolved bottlenecks")) + '</h5><ul>' +
        unresolved + '</ul></div>' : '') +
      '<p class="project-load-muted">' + esc(result.explanation) + '</p>' +
      '</div>';
  }
  function bindLeveling(host, onPin, onReject) {
    if (!host || !host.querySelectorAll) return;
    host.querySelectorAll(".project-load-pin").forEach(function (button) {
      button.addEventListener("click", function () {
        onPin(button.getAttribute("data-task-id"));
      });
    });
    host.querySelectorAll(".project-load-reject").forEach(function (button) {
      button.addEventListener("click", function () {
        onReject(button.getAttribute("data-task-id"));
      });
    });
  }
  root.GBProjectSimulationLeveling = { renderLeveling: renderLeveling, bindLeveling: bindLeveling };
})(typeof window !== "undefined" ? window : (typeof globalThis !== "undefined" ? globalThis : this));
