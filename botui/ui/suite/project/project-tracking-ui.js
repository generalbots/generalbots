"use strict";

/*
 * #4278 / #4279 / #4281 — baseline, status date, variance, earned value,
 * handover report and standard engineering view presets for the Project app.
 */
(function (window, document) {
  "use strict";

  function t(key, fallback, params) {
    var text = window.gbT ? window.gbT(key, fallback, params) : fallback;
    if (params && typeof params === "object" && typeof text === "string") {
      Object.keys(params).forEach(function (name) {
        text = text.split("{" + name + "}").join(String(params[name]));
      });
    }
    return text;
  }
  function csrfToken() {
    try {
      var match = String(document.cookie || "").match(/(?:^|;\s*)csrf_token=([^;]+)/);
      return match ? decodeURIComponent(match[1]) : "";
    } catch (error) {
      return "";
    }
  }
  function esc(value) {
    return String(value == null ? "" : value)
      .replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;").replace(/'/g, "&#39;");
  }
  function project() { return window.currentProjectData || null; }
  function projectId() { return window.currentProjectId || null; }
  function loaded() { return typeof window.projectIsLoaded === "function" && window.projectIsLoaded(); }

  function statusMessage(message, tone) {
    var node = document.getElementById("project-tracking-status");
    if (!node) return;
    node.textContent = message || "";
    node.setAttribute("data-tone", tone || "info");
  }

  function apiJson(url, method, body) {
    var headers = { "Content-Type": "application/json" };
    var csrf = csrfToken();
    if (csrf) headers["X-CSRF-Token"] = csrf;
    return fetch(url, {
      method: method,
      headers: headers,
      credentials: "same-origin",
      body: body == null ? undefined : JSON.stringify(body)
    }).then(function (response) {
      return response.text().then(function (text) {
        var data = null;
        try { data = text ? JSON.parse(text) : null; } catch (error) { data = null; }
        return { ok: response.ok, status: response.status, data: data };
      });
    });
  }

  function issueText(data, fallback) {
    if (data && Array.isArray(data.issues) && data.issues.length) {
      return data.issues.map(function (issue) { return issue.message || issue.field; }).join("; ");
    }
    return (data && (data.error || data.message)) || fallback;
  }

  function selectedSlot() {
    var select = document.getElementById("project-baseline-slot");
    var value = select ? Number(select.value) : 0;
    return isFinite(value) ? Math.max(0, Math.min(10, value)) : 0;
  }

  function slotLabel(slotNumber) {
    return slotNumber === 0 ? "Baseline" : "Baseline" + slotNumber;
  }

  function fillControls() {
    var current = project();
    if (!current) return;
    var dateInput = document.getElementById("project-status-date-input");
    if (dateInput) dateInput.value = current.status_date || "";
    var slotSelect = document.getElementById("project-baseline-slot");
    if (slotSelect && !slotSelect.options.length) {
      for (var i = 0; i <= 10; i += 1) {
        var option = document.createElement("option");
        option.value = String(i);
        option.textContent = slotLabel(i);
        slotSelect.appendChild(option);
      }
    }
    if (slotSelect) {
      Array.prototype.forEach.call(slotSelect.options, function (option) {
        var number = Number(option.value);
        var slot = (current.baselines || []).find(function (value) { return Number(value.slot) === number; });
        var latest = slot && slot.revisions && slot.revisions.length
          ? slot.revisions.slice().sort(function (a, b) { return (b.revision || 0) - (a.revision || 0); })[0]
          : null;
        option.textContent = slotLabel(number) + (latest ? " · r" + latest.revision : " · " + t("project-baseline-empty", "empty"));
      });
    }
  }

  function refresh() {
    if (!loaded()) return;
    fillControls();
    if (window.currentView === "variance") renderVariance();
    if (window.currentView === "earned-value") renderEarnedValue();
  }

  function renderVariance() {
    var container = document.getElementById("variance-container");
    if (!container) return;
    if (!projectId()) {
      container.innerHTML = '<div class="empty-state-inline" role="status">' + esc(t("project-select-project-first", "Select a project first")) + "</div>";
      return;
    }
    var slot = selectedSlot();
    container.innerHTML = '<div class="empty-state-inline" role="status">' + esc(t("project-loading-variance", "Loading variance…")) + "</div>";
    apiJson("/api/projects/" + encodeURIComponent(projectId()) + "/variance?slot=" + slot, "GET").then(function (result) {
      if (!result.ok || !result.data || !result.data.variance) {
        container.innerHTML = '<div class="empty-state-inline" role="status">' + esc(issueText(result.data, t("project-variance-unavailable", "Approve a baseline before comparing variance."))) + "</div>";
        return;
      }
      var report = result.data.variance;
      var rowsHtml = "";
      (report.rows || []).forEach(function (row) {
        rowsHtml += '<tr data-task-id="' + esc(row.task_id) + '">' +
          "<td>" + esc(row.wbs) + "</td><td>" + esc(row.name) + "</td>" +
          "<td>" + esc(row.baseline_start) + "</td><td>" + esc(row.baseline_finish) + "</td>" +
          "<td>" + esc(row.current_start) + "</td><td>" + esc(row.current_finish) + "</td>" +
          '<td class="' + (row.finish_working_days_delta > 0 ? "variance-late" : row.finish_working_days_delta < 0 ? "variance-early" : "") + '">' + (row.finish_working_days_delta > 0 ? "+" : "") + row.finish_working_days_delta + "d</td>" +
          "<td>" + (row.work_hours_delta > 0 ? "+" : "") + Number(row.work_hours_delta).toFixed(2) + "h</td>" +
          "<td>" + (row.cost_delta > 0 ? "+" : "") + Number(row.cost_delta).toFixed(2) + "</td>" +
          "<td>" + esc(row.accountable_owner) + "</td></tr>";
      });
      var overdue = (report.overdue_milestones || []).map(function (row) {
        return "<li>" + esc(row.name) + " — " + esc(row.current_finish) + " — " + esc(row.accountable_owner) + "</li>";
      }).join("");
      var comparison = window.ProjectTrackingActuals && typeof window.ProjectTrackingActuals.revisionComparison === "function"
        ? window.ProjectTrackingActuals.revisionComparison(result.data.latest, result.data.previous)
        : "";
      container.innerHTML =
        '<section class="project-report" role="region" aria-label="' + esc(t("project-view-variance", "Variance")) + '">' +
        '<header class="project-report-head"><h2>' + esc(t("project-tracking-variance-title", "Tracking variance")) + "</h2>" +
        '<p class="project-report-meta">' + esc(t("project-baseline-summary", "Approved baseline {slot} ({name}) revision {revision} · approved by {approver} · status date {status}", {
          slot: report.baseline_slot_name, name: report.baseline_name, revision: report.baseline_revision,
          approver: report.baseline_approved_by, status: report.status_date || t("project-no-date", "No date")
        })) + "</p>" +
        '<p class="project-report-meta">' + esc(t("project-original-task-count", "Original task count (baseline): {count}", { count: report.original_task_count })) +
        " · " + esc(t("project-current-task-count", "Current task count: {count}", { count: report.current_task_count })) +
        " · " + esc(report.currency) + "</p></header>" +
        '<div class="project-report-cards">' +
        '<div class="project-report-card"><span>' + esc(t("project-total-finish-variance", "Finish variance")) + "</span><strong>" + (report.total_finish_working_days_delta > 0 ? "+" : "") + report.total_finish_working_days_delta + " " + esc(t("project-working-days", "working days")) + "</strong></div>" +
        '<div class="project-report-card"><span>' + esc(t("project-total-work-variance", "Work variance")) + "</span><strong>" + (report.total_work_hours_delta > 0 ? "+" : "") + Number(report.total_work_hours_delta).toFixed(2) + " h</strong></div>" +
        '<div class="project-report-card"><span>' + esc(t("project-total-baseline-work", "Baseline work")) + "</span><strong>" + Number(report.total_baseline_work_hours || 0).toFixed(2) + " h</strong></div>" +
        '<div class="project-report-card"><span>' + esc(t("project-total-forecast-work", "Forecast work")) + "</span><strong>" + Number(report.total_forecast_work_hours || 0).toFixed(2) + " h</strong></div>" +
        '<div class="project-report-card"><span>' + esc(t("project-total-cost-variance", "Cost variance")) + "</span><strong>" + (report.total_cost_delta > 0 ? "+" : "") + Number(report.total_cost_delta).toFixed(2) + "</strong></div>" +
        "</div>" +
        (overdue ? '<section class="project-overdue-milestones"><h3>' + esc(t("project-overdue-milestones", "Overdue milestones")) + "</h3><ul>" + overdue + "</ul></section>" : "") +
        '<div class="project-report-table-wrap"><table class="task-list-table project-variance-table"><thead><tr>' +
        "<th>" + esc(t("project-col-wbs", "WBS")) + "</th><th>" + esc(t("project-col-task-name", "Task Name")) + "</th>" +
        "<th>" + esc(t("project-baseline-start", "Baseline start")) + "</th><th>" + esc(t("project-baseline-finish", "Baseline finish")) + "</th>" +
        "<th>" + esc(t("project-col-start", "Start")) + "</th><th>" + esc(t("project-col-finish", "Finish")) + "</th>" +
        "<th>" + esc(t("project-working-day-delta", "Working-day delta")) + "</th><th>" + esc(t("project-work-delta", "Work delta")) + "</th>" +
        "<th>" + esc(t("project-cost-delta", "Cost delta")) + "</th><th>" + esc(t("project-accountable-owner", "Accountable owner")) + "</th>" +
        "</tr></thead><tbody>" + rowsHtml + "</tbody></table></div>" +
        '<p class="project-report-reason">' + esc(t("project-variance-reason", "Approval reason: {reason}", { reason: report.baseline_reason })) + "</p>" +
        comparison +
        "</section>";
    });
  }

  function metricValue(metric) {
    if (!metric) return "—";
    if (metric.value == null) return t("project-metric-undefined", "Undefined") + " — " + (metric.reason || "");
    return Number(metric.value).toFixed(4).replace(/\.?0+$/, "");
  }

  function cumulativeChart(periods, currency) {
    if (!periods || !periods.length) return "";
    var width = 640;
    var height = 180;
    var pad = 28;
    var max = 1;
    periods.forEach(function (point) {
      max = Math.max(max, Number(point.planned_cost || 0), Number(point.earned_cost || 0), Number(point.actual_cost || 0));
    });
    var step = periods.length > 1 ? (width - pad * 2) / (periods.length - 1) : 0;
    function line(key) {
      return periods.map(function (point, index) {
        var x = pad + index * step;
        var y = height - pad - (Number(point[key] || 0) / max) * (height - pad * 2);
        return (index === 0 ? "M" : "L") + x.toFixed(1) + " " + y.toFixed(1);
      }).join(" ");
    }
    var label = t("project-evc-chart-label", "Cumulative planned and actual cost by reporting period ({currency})", { currency: currency || "" });
    return '<figure class="project-evc-chart"><svg viewBox="0 0 ' + width + " " + height + '" role="img" aria-label="' + esc(label) + '">' +
      '<line x1="' + pad + '" y1="' + (height - pad) + '" x2="' + (width - pad) + '" y2="' + (height - pad) + '" class="evc-axis"></line>' +
      '<path d="' + line("planned_cost") + '" class="evc-planned"></path>' +
      '<path d="' + line("earned_cost") + '" class="evc-earned"></path>' +
      '<path d="' + line("actual_cost") + '" class="evc-actual"></path>' +
      "</svg><figcaption>" + esc(label) + " · " + esc(t("project-evc-legend", "Planned value / earned value / actual cost")) + "</figcaption></figure>";
  }

  function earnedValueStatus(message, tone) {
    var node = document.getElementById("project-evc-status");
    if (!node) return;
    node.textContent = message || "";
    node.setAttribute("data-tone", tone || "info");
  }

  function selectedPerformanceMeasures() {
    var out = [];
    var inputs = document.querySelectorAll('input[name="project-evc-measure"]:checked');
    Array.prototype.forEach.call(inputs, function (input) {
      if (input.value && out.indexOf(input.value) < 0) out.push(input.value);
    });
    return out;
  }

  function exportEarnedValueSnapshot() {
    if (!projectId()) return;
    var slot = selectedSlot();
    earnedValueStatus(t("project-evc-exporting", "Exporting reporting snapshot…"), "info");
    fetch("/api/projects/" + encodeURIComponent(projectId()) + "/earned-value/snapshot?slot=" + slot + "&method=constant_cpi", { credentials: "same-origin" })
      .then(function (response) {
        if (!response.ok) return response.text().then(function (text) { throw new Error(text || ("HTTP " + response.status)); });
        return response.json();
      })
      .then(function (snapshot) {
        var blob = new Blob([JSON.stringify(snapshot, null, 2)], { type: "application/json" });
        var name = ((project() && project().name) || "project").replace(/[^a-z0-9-_]+/gi, "-");
        var url = URL.createObjectURL(blob);
        var a = document.createElement("a");
        a.href = url;
        a.download = name + "-earned-value-snapshot.json";
        document.body.appendChild(a);
        a.click();
        a.remove();
        URL.revokeObjectURL(url);
        earnedValueStatus(t("project-evc-exported", "Reporting snapshot exported."), "success");
      })
      .catch(function (error) {
        earnedValueStatus(t("project-evc-export-failed", "Could not export the reporting snapshot: {error}", { error: error.message || String(error) }), "error");
      });
  }

  function publishSelectedMeasures(report) {
    if (!projectId()) return;
    var measures = selectedPerformanceMeasures();
    if (!measures.length) {
      earnedValueStatus(t("project-evc-select-measure", "Select at least one performance measure."), "error");
      return;
    }
    var keyInput = document.getElementById("project-evc-goal-key-result");
    var keyResult = keyInput && keyInput.value.trim() ? keyInput.value.trim() : null;
    earnedValueStatus(t("project-evc-publishing", "Publishing selected measures…"), "info");
    apiJson("/api/projects/" + encodeURIComponent(projectId()) + "/earned-value/publish", "POST", {
      slot: selectedSlot(),
      method: (report && report.method) || "constant_cpi",
      measures: measures,
      goal_key_result_id: keyResult,
      base_revision: project() && project().revision != null ? Number(project().revision) : undefined
    }).then(function (result) {
      if (!result.ok || !result.data) {
        var conflict = result.status === 409 ||
          (result.data && result.data.code === "revision_conflict");
        var publishMessage = conflict && typeof window.projectConflictMessage === "function"
          ? window.projectConflictMessage(result.data)
          : issueText(result.data, t("project-evc-publish-failed", "Could not publish measures."));
        earnedValueStatus(publishMessage, "error");
        return;
      }
      if (window.currentProjectData && result.data.project) window.currentProjectData = result.data.project;
      var published = result.data.published || [];
      var first = published[0] || {};
      earnedValueStatus(t("project-evc-published", "Published {count} measure(s) at project revision {revision}, reporting date {date}.", {
        count: published.length,
        revision: first.project_revision != null ? first.project_revision : "—",
        date: first.reporting_date || t("project-no-date", "No date")
      }), "success");
      loadReportingPublications();
    });
  }

  function loadReportingPublications() {
    var node = document.getElementById("project-evc-publications");
    if (!node || !projectId()) return;
    apiJson("/api/projects/" + encodeURIComponent(projectId()) + "/earned-value/publications", "GET").then(function (result) {
      if (!result.ok || !Array.isArray(result.data) || !result.data.length) {
        node.innerHTML = "<p>" + esc(t("project-evc-no-publications", "No measures have been published to Goals yet.")) + "</p>";
        return;
      }
      var rows = result.data.map(function (entry) {
        return "<tr><td>" + esc(entry.measure) + "</td><td>" + esc(metricValue({ value: entry.value })) + "</td><td>" + esc(entry.unit || "") +
          "</td><td>" + esc(entry.project_revision) + "</td><td>" + esc(entry.reporting_date) +
          "</td><td>" + esc(entry.baseline_revision != null ? "r" + entry.baseline_revision : "—") + "</td></tr>";
      }).join("");
      node.innerHTML = '<div class="project-report-table-wrap"><table class="task-list-table"><thead><tr>' +
        "<th>" + esc(t("project-evc-published-measure", "Measure")) + "</th>" +
        "<th>" + esc(t("project-evc-published-value", "Value")) + "</th>" +
        "<th>" + esc(t("project-evc-published-unit", "Unit")) + "</th>" +
        "<th>" + esc(t("project-evc-published-revision", "Project revision")) + "</th>" +
        "<th>" + esc(t("project-evc-published-date", "Reporting date")) + "</th>" +
        "<th>" + esc(t("project-evc-published-baseline", "Baseline revision")) + "</th>" +
        "</tr></thead><tbody>" + rows + "</tbody></table></div>";
    });
  }

  function renderEarnedValue() {
    var container = document.getElementById("earned-value-container");
    if (!container) return;
    if (!projectId()) {
      container.innerHTML = '<div class="empty-state-inline" role="status">' + esc(t("project-select-project-first", "Select a project first")) + "</div>";
      return;
    }
    var slot = selectedSlot();
    container.innerHTML = '<div class="empty-state-inline" role="status">' + esc(t("project-loading-earned-value", "Loading earned value…")) + "</div>";
    apiJson("/api/projects/" + encodeURIComponent(projectId()) + "/earned-value?slot=" + slot + "&method=constant_cpi", "GET").then(function (result) {
      if (!result.ok || !result.data) {
        container.innerHTML = '<div class="empty-state-inline" role="status">' + esc(issueText(result.data, t("project-earned-value-unavailable", "Earned value is unavailable for this project."))) + "</div>";
        return;
      }
      var report = result.data;
      var totals = report.totals || {};
      var warnings = (report.warnings || []).map(function (warning) { return "<li>" + esc(warning) + "</li>"; }).join("");
      var completeness = (report.source_completeness || []).map(function (line) { return "<li>" + esc(line) + "</li>"; }).join("");
      var cards = [
        ["BAC", totals.budget_at_completion, "project-evc-bac", "Budget at completion"],
        ["PV", totals.planned_value, "project-evc-pv", "Planned value"],
        ["EV", totals.earned_value, "project-evc-ev", "Earned value"],
        ["AC", totals.actual_cost, "project-evc-ac", "Actual cost"],
        ["SV", totals.schedule_variance, "project-evc-sv", "Schedule variance (cost units)"],
        ["CV", totals.cost_variance, "project-evc-cv", "Cost variance"],
        ["SPI", totals.spi, "project-evc-spi", "Schedule performance index"],
        ["CPI", totals.cpi, "project-evc-cpi", "Cost performance index"],
        ["EAC", totals.eac, "project-evc-eac", "Estimate at completion (constant CPI)"],
        ["ETC", totals.etc, "project-evc-etc", "Estimate to complete"],
        ["VAC", totals.vac, "project-evc-vac", "Variance at completion"]
      ].map(function (item) {
        var key = item[2], fallback = item[3];
        var value = item[0] === "SPI" || item[0] === "CPI" || item[0] === "EAC" || item[0] === "ETC" || item[0] === "VAC"
          ? metricValue(item[1])
          : (item[1] == null ? "—" : Number(item[1]).toFixed(2));
        return '<div class="project-report-card"><span>' + esc(item[0]) + " · " + esc(t(key, fallback)) + "</span><strong>" + esc(value) + "</strong></div>";
      }).join("");
      var measureKeys = [
        ["bac", "project-evc-bac", "Budget at completion"],
        ["pv", "project-evc-pv", "Planned value"],
        ["ev", "project-evc-ev", "Earned value"],
        ["ac", "project-evc-ac", "Actual cost"],
        ["sv", "project-evc-sv", "Schedule variance (cost units)"],
        ["cv", "project-evc-cv", "Cost variance"],
        ["spi", "project-evc-spi", "Schedule performance index"],
        ["cpi", "project-evc-cpi", "Cost performance index"],
        ["eac", "project-evc-eac", "Estimate at completion (constant CPI)"],
        ["etc", "project-evc-etc", "Estimate to complete"],
        ["vac", "project-evc-vac", "Variance at completion"]
      ];
      var measureBoxes = measureKeys.map(function (item) {
        return '<label class="project-evc-measure"><input type="checkbox" name="project-evc-measure" value="' + item[0] + '"' + (item[0] === "cpi" ? " checked" : "") + " /><span>" + esc(item[0].toUpperCase()) + " · " + esc(t(item[1], item[2])) + "</span></label>";
      }).join("");
      var packageRows = (report.packages || []).map(function (pkg) {
        return "<tr><td>" + esc(pkg.wbs_prefix) + "</td><td>" + esc(pkg.name) + "</td><td>" + pkg.leaf_count + "</td><td>" + Number(pkg.budget_at_completion).toFixed(2) + "</td><td>" + Number(pkg.planned_value).toFixed(2) + "</td><td>" + Number(pkg.earned_value).toFixed(2) + "</td><td>" + Number(pkg.actual_cost).toFixed(2) + "</td><td>" + esc(metricValue(pkg.spi)) + "</td><td>" + esc(metricValue(pkg.cpi)) + "</td></tr>";
      }).join("");
      var detailRows = (report.rows || []).map(function (row) {
        var resources = (row.cost_details || []).map(function (detail) {
          return detail.resource_name + " (" + Number(detail.work_hours).toFixed(2) + "h planned, " + Number(detail.actual_work_hours || 0).toFixed(2) + "h actual @ " + (detail.standard_rate != null ? detail.standard_rate : "—") + " / OT " + (detail.overtime_rate != null ? detail.overtime_rate : "—") + ", " + (detail.cost_source || "") + ")";
        }).join("; ");
        var missing = (row.missing_inputs || []).join(", ");
        var intervals = (row.work_intervals || []).map(function (entry) {
          return entry.date + ": " + Number(entry.planned_work_hours || 0).toFixed(2) + "h planned / " + Number(entry.actual_work_hours || 0).toFixed(2) + "h actual / " + Number(entry.planned_cost || 0).toFixed(2) + " / " + Number(entry.earned_cost || 0).toFixed(2) + " / " + Number(entry.actual_cost || 0).toFixed(2);
        }).join("; ");
        return "<tr><td>" + esc(row.wbs) + "</td><td>" + esc(row.name) + "</td><td>" + Number(row.percent_complete || 0) + "% / " + Number(row.physical_percent_complete).toFixed(1) + "%</td><td>" + Number(row.budget_at_completion).toFixed(2) + "</td><td>" + Number(row.planned_value).toFixed(2) + "</td><td>" + Number(row.earned_value).toFixed(2) + "</td><td>" + Number(row.actual_cost).toFixed(2) + "</td><td>" + Number(row.actual_work_hours).toFixed(2) + "h (" + Number(row.overtime_hours || 0).toFixed(2) + "h OT)</td><td>" + Number(row.fixed_cost_accrual || 0).toFixed(2) + "</td><td>" + esc(resources || "—") + "</td><td><details><summary>" + esc(t("project-evc-work-intervals", "Work intervals")) + " (" + (row.work_intervals || []).length + ")</summary><span>" + esc(intervals || "—") + "</span></details></td><td>" + esc(missing || "—") + "</td></tr>";
      }).join("");
      container.innerHTML =
        '<section class="project-report" role="region" aria-label="' + esc(t("project-view-earned-value", "Earned Value")) + '">' +
        '<header class="project-report-head"><h2>' + esc(t("project-earned-value-title", "Earned value report")) + "</h2>" +
        '<p class="project-report-meta">' + esc(t("project-evc-source", "Status date {status} · Approved baseline {slot} r{revision} · Currency {currency} · Method {method}", {
          status: report.status_date || t("project-no-date", "No date"),
          slot: report.baseline_slot_name,
          revision: report.baseline_revision != null ? report.baseline_revision : "—",
          currency: report.currency,
          method: report.method
        })) + "</p>" +
        '<p class="project-report-meta">' + esc(t("project-evc-revision", "Project revision {revision} · Reporting date {date}", {
          revision: report.project_revision != null ? report.project_revision : "—",
          date: report.reporting_date || report.status_date || t("project-no-date", "No date")
        })) + "</p></header>" +
        (report.missing_baseline ? '<p class="project-report-warning" role="alert">' + esc(t("project-evc-missing-baseline", "No approved baseline is available; planned value and baseline-based figures are incomplete.")) + "</p>" : "") +
        '<div class="project-report-cards">' + cards + "</div>" +
        '<div class="project-report-cards">' +
        '<div class="project-report-card"><span>' + esc(t("project-calendar-delay", "Calendar delay")) + "</span><strong>" + (report.calendar_delay_working_days > 0 ? "+" : "") + report.calendar_delay_working_days + " " + esc(t("project-working-days", "working days")) + "</strong></div>" +
        "</div>" +
        cumulativeChart(report.cumulative_by_period, report.currency) +
        '<div class="project-report-two-col"><section><h3>' + esc(t("project-source-completeness", "Source completeness")) + "</h3><ul>" + completeness + "</ul></section>" +
        '<section><h3>' + esc(t("project-report-warnings", "Warnings")) + "</h3>" + (warnings ? "<ul>" + warnings + "</ul>" : "<p>" + esc(t("project-report-no-warnings", "No warnings.")) + "</p>") + "</section></div>" +
        '<div class="project-report-two-col"><section class="project-evc-actions"><h3>' + esc(t("project-evc-measures-label", "Performance measures for Goals")) + "</h3>" +
        '<fieldset class="project-evc-measures">' + measureBoxes + "</fieldset>" +
        '<label class="project-evc-goal-field">' + esc(t("project-evc-goal-key-result", "Goal key result ID")) +
        '<input id="project-evc-goal-key-result" class="form-input" type="text" autocomplete="off" /></label>' +
        '<div class="project-evc-action-buttons"><button type="button" class="btn-secondary" id="project-evc-export-btn">' + esc(t("project-evc-export-snapshot", "Export snapshot")) + "</button>" +
        '<button type="button" class="btn-primary" id="project-evc-publish-btn">' + esc(t("project-evc-publish-goals", "Publish selected to Goals")) + "</button></div>" +
        '<div id="project-evc-status" class="project-tracking-status" role="status" aria-live="polite" aria-atomic="true"></div></section>' +
        '<section><h3>' + esc(t("project-evc-published-title", "Published measures")) + '</h3><div id="project-evc-publications"><p>' + esc(t("project-loading-earned-value", "Loading earned value…")) + "</p></div></section></div>" +
        '<h3>' + esc(t("project-evc-packages-title", "WBS packages (aggregate amounts)")) + "</h3>" +
        '<div class="project-report-table-wrap"><table class="task-list-table"><thead><tr><th>WBS</th><th>' + esc(t("project-package", "Package")) + '</th><th>#</th><th>BAC</th><th>PV</th><th>EV</th><th>AC</th><th>SPI</th><th>CPI</th></tr></thead><tbody>' + packageRows + "</tbody></table></div>" +
        '<h3>' + esc(t("project-evc-detail-title", "Task, resource and accrual drill-down")) + "</h3>" +
        '<div class="project-report-table-wrap"><table class="task-list-table"><thead><tr><th>WBS</th><th>' + esc(t("project-col-task-name", "Task Name")) + "</th><th>% / physical</th><th>BAC</th><th>PV</th><th>EV</th><th>AC</th><th>" + esc(t("project-actual-work", "Actual work")) + "</th><th>" + esc(t("project-fixed-cost-accrual", "Fixed cost accrual")) + "</th><th>" + esc(t("project-resources-and-rates", "Resources / rates")) + "</th><th>" + esc(t("project-evc-work-intervals", "Work intervals")) + "</th><th>" + esc(t("project-evc-missing-inputs", "Missing inputs")) + "</th></tr></thead><tbody>" + detailRows + "</tbody></table></div>" +
        "</section>";
      var exportBtn = document.getElementById("project-evc-export-btn");
      if (exportBtn) exportBtn.addEventListener("click", exportEarnedValueSnapshot);
      var publishBtn = document.getElementById("project-evc-publish-btn");
      if (publishBtn) publishBtn.addEventListener("click", function () { publishSelectedMeasures(report); });
      loadReportingPublications();
    });
  }

  function openBaselineDialog() {
    var modal = document.getElementById("project-modal");
    if (!modal || !projectId()) return;
    var slot = selectedSlot();
    modal.innerHTML = '<div class="modal" style="display:flex"><div class="modal-backdrop" data-close-modal></div>' +
      '<div class="modal-content project-baseline-dialog" role="dialog" aria-modal="true" aria-labelledby="project-baseline-dialog-title">' +
      '<h3 id="project-baseline-dialog-title">' + esc(t("project-save-baseline-title", "Save approved baseline: {slot}", { slot: slotLabel(slot) })) + "</h3>" +
      '<p>' + esc(t("project-save-baseline-hint", "Capturing a baseline records a dated, approved revision. Rescheduling later will not overwrite it.")) + "</p>" +
      '<label>' + esc(t("project-baseline-author", "Author")) + '<input class="form-input" id="project-baseline-author" type="text" /></label>' +
      '<label>' + esc(t("project-baseline-reason", "Reason")) + '<input class="form-input" id="project-baseline-reason" type="text" required /></label>' +
      '<label>' + esc(t("project-baseline-approver", "Approved by")) + '<input class="form-input" id="project-baseline-approver" type="text" required /></label>' +
      '<div class="form-actions"><button type="button" class="btn-secondary" data-close-modal>' + esc(t("action-cancel", "Cancel")) + "</button>" +
      '<button type="button" class="btn-primary" id="project-baseline-confirm">' + esc(t("project-save-baseline-confirm", "Approve and save baseline")) + "</button></div></div></div>";
    modal.querySelectorAll("[data-close-modal]").forEach(function (node) { node.addEventListener("click", function () { modal.innerHTML = ""; }); });
    var confirm = document.getElementById("project-baseline-confirm");
    if (confirm) confirm.addEventListener("click", function () {
      var reason = (document.getElementById("project-baseline-reason") || {}).value || "";
      var approver = (document.getElementById("project-baseline-approver") || {}).value || "";
      var author = (document.getElementById("project-baseline-author") || {}).value || "";
      if (!reason.trim() || !approver.trim()) {
        statusMessage(t("project-baseline-fields-required", "Enter a reason and an approver to save the baseline."), "error");
        return;
      }
      statusMessage(t("project-baseline-saving", "Saving approved baseline…"), "info");
      apiJson("/api/projects/" + encodeURIComponent(projectId()) + "/baselines", "POST", {
        slot: slot,
        reason: reason.trim(),
        author: author.trim() || undefined,
        approved_by: approver.trim(),
        approved: true,
        effective_at: new Date().toISOString(),
        base_revision: project() && project().revision != null ? Number(project().revision) : undefined
      }).then(function (result) {
        if (!result.ok || !result.data) {
          var conflict = result.status === 409 ||
            (result.data && result.data.code === "revision_conflict");
          var baselineMessage = conflict && typeof window.projectConflictMessage === "function"
            ? window.projectConflictMessage(result.data)
            : issueText(result.data, t("project-baseline-save-failed", "Could not save the baseline."));
          statusMessage(baselineMessage, "error");
          return;
        }
        if (window.currentProjectData && result.data.project) window.currentProjectData = result.data.project;
        modal.innerHTML = "";
        fillControls();
        statusMessage(t("project-baseline-saved", "Baseline {slot} revision {revision} saved.", {
          slot: labelOf(result.data.baseline ? result.data.baseline.slot : slot), revision: result.data.revision.revision
        }), "success");
        if (typeof window.renderGantt === "function") window.renderGantt(window.currentTasks || [], window.currentZoom || "week");
        refresh();
      });
    });
  }

  function labelOf(slotNumber) {
    return slotLabel(Number(slotNumber || 0));
  }

  function openRescheduleDialog() {
    var modal = document.getElementById("project-modal");
    if (!modal || !projectId()) return;
    var current = project() || {};
    var defaultDate = current.status_date || "";
    modal.innerHTML = '<div class="modal" style="display:flex"><div class="modal-backdrop" data-close-modal></div>' +
      '<div class="modal-content project-baseline-dialog" role="dialog" aria-modal="true" aria-labelledby="project-reschedule-title">' +
      '<h3 id="project-reschedule-title">' + esc(t("project-reschedule-title", "Move remaining work")) + "</h3>" +
      '<p>' + esc(t("project-reschedule-hint", "Incomplete work moves to the target working day. Actual work and approved baselines are preserved.")) + "</p>" +
      '<label>' + esc(t("project-status-date", "Status date")) + '<input class="form-input" id="project-reschedule-status" type="date" value="' + esc(defaultDate) + '" /></label>' +
      '<label>' + esc(t("project-move-remaining-to", "Move remaining work to")) + '<input class="form-input" id="project-reschedule-target" type="date" /></label>' +
      '<div class="form-actions"><button type="button" class="btn-secondary" data-close-modal>' + esc(t("action-cancel", "Cancel")) + "</button>" +
      '<button type="button" class="btn-primary" id="project-reschedule-confirm">' + esc(t("project-reschedule-confirm", "Move remaining work")) + "</button></div></div></div>";
    modal.querySelectorAll("[data-close-modal]").forEach(function (node) { node.addEventListener("click", function () { modal.innerHTML = ""; }); });
    var confirm = document.getElementById("project-reschedule-confirm");
    if (confirm) confirm.addEventListener("click", function () {
      var statusDate = (document.getElementById("project-reschedule-status") || {}).value || "";
      var target = (document.getElementById("project-reschedule-target") || {}).value || "";
      if (!statusDate) { statusMessage(t("project-status-date-required", "Set a status date first."), "error"); return; }
      statusMessage(t("project-reschedule-saving", "Moving remaining work…"), "info");
      apiJson("/api/projects/" + encodeURIComponent(projectId()) + "/reschedule-remaining", "POST", {
        status_date: statusDate,
        move_remaining_to: target || null,
        base_revision: project() && project().revision != null ? Number(project().revision) : undefined
      }).then(function (result) {
        if (!result.ok || !result.data) {
          var conflict = result.status === 409 ||
            (result.data && result.data.code === "revision_conflict");
          var rescheduleMessage = conflict && typeof window.projectConflictMessage === "function"
            ? window.projectConflictMessage(result.data)
            : issueText(result.data, t("project-reschedule-failed", "Could not move remaining work."));
          statusMessage(rescheduleMessage, "error");
          return;
        }
        if (window.currentProjectData && result.data.project) window.currentProjectData = result.data.project;
        modal.innerHTML = "";
        var changed = (result.data.changed_task_ids || []).length;
        statusMessage(t("project-reschedule-done", "Moved remaining work on {count} task(s).", { count: changed }), "success");
        if (typeof window.loadProjectData === "function") window.loadProjectData(projectId());
      });
    });
  }

  function exportHandover() {
    if (!projectId()) return;
    var slot = selectedSlot();
    fetch("/api/projects/" + encodeURIComponent(projectId()) + "/export?format=handover&slot=" + slot, { credentials: "same-origin" })
      .then(function (response) {
        if (!response.ok) return response.text().then(function (text) { throw new Error(text || ("HTTP " + response.status)); });
        return response.blob();
      })
      .then(function (blob) {
        var name = ((project() && project().name) || "project").replace(/[^a-z0-9-_]+/gi, "-");
        var url = URL.createObjectURL(blob);
        var a = document.createElement("a");
        a.href = url;
        a.download = name + "-handover.md";
        document.body.appendChild(a);
        a.click();
        a.remove();
        URL.revokeObjectURL(url);
        statusMessage(t("project-handover-exported", "Handover report exported for {slot}.", { slot: slotLabel(slot) }), "success");
      })
      .catch(function (error) {
        statusMessage(t("project-handover-failed", "Could not export the handover report: {error}", { error: error.message || String(error) }), "error");
      });
  }

  function applyPreset(preset) {
    var value = preset || "entry";
    if (["entry", "tracking", "variance", "resource-usage"].indexOf(value) < 0) value = "entry";
    var select = document.getElementById("project-preset-select");
    if (select) select.value = value;
    if (value === "variance") {
      if (typeof window.switchView === "function") window.switchView("variance");
      renderVariance();
      return;
    }
    if (value === "resource-usage") {
      if (typeof window.switchView === "function") window.switchView("resource");
      return;
    }
    if (typeof window.switchView === "function") window.switchView("gantt");
    var critical = document.getElementById("show-critical");
    var milestones = document.getElementById("show-milestones");
    if (critical) critical.checked = value === "tracking" || value === "entry" ? true : critical.checked;
    if (milestones && value === "entry") milestones.checked = true;
    if (typeof window.toggleCriticalPath === "function") window.toggleCriticalPath();
    if (typeof window.applyGanttFilters === "function") window.applyGanttFilters();
    if (typeof window.renderGantt === "function") window.renderGantt(window.currentTasks || [], window.currentZoom || "week");
  }

  function resetToDefault() {
    if (window.ProjectTaskSheet && window.ProjectTaskSheet.state) {
      if (window.ProjectTaskSheetEdit && typeof window.ProjectTaskSheetEdit.cancelEdit === "function") {
        window.ProjectTaskSheetEdit.cancelEdit();
      }
      var sheetState = window.ProjectTaskSheet.state;
      sheetState.collapsed = {};
      sheetState.selected = { row: 0, col: 4 };
      sheetState.selectedTaskId = null;
      sheetState.selectedIds = {};
      sheetState.cellErrors = {};
      sheetState.editing = null;
      if (typeof window.ProjectTaskSheet.render === "function") window.ProjectTaskSheet.render(window.currentTasks || []);
    }
    var critical = document.getElementById("show-critical");
    if (critical) critical.checked = true;
    var milestones = document.getElementById("show-milestones");
    if (milestones) milestones.checked = true;
    if (typeof window.toggleCriticalPath === "function") window.toggleCriticalPath();
    if (typeof window.applyGanttFilters === "function") window.applyGanttFilters();
    if (typeof window.switchView === "function") window.switchView("gantt");
    if (typeof window.zoomGantt === "function") window.zoomGantt("week");
    applyPreset("entry");
    var table = document.querySelector(".gantt-table");
    if (table) table.scrollTop = 0;
    var chart = document.querySelector(".gantt-chart");
    if (chart) {
      chart.scrollTop = 0;
      chart.scrollLeft = 0;
    }
    statusMessage(t("project-reset-default-done", "Default Entry split view restored."), "success");
  }

  function bind() {
    var dateInput = document.getElementById("project-status-date-input");
    if (dateInput && !dateInput.getAttribute("data-bound")) {
      dateInput.setAttribute("data-bound", "1");
      dateInput.addEventListener("change", function () {
        if (!projectId()) return;
        var value = dateInput.value || null;
        var statusPayload = { status_date: value };
        var revision = project() && project().revision;
        if (revision != null && isFinite(Number(revision))) statusPayload.base_revision = Number(revision);
        apiJson("/api/projects/" + encodeURIComponent(projectId()) + "/status-date", "PUT", statusPayload)
          .then(function (result) {
            if (!result.ok || !result.data) {
              var conflict = result.status === 409 ||
                (result.data && result.data.code === "revision_conflict");
              var statusDateMessage = conflict && typeof window.projectConflictMessage === "function"
                ? window.projectConflictMessage(result.data)
                : issueText(result.data, t("project-status-date-failed", "Could not set the status date."));
              statusMessage(statusDateMessage, "error");
              return;
            }
            window.currentProjectData = result.data;
            statusMessage(t("project-status-date-saved", "Status date set to {date}.", { date: value || t("project-no-date", "No date") }), "success");
            if (typeof window.renderGantt === "function") window.renderGantt(window.currentTasks || [], window.currentZoom || "week");
            refresh();
          });
      });
    }
    var saveBaseline = document.getElementById("project-save-baseline-btn");
    if (saveBaseline && !saveBaseline.getAttribute("data-bound")) {
      saveBaseline.setAttribute("data-bound", "1");
      saveBaseline.addEventListener("click", openBaselineDialog);
    }
    var reschedule = document.getElementById("project-reschedule-btn");
    if (reschedule && !reschedule.getAttribute("data-bound")) {
      reschedule.setAttribute("data-bound", "1");
      reschedule.addEventListener("click", openRescheduleDialog);
    }
    var handover = document.getElementById("project-handover-btn");
    if (handover && !handover.getAttribute("data-bound")) {
      handover.setAttribute("data-bound", "1");
      handover.addEventListener("click", exportHandover);
    }
    var importBtn = document.getElementById("project-import-csv-btn");
    if (importBtn && !importBtn.getAttribute("data-bound")) {
      importBtn.setAttribute("data-bound", "1");
      importBtn.addEventListener("click", function () {
        if (typeof window.triggerImportPicker === "function") window.triggerImportPicker();
      });
    }
    var preset = document.getElementById("project-preset-select");
    if (preset && !preset.getAttribute("data-bound")) {
      preset.setAttribute("data-bound", "1");
      preset.addEventListener("change", function () { applyPreset(preset.value); });
    }
    var reset = document.getElementById("project-reset-default-btn");
    if (reset && !reset.getAttribute("data-bound")) {
      reset.setAttribute("data-bound", "1");
      reset.addEventListener("click", resetToDefault);
    }
    var slot = document.getElementById("project-baseline-slot");
    if (slot && !slot.getAttribute("data-bound")) {
      slot.setAttribute("data-bound", "1");
      slot.addEventListener("change", function () { refresh(); });
    }
  }

  function init() {
    bind();
    fillControls();
  }

  window.ProjectTrackingUI = {
    refresh: refresh,
    renderVariance: renderVariance,
    renderEarnedValue: renderEarnedValue,
    applyPreset: applyPreset,
    resetToDefault: resetToDefault,
    fillControls: fillControls
  };
  document.addEventListener("DOMContentLoaded", init);
  if (document.readyState !== "loading") init();
})(window, document);
