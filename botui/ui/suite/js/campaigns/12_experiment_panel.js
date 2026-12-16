"use strict";

/* #4100 — panel markup and painters for the Campaign Studio A/B + holdout
   section. Split from 11_experiment_ui.js to keep every module under the
   450-line budget; the controller owns the state and this file only renders
   it. Nothing here sends, publishes or calls a model. */

window.CampStudio = window.CampStudio || {};

(function () {
  var ui = window.CampStudio.experimentUi;
  if (!ui) return;
  var helpers = ui.helpers || {};
  var t = helpers.t;
  var escapeHtml = helpers.escapeHtml;
  var percent = helpers.percent;
  var intervalText = helpers.intervalText;
  var GROUPS = helpers.groups || [];

  ui.buildPanel = function () {
    var panel = document.createElement("section");
    panel.className = "studio-experiment";
    panel.id = "campaign-experiment";
    panel.setAttribute("aria-labelledby", "campaign-experiment-title");
    panel.innerHTML =
      '<div class="studio-experiment-head"><div>' +
        '<h3 class="studio-experiment-title" id="campaign-experiment-title">' +
          escapeHtml(t("campaigns-experiment-title", "A/B split with holdout")) + "</h3>" +
        '<p class="studio-experiment-hint" id="campaign-experiment-hint">' +
          escapeHtml(t("campaigns-experiment-hint",
            "Group membership comes from the frozen eligible list and a versioned order, so refreshing the same list keeps every contact in place.")) +
        "</p></div>" +
        '<label class="studio-check"><input type="checkbox" id="campaign-experiment-enabled"> ' +
          "<span>" + escapeHtml(t("campaigns-experiment-enable", "Plan a controlled A/B split")) + "</span></label>" +
      "</div>" +
      '<fieldset class="studio-experiment-fields" id="campaign-experiment-fields" disabled>' +
        '<legend class="studio-experiment-legend">' +
          escapeHtml(t("campaigns-experiment-allocation", "Allocation (%)")) + "</legend>" +
        '<label class="studio-experiment-field"><span>' +
          escapeHtml(t("campaigns-experiment-weight-a", "Variant A")) + "</span>" +
          '<input type="number" id="campaign-experiment-weight-a" min="1" max="98" step="1" value="45" inputmode="numeric"></label>' +
        '<label class="studio-experiment-field"><span>' +
          escapeHtml(t("campaigns-experiment-weight-b", "Variant B")) + "</span>" +
          '<input type="number" id="campaign-experiment-weight-b" min="1" max="98" step="1" value="45" inputmode="numeric"></label>' +
        '<label class="studio-experiment-field"><span>' +
          escapeHtml(t("campaigns-experiment-weight-holdout", "No contact (holdout)")) + "</span>" +
          '<input type="number" id="campaign-experiment-weight-holdout" min="1" max="98" step="1" value="10" inputmode="numeric"></label>' +
        '<label class="studio-experiment-field studio-experiment-field-wide"><span>' +
          escapeHtml(t("campaigns-experiment-variant-b-subject", "Variant B subject")) + "</span>" +
          '<input type="text" id="campaign-experiment-subject-b" autocomplete="off"></label>' +
        '<label class="studio-experiment-field studio-experiment-field-wide"><span>' +
          escapeHtml(t("campaigns-experiment-variant-b-body", "Variant B message body")) + "</span>" +
          '<textarea id="campaign-experiment-body-b" rows="3"></textarea></label>' +
        '<label class="studio-experiment-field"><span>' +
          escapeHtml(t("campaigns-experiment-metric", "Conversion event")) + "</span>" +
          '<input type="text" id="campaign-experiment-metric" autocomplete="off" value="external-conversion"></label>' +
        '<label class="studio-experiment-field"><span>' +
          escapeHtml(t("campaigns-experiment-window", "Conversion window (hours)")) + "</span>" +
          '<input type="number" id="campaign-experiment-window" min="1" max="720" step="1" value="72" inputmode="numeric"></label>' +
        '<div class="studio-experiment-actions">' +
          '<button type="button" class="btn-secondary" id="campaign-experiment-refresh">' +
            escapeHtml(t("campaigns-experiment-refresh", "Refresh preview")) + "</button></div>" +
      "</fieldset>" +
      '<p class="studio-experiment-version" id="campaign-experiment-version"></p>' +
      '<p class="studio-experiment-metric" id="campaign-experiment-metric-line"></p>' +
      '<p class="studio-experiment-status" id="campaign-experiment-status" role="status" aria-live="polite" aria-atomic="true"></p>' +
      '<p class="studio-experiment-stale" id="campaign-experiment-stale" role="alert" hidden></p>' +
      '<div class="studio-table-wrap studio-experiment-table-wrap"><table class="studio-experiment-table">' +
        '<caption id="campaign-experiment-caption">' +
          escapeHtml(t("campaigns-experiment-table-caption", "Planned split of the frozen eligible set")) + "</caption>" +
        "<thead><tr>" +
          '<th scope="col">' + escapeHtml(t("campaigns-experiment-col-group", "Group")) + "</th>" +
          '<th scope="col">' + escapeHtml(t("campaigns-experiment-col-assigned", "Assigned")) + "</th>" +
          '<th scope="col">' + escapeHtml(t("campaigns-experiment-col-share", "Share")) + "</th>" +
        "</tr></thead>" +
        '<tbody id="campaign-experiment-groups"></tbody></table></div>' +
      '<h4 class="studio-experiment-subtitle" id="campaign-experiment-outcomes-title">' +
        escapeHtml(t("campaigns-experiment-outcomes-title", "Outcomes")) + "</h4>" +
      '<p class="studio-experiment-empty" id="campaign-experiment-outcomes-empty">' +
        escapeHtml(t("campaigns-experiment-outcomes-empty",
          "No outcomes yet. The comparison appears after the observation window closes.")) + "</p>" +
      '<div class="studio-table-wrap studio-experiment-table-wrap"><table class="studio-experiment-table" ' +
        'id="campaign-experiment-outcomes-table" aria-labelledby="campaign-experiment-outcomes-title">' +
        '<caption>' + escapeHtml(t("campaigns-experiment-outcomes-caption",
          "Conversions by group, with assigned contacts as the denominator")) + "</caption>" +
        "<thead><tr>" +
          '<th scope="col">' + escapeHtml(t("campaigns-experiment-col-group", "Group")) + "</th>" +
          '<th scope="col">' + escapeHtml(t("campaigns-experiment-col-assigned", "Assigned")) + "</th>" +
          '<th scope="col">' + escapeHtml(t("campaigns-experiment-col-sent", "Sent")) + "</th>" +
          '<th scope="col">' + escapeHtml(t("campaigns-experiment-col-conversions", "Conversions")) + "</th>" +
          '<th scope="col">' + escapeHtml(t("campaigns-experiment-col-rate", "Conversion rate")) + "</th>" +
          '<th scope="col">' + escapeHtml(t("campaigns-experiment-col-interval", "95% interval")) + "</th>" +
          '<th scope="col">' + escapeHtml(t("campaigns-experiment-col-opens", "Opens")) + "</th>" +
        "</tr></thead>" +
        '<tbody id="campaign-experiment-outcomes"></tbody></table></div>' +
      '<p class="studio-experiment-verdict" id="campaign-experiment-verdict" role="status" aria-live="polite" aria-atomic="true"></p>';
    return panel;
  };

  ui.render = function () {
    if (!document.getElementById("campaign-experiment") || !window.CampStudio.experiment) return;
    var enabled = document.getElementById("campaign-experiment-enabled");
    if (enabled) enabled.checked = !!this.enabled;
    var fields = document.getElementById("campaign-experiment-fields");
    if (fields) fields.disabled = !this.enabled;
    this.renderInputs();
    this.renderVersion();
    this.renderStatus();
    this.renderStale();
    this.renderGroups();
    this.renderOutcomes();
  };

  ui.renderInputs = function () {
    var values = {
      "campaign-experiment-weight-a": this.weights.a,
      "campaign-experiment-weight-b": this.weights.b,
      "campaign-experiment-weight-holdout": this.weights.holdout,
      "campaign-experiment-subject-b": this.variantB.subject,
      "campaign-experiment-body-b": this.variantB.body,
      "campaign-experiment-metric": this.metric.event,
      "campaign-experiment-window": this.metric.windowHours
    };
    Object.keys(values).forEach(function (id) {
      var input = document.getElementById(id);
      if (!input) return;
      if (String(input.value) !== String(values[id])) input.value = values[id];
    });
  };

  ui.renderVersion = function () {
    var node = document.getElementById("campaign-experiment-version");
    var metricNode = document.getElementById("campaign-experiment-metric-line");
    var version = this.plan ? this.plan.version : this.currentVersion();
    if (node) {
      node.textContent = t("campaigns-experiment-version", "Plan {version} · {a}/{b}/{holdout} split",
        { version: version, a: this.weights.a, b: this.weights.b, holdout: this.weights.holdout });
    }
    if (metricNode) {
      metricNode.textContent = t("campaigns-experiment-metric-definition",
        "Conversion: {event} within {hours} h of the first send.",
        { event: this.metric.event, hours: this.metric.windowHours });
    }
  };

  ui.renderStatus = function () {
    var node = document.getElementById("campaign-experiment-status");
    if (!node) return;
    var messages = {
      off: t("campaigns-experiment-status-off", "Turn the split on to plan groups. Nothing is sent from this panel."),
      idle: t("campaigns-experiment-status-idle", "Pick a saved list to freeze the eligible set."),
      "needs-list": t("campaigns-experiment-status-idle", "Pick a saved list to freeze the eligible set."),
      loading: t("campaigns-experiment-status-loading", "Freezing the eligible set…"),
      weights: t("campaigns-experiment-status-weights", "Weights must add up to 100 with all three groups above zero."),
      denied: t("campaigns-experiment-status-denied", "Not authorized to read this list. The split stays blocked."),
      unavailable: t("campaigns-experiment-status-unavailable", "List membership is unavailable. The split stays blocked."),
      stale: t("campaigns-experiment-status-stale", "A variant, weight or metric changed. Refresh the preview to re-allocate."),
      ready: ""
    };
    var state = this.planState;
    var message = messages[state] === undefined ? "" : messages[state];
    if (state === "ready" && this.plan) {
      message = t("campaigns-experiment-status-ready",
        "{eligible} eligible contacts split into A, B and the holdout; {excluded} excluded by consent.",
        { eligible: this.plan.eligible, excluded: this.plan.excluded });
    }
    node.textContent = message;
    node.classList.toggle("is-error", state === "denied" || state === "unavailable" || state === "weights");
  };

  ui.renderStale = function () {
    var node = document.getElementById("campaign-experiment-stale");
    if (!node) return;
    var messages = [];
    if (this.plan && this.reviewedVersion && this.plan.version !== this.reviewedVersion) {
      messages.push(t("campaigns-experiment-stale",
        "This plan changed since the reviewed version {version}. Refresh and review it again before publishing.",
        { version: this.reviewedVersion }));
    }
    if (this.plan && this.reviewedRoster && this.plan.roster_hash !== this.reviewedRoster) {
      messages.push(t("campaigns-experiment-roster-drift",
        "The eligible set moved since the reviewed plan. A launched plan keeps its frozen membership; review this new revision."));
    }
    if (this.recheck && !this.recheck.ok) {
      messages.push(t("campaigns-experiment-status-drift",
        "The frozen list has {frozen} eligible contacts but the live preview has {preview}. Refresh the list before allocating.",
        { frozen: this.recheck.frozen, preview: this.recheck.preview }));
    }
    node.textContent = messages.join(" ");
    node.hidden = messages.length === 0;
  };

  ui.renderGroups = function () {
    var body = document.getElementById("campaign-experiment-groups");
    if (!body) return;
    var plan = this.plan;
    var eligible = plan ? plan.eligible : 0;
    body.innerHTML = GROUPS.map(function (group) {
      var count = plan ? plan.counts[group.key] || 0 : 0;
      var share = eligible ? (count / eligible) * 100 : 0;
      return '<tr data-group="' + escapeHtml(group.key) + '">' +
        '<th scope="row">' + escapeHtml(t(group.keyName, group.fallback)) + "</th>" +
        "<td>" + (plan ? count : "—") + "</td>" +
        "<td>" + (plan ? share.toFixed(1) + "%" : "—") + "</td></tr>";
    }).join("");
  };

  ui.renderOutcomes = function () {
    var body = document.getElementById("campaign-experiment-outcomes");
    var empty = document.getElementById("campaign-experiment-outcomes-empty");
    var table = document.getElementById("campaign-experiment-outcomes-table");
    var verdict = document.getElementById("campaign-experiment-verdict");
    if (!body) return;
    var comparison = this.comparison;
    if (!comparison && this.plan && this.outcomes) {
      comparison = window.CampStudio.experiment.compare(this.plan, this.outcomes);
      this.comparison = comparison;
    }
    if (empty) empty.hidden = !!(comparison && comparison.present);
    if (table) table.hidden = !(comparison && comparison.present);
    if (!comparison || !comparison.present) {
      body.innerHTML = "";
      if (verdict) verdict.textContent = "";
      return;
    }
    body.innerHTML = comparison.rows.map(function (row) {
      var opensCell = row.opens_measurable
        ? (row.opens === null ? "—" : String(row.opens))
        : '<span title="' + escapeHtml(t("campaigns-experiment-not-measurable",
          "Not measurable without a send")) + '">—</span>';
      return '<tr data-group="' + escapeHtml(row.key) + '">' +
        '<th scope="row">' + escapeHtml(row.label) + "</th>" +
        "<td>" + row.assigned + "</td>" +
        "<td>" + (row.sent === null ? "—" : row.sent) + "</td>" +
        "<td>" + row.conversions + "</td>" +
        "<td>" + percent(row.rate) + "</td>" +
        "<td>" + intervalText(row.interval) + "</td>" +
        "<td>" + opensCell + "</td></tr>";
    }).join("");
    if (verdict) {
      verdict.textContent = comparison.message +
        (comparison.lift && comparison.lift.message && comparison.code !== "no-incremental-lift"
          ? " " + comparison.lift.message : "");
    }
  };
})();
