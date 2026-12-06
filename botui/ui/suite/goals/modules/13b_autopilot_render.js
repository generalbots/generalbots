// #3227 — the visible Autopilot marks: badge, legend and objective summary.
//
// Every mark carries the icon AND a written label plus an accessible name, so
// the glyph is never the only carrier of meaning. Colours come from the
// `--id-*` tokens through the class/data attributes in goals-autopilot.css.
(function (app) {
  "use strict";

  const { state, escapeHtml } = app;

  // Inline, local SVG. `currentColor` keeps the mark on the identity tokens.
  const ICONS = {
    manual:
      '<path d="M9 11V6a1.5 1.5 0 0 1 3 0v5"/><path d="M12 11V4.5a1.5 1.5 0 0 1 3 0V11"/>' +
      '<path d="M15 11V6.5a1.5 1.5 0 0 1 3 0V14a7 7 0 0 1-7 7h-1.4a6.5 6.5 0 0 1-5.2-2.6L4 16.5a1.8 1.8 0 0 1 2.7-2.4L9 16"/>',
    running: '<polygon points="13 2 4 14 11 14 10 22 20 10 13 10 13 2"/>',
    paused:
      '<rect x="7" y="5" width="3.5" height="14" rx="1"/>' +
      '<rect x="13.5" y="5" width="3.5" height="14" rx="1"/>',
    failed:
      '<path d="M10.3 4.4 2.6 17.6A1.6 1.6 0 0 0 4 20h16a1.6 1.6 0 0 0 1.4-2.4L13.7 4.4a1.9 1.9 0 0 0-3.4 0z"/>' +
      '<line x1="12" y1="9" x2="12" y2="13.5"/><line x1="12" y1="16.5" x2="12.01" y2="16.5"/>',
    done: '<polyline points="20 6 9 17 4 12"/>',
  };

  function iconSvg(stateName, size) {
    const body = ICONS[stateName] || ICONS.manual;
    const px = size || 14;
    return (
      '<svg viewBox="0 0 24 24" width="' + px + '" height="' + px + '" fill="none" ' +
      'stroke="currentColor" stroke-width="2" stroke-linecap="round" ' +
      'stroke-linejoin="round" aria-hidden="true" focusable="false">' + body + "</svg>"
    );
  }

  function stateLabel(name) {
    return app.autopilotStateLabel(name);
  }

  function detailText(run) {
    return app.autopilotDetailText(run);
  }

  function badgeButton(kr) {
    const resolved = app.autopilotStateOf(kr);
    const label = stateLabel(resolved.state) || "Autopilot";
    const accessible = app.autopilotAccessibleName(kr) || ("Autopilot: " + label);
    const action = app.autopilotText("goals-autopilot-open-runs", "Open in the Runs tab");
    const name = accessible + "\u2014" + action;
    return (
      '<button type="button" class="autopilot-badge" data-autopilot-state="' +
      resolved.state + '" data-kr-autopilot="' + escapeHtml(kr.id) + '"' +
      ' aria-label="' + escapeHtml(name) + '" title="' + escapeHtml(name) + '">' +
      '<span class="autopilot-badge-mark" aria-hidden="true">' + iconSvg(resolved.state) + "</span>" +
      '<span class="autopilot-badge-text">' + escapeHtml(label) + "</span>" +
      "</button>"
    );
  }

  function krAutopilotBody(kr) {
    const resolved = app.autopilotStateOf(kr);
    const detail = resolved.run ? detailText(resolved.run) : "";
    return (
      badgeButton(kr) +
      (detail ? '<span class="autopilot-detail">' + escapeHtml(detail) + "</span>" : "")
    );
  }

  // Full block used by the details panel (03_objectives).
  function renderKrAutopilot(kr) {
    return (
      '<div class="kr-autopilot" data-kr-autopilot-host="' + escapeHtml(kr.id) + '">' +
      krAutopilotBody(kr) + "</div>"
    );
  }

  // Static badge for one run card in the Runs tab.
  function renderRunAutopilot(run) {
    const info = app.autopilotState(run);
    const label = stateLabel(info.state);
    const raw = info.rawStatus ? info.rawStatus : "?";
    const reason = app.autopilotReasonText(run);
    const failures = app.autopilotFailureText(run);
    const output = app.autopilotLastOutputText(run);
    const name = app.autopilotText("goals-autopilot-a11y", "Autopilot: " + label, { state: label }) +
      " \u00b7 " + app.autopilotText("goals-autopilot-api-status", "API status: " + raw, { status: raw }) +
      (reason ? " \u00b7 " + reason : "") +
      (failures ? " \u00b7 " + failures : "") +
      (output ? " \u00b7 " + output : "");
    return (
      '<span class="autopilot-badge is-static" data-autopilot-state="' + info.state + '"' +
      ' aria-label="' + escapeHtml(name) + '" title="' + escapeHtml(name) + '">' +
      '<span class="autopilot-badge-mark" aria-hidden="true">' + iconSvg(info.state) + "</span>" +
      '<span class="autopilot-badge-text">' + escapeHtml(label) + "</span>" +
      "</span>"
    );
  }

  // Objective-level summary: which states the objective's runs are in.
  function renderObjectiveSummary(objectiveId) {
    const runs = (state.runsByObjective && state.runsByObjective[objectiveId]) || [];
    if (!runs.length) return "";
    const counts = {};
    runs.forEach((run) => {
      const info = app.autopilotState(run);
      counts[info.state] = (counts[info.state] || 0) + 1;
    });
    const present = app.AUTOPILOT_STATES.filter((name) => counts[name]);
    const chips = present.map((name) => {
      return (
        '<span class="autopilot-chip" data-autopilot-state="' + name + '"' +
        ' aria-hidden="true">' + iconSvg(name, 12) + "<span>" + counts[name] + "</span></span>"
      );
    });
    const spoken = present.map((name) => stateLabel(name) + " " + counts[name]).join(", ");
    const label = app.autopilotText(
      "goals-autopilot-objective-summary",
      "Autopilot: " + spoken,
      { states: spoken },
    );
    return (
      '<span class="autopilot-summary" data-autopilot-summary="' + escapeHtml(objectiveId) + '"' +
      ' role="img" aria-label="' + escapeHtml(label) + '" title="' + escapeHtml(label) + '">' +
      '<span class="autopilot-summary-label">' +
      escapeHtml(app.autopilotText("goals-autopilot-label", "Autopilot")) + "</span>" +
      chips.join("") + "</span>"
    );
  }

  function legendHtml() {
    const title = app.autopilotText("goals-autopilot-legend-title", "Autopilot states");
    const items = app.AUTOPILOT_STATES.map((name) => {
      return (
        '<li class="autopilot-legend-item" data-autopilot-state="' + name + '">' +
        '<span class="autopilot-legend-mark" aria-hidden="true">' + iconSvg(name, 14) + "</span>" +
        '<span class="autopilot-legend-name">' + escapeHtml(stateLabel(name)) + "</span>" +
        '<span class="autopilot-legend-meaning">' +
        escapeHtml(app.autopilotStateHint(name)) + "</span>" +
        "</li>"
      );
    }).join("");
    return (
      '<h3 class="autopilot-legend-title" id="goals-autopilot-legend-heading">' +
      escapeHtml(title) + "</h3>" +
      '<p class="autopilot-legend-hint">' +
      escapeHtml(app.autopilotText("goals-autopilot-legend-hint",
        "The state comes from the goal-run API: status, reason, failures and last output.")) +
      "</p>" +
      '<ul class="autopilot-legend-list" role="list">' + items + "</ul>" +
      '<p class="autopilot-legend-foot">' +
      escapeHtml(app.autopilotText("goals-autopilot-binding-note",
        "A key result without a run stays manual.")) + "</p>"
    );
  }

  function paintLegend() {
    const title = app.autopilotText("goals-autopilot-legend-title", "Autopilot states");
    const host = document.getElementById("goals-autopilot-legend-body");
    if (host) host.innerHTML = legendHtml();
    const trigger = document.getElementById("goals-autopilot-legend-btn");
    if (trigger) {
      trigger.setAttribute("aria-label", title);
      trigger.setAttribute("title", title);
      if (!trigger.getAttribute("aria-expanded")) {
        trigger.setAttribute("aria-expanded", "false");
      }
      // The i18n pass can write an empty attribute when a catalogue value is
      // empty; re-assert the guaranteed name once it has run (#3227 UAT).
      if (typeof window.setTimeout === "function") {
        window.setTimeout(function () {
          if (trigger.getAttribute("aria-label")) return;
          trigger.setAttribute("aria-label", title);
          if (!trigger.getAttribute("title")) trigger.setAttribute("title", title);
        }, 0);
      }
    }
  }

  function findKeyResult(krId) {
    const krs = (state.selectedObjective && state.selectedObjective.key_results) || [];
    return krs.find((kr) => kr && kr.id === krId) || null;
  }

  // Repaints every mounted badge/summary in place (poll tick, run action).
  function paintAutopilot() {
    const active = document.activeElement;
    const hosts = document.querySelectorAll("[data-kr-autopilot-host]");
    Array.prototype.forEach.call(hosts, (host) => {
      const id = host.getAttribute("data-kr-autopilot-host");
      const kr = findKeyResult(id);
      if (!kr || (active && host.contains(active))) return;
      host.innerHTML = krAutopilotBody(kr);
    });
    const summaries = document.querySelectorAll("[data-autopilot-summary]");
    Array.prototype.forEach.call(summaries, (node) => {
      const id = node.getAttribute("data-autopilot-summary");
      const html = renderObjectiveSummary(id);
      if (html) node.outerHTML = html;
    });
  }

  Object.assign(app, {
    autopilotIcon: iconSvg,
    renderKrAutopilot: renderKrAutopilot,
    renderRunAutopilot: renderRunAutopilot,
    renderObjectiveSummary: renderObjectiveSummary,
    renderAutopilotLegend: legendHtml,
    paintAutopilot: paintAutopilot,
    paintAutopilotLegend: paintLegend,
  });
})(window.__gbGoals = window.__gbGoals || {});
