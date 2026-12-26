/* Renderers for the normal-app Sample workday panel (#4244). */
"use strict";
(function (window) {
  function t(key, fallback, params) {
    var text = null;
    if (typeof window.gbT === "function") {
      try { text = window.gbT(key, fallback, params); } catch (_) { text = null; }
    }
    if (text == null || text === key) text = fallback == null ? key : String(fallback);
    if (params) {
      Object.keys(params).forEach(function (name) {
        text = text.replace(new RegExp("\\{\\s*\\$?\\s*" + name + "\\s*\\}", "g"), String(params[name]));
      });
    }
    return text;
  }
  function esc(value) {
    return String(value == null ? "" : value).replace(/[&<>"']/g, function (ch) {
      return ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[ch];
    });
  }
  function recordsFor(records, appId) {
    return (Array.isArray(records) ? records : []).filter(function (record) {
      return record && record.app_id === appId;
    });
  }
  function dueText(payload) {
    var due = payload && (payload.due_at || payload.decision_due_at);
    if (!due) return "";
    return String(due).replace("T", " ").slice(0, 16);
  }
  function actionButton(key, action, label) {
    return '<button type="button" class="gb-sample-app-btn" data-sample-transition="' + esc(action) +
      '" data-sample-key="' + esc(key) + '">' + esc(label) + "</button>";
  }
  function renderMail(records) {
    if (!records.length) return '<p class="note">' + esc(t("sample-app-none", "No sample records for this app in this company.")) + "</p>";
    return records.map(function (record) {
      var payload = record.payload || {};
      var attachments = Array.isArray(payload.attachments) ? payload.attachments.length : 0;
      var due = dueText(payload);
      var meta = [];
      if (payload.from_name || payload.from) meta.push((payload.from_name || "") + (payload.from ? " <" + payload.from + ">" : ""));
      if (payload.to) meta.push(payload.to);
      return '<article class="gb-sample-app-item" data-sample-record-key="' + esc(record.key) + '">' +
        '<div class="gb-sample-app-row"><span class="badge">' + esc(t("sample-badge", "Sample")) + "</span>" +
        (payload.folder ? '<span class="gb-sample-app-chip">' + esc(payload.folder) + "</span>" : "") +
        "<strong>" + esc(payload.subject || payload.title || record.key) + "</strong></div>" +
        (meta.length ? '<p class="gb-sample-app-meta">' + esc(meta.join(" · ")) + "</p>" : "") +
        (payload.body ? "<p>" + esc(String(payload.body).slice(0, 700)) + "</p>" : "") +
        (attachments ? '<p class="gb-sample-app-meta">' + esc(t("sample-app-mail-attachments", "Attachments: { $count }", { count: attachments })) + "</p>" : "") +
        (due ? '<p class="gb-sample-app-meta">' + esc(t("sample-app-due", "Due: { $time }", { time: due })) + "</p>" : "") +
        '<div class="gb-sample-app-actions">' + actionButton(record.key, "reply", t("sample-colleague-reply", "Reply")) + "</div></article>";
    }).join("");
  }
  function renderTasks(records) {
    if (!records.length) return '<p class="note">' + esc(t("sample-app-none", "No sample records for this app in this company.")) + "</p>";
    return records.map(function (record) {
      var payload = record.payload || {};
      var status = String(payload.status || "");
      var closed = status === "done" || status === "completed" || status === "cancelled";
      return '<article class="gb-sample-app-item" data-sample-record-key="' + esc(record.key) + '">' +
        '<div class="gb-sample-app-row"><span class="badge">' + esc(status || t("sample-badge", "Sample")) + "</span>" +
        "<strong>" + esc(payload.title || record.key) + "</strong></div>" +
        (payload.description ? "<p>" + esc(payload.description) + "</p>" : "") +
        (payload.assignee_role ? '<p class="gb-sample-app-meta">' + esc(payload.assignee_role) + "</p>" : "") +
        (dueText(payload) ? '<p class="gb-sample-app-meta">' + esc(t("sample-app-due", "Due: { $time }", { time: dueText(payload) })) + "</p>" : "") +
        (closed ? "" : '<div class="gb-sample-app-actions">' + actionButton(record.key, "complete", t("sample-colleague-complete", "Complete")) + "</div>") + "</article>";
    }).join("");
  }
  function renderApprovals(records) {
    if (!records.length) return '<p class="note">' + esc(t("sample-app-none", "No sample records for this app in this company.")) + "</p>";
    return records.map(function (record) {
      var payload = record.payload || {};
      var status = String(payload.status || "");
      var actions = status === "returned"
        ? actionButton(record.key, "resubmit", t("sample-colleague-resubmit", "Resubmit"))
        : "";
      return '<article class="gb-sample-app-item" data-sample-record-key="' + esc(record.key) + '">' +
        '<div class="gb-sample-app-row"><span class="badge">' + esc(status || t("sample-badge", "Sample")) + "</span>" +
        "<strong>" + esc(payload.title || record.key) + "</strong></div>" +
        (payload.reason ? "<p>" + esc(payload.reason) + "</p>" : "") +
        (dueText(payload) ? '<p class="gb-sample-app-meta">' + esc(t("sample-app-due", "Due: { $time }", { time: dueText(payload) })) + "</p>" : "") +
        (actions ? '<div class="gb-sample-app-actions">' + actions + "</div>" : "") + "</article>";
    }).join("");
  }
  function metric(label, value) {
    return '<div class="gb-sample-app-metric"><span>' + esc(label) + "</span><strong>" + esc(value == null ? 0 : value) + "</strong></div>";
  }
  function renderAnalytics(records) {
    var dashboard = records.find(function (record) { return record.app_id === "analytics"; });
    if (!dashboard) return '<p class="note">' + esc(t("sample-app-none", "No sample records for this app in this company.")) + "</p>";
    var p = dashboard.payload || {};
    return '<div class="gb-sample-app-metrics">' +
      metric(t("sample-workday-checked", "Checked"), p.checked) +
      metric(t("sample-workday-planned", "Planned"), p.planned) +
      metric(t("sample-workday-pending", "Open"), p.pending) +
      metric(t("sample-app-analytics-tasks-completed", "Tasks completed"), p.tasks_completed) +
      metric(t("sample-app-analytics-tasks-pending", "Tasks pending"), p.tasks_pending) +
      metric(t("sample-app-analytics-approvals-pending", "Approvals pending"), p.approvals_pending) +
      metric(t("sample-app-analytics-approvals-returned", "Approvals returned"), p.approvals_returned) +
      metric(t("sample-app-analytics-approvals-approved", "Approvals approved"), p.approvals_approved) +
      metric(t("sample-app-analytics-mail-unread", "Unread mail"), p.mail_unread) +
      metric(t("sample-app-analytics-files", "Files"), p.files) + "</div>";
  }
  function renderDrive(drive) {
    var data = drive || {};
    var folders = Array.isArray(data.folders) ? data.folders : [];
    var files = Array.isArray(data.files) ? data.files : [];
    var html = '<div class="gb-sample-app-row"><strong>' + esc(t("sample-app-drive-folders", "Folders")) + "</strong>" +
      folders.map(function (folder) { return '<span class="gb-sample-app-chip">' + esc(folder) + "</span>"; }).join("") + "</div>";
    if (!files.length) return html + '<p class="note">' + esc(t("sample-app-none", "No sample records for this app in this company.")) + "</p>";
    html += files.map(function (file) {
      var meta = t("sample-colleague-file-meta", "v{ $version } · { $size } bytes", { version: file.version, size: file.size });
      return '<div class="gb-sample-app-item" data-sample-drive-path="' + esc(file.path) + '">' +
        '<div class="gb-sample-app-row"><strong>' + esc(file.path || file.filename) + "</strong>" +
        '<span class="gb-sample-app-meta">' + esc(meta) + "</span>" +
        '<button type="button" class="gb-sample-app-btn" data-sample-download="' + esc(file.path) + '">' +
        esc(t("sample-workday-download", "Download")) + "</button></div></div>";
    }).join("");
    return html;
  }
  function renderSheet(records) {
    var tracker = records.find(function (record) { return record.key === "tracker" || record.record_type === "sheet.workbook"; });
    if (!tracker) return '<p class="note">' + esc(t("sample-app-none", "No sample records for this app in this company.")) + "</p>";
    var p = tracker.payload || {};
    var rows = Array.isArray(p.rows) ? p.rows : [];
    var totals = p.totals || {};
    var firstRow = rows.length && rows[0].row ? rows[0].row : 8;
    var firstChecked = rows.length && rows[0].checked != null ? rows[0].checked : 12;
    var html = '<p class="gb-sample-app-meta">' + esc(p.title || tracker.key) + (p.file_path ? " · " + esc(p.file_path) : "") + "</p>" +
      '<div class="gb-sample-app-row"><span>' + esc(t("sample-workday-checked", "Checked")) + ": " + esc(totals.checked) +
      "</span><span>" + esc(t("sample-workday-planned", "Planned")) + ": " + esc(totals.planned) +
      "</span><span>" + esc(t("sample-workday-pending", "Open")) + ": " + esc(totals.pending) + "</span></div>" +
      '<table class="gb-sample-app-table"><thead><tr><th>' + esc(t("sample-workday-owner", "Owner")) +
      "</th><th>" + esc(t("sample-workday-checked", "Checked")) + "</th><th>" +
      esc(t("sample-workday-planned", "Planned")) + "</th><th>" + esc(t("sample-workday-pending", "Open")) + "</th></tr></thead><tbody>" +
      rows.map(function (row) {
        return "<tr><td>" + esc(row.item || row.name || "") + "</td><td>" + esc(row.checked) + "</td><td>" +
          esc(row.planned) + "</td><td>" + esc(row.pending) + "</td></tr>";
      }).join("") + "</tbody></table>" +
      '<div class="gb-sample-app-row"><label>' + esc(t("sample-colleague-checked-cell", "Checked cell")) +
      '<input data-sample-cell-input value="E' + esc(firstRow) + '" size="5" /></label>' +
      '<label>' + esc(t("sample-colleague-new-value", "New value")) +
      '<input data-sample-value-input type="number" min="0" step="1" value="' + esc(Number(firstChecked) + 1) + '" /></label>' +
      '<button type="button" class="gb-sample-app-btn" data-sample-cell-save="' + esc(p.file_path || "") + '">' +
      esc(t("sample-colleague-save-cell", "Save cell")) + "</button></div>";
    return html;
  }
  function renderGeneric(records) {
    if (!records.length) return '<p class="note">' + esc(t("sample-app-none", "No sample records for this app in this company.")) + "</p>";
    return records.map(function (record) {
      var p = record.payload || {};
      var items = Array.isArray(p.items) ? p.items.slice(0, 8) : [];
      return '<article class="gb-sample-app-item" data-sample-record-key="' + esc(record.key) + '">' +
        '<div class="gb-sample-app-row"><span class="badge">' + esc(t("sample-badge", "Sample")) + "</span>" +
        "<strong>" + esc(p.title || p.subject || record.key) + "</strong></div>" +
        (p.summary || p.body || p.description ? "<p>" + esc(String(p.summary || p.body || p.description).slice(0, 500)) + "</p>" : "") +
        (items.length ? "<ul>" + items.map(function (item) {
          return "<li>" + esc(typeof item === "string" ? item : (item && (item.name || item.title) || "")) + "</li>";
        }).join("") + "</ul>" : "") + "</article>";
    }).join("");
  }
  function appTitle(appId) {
    if (appId === "mail") return t("sample-app-mail-title", "Sample mail");
    if (appId === "tasks") return t("sample-app-tasks-title", "Sample tasks");
    if (appId === "approvals") return t("sample-app-approvals-title", "Sample approvals");
    if (appId === "analytics") return t("sample-app-analytics-title", "Sample analytics");
    if (appId === "drive") return t("sample-app-drive-title", "Sample Drive working copies");
    if (appId === "sheet") return t("sample-app-sheet-title", "Sample tracker");
    return t("sample-workday-title", "Sample workday");
  }
  function renderBody(appId, records, drive) {
    if (appId === "mail") return renderMail(records);
    if (appId === "tasks") return renderTasks(records);
    if (appId === "approvals") return renderApprovals(records);
    if (appId === "analytics") return renderAnalytics(records);
    if (appId === "drive") return renderDrive(drive);
    if (appId === "sheet") return renderSheet(records);
    return renderGeneric(records);
  }
  function panelShell(run, appId, bodyHtml, status) {
    var company = run && (run.company || run.template) || "";
    var caseId = run && run.case_id || "";
    return '<div class="gb-sample-app-head"><span class="badge">' + esc(t("sample-badge", "Sample")) + "</span>" +
      "<strong>" + esc(appTitle(appId)) + "</strong>" +
      (company ? '<span class="gb-sample-app-chip" data-gb-sample-company="' + esc(company) + '">' + esc(company) + "</span>" : "") +
      (caseId ? '<span class="gb-sample-app-chip">' + esc(caseId) + "</span>" : "") +
      "</div>" + bodyHtml +
      '<p class="gb-sample-app-status" role="status" aria-live="polite">' + esc(status || "") + "</p>";
  }
  window.GBSampleAppRender = {
    title: appTitle,
    body: renderBody,
    shell: panelShell,
    records: recordsFor
  };
})(window);
