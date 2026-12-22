"use strict";

/* Execution console — reports (#3135 "Reports").
 *
 * Three artefacts come out of one run:
 *   execution  start/end, operator, source/target, counts and bytes per
 *              surface, skips, errors, retries and the rate graph data;
 *   delta      what each delta pass created, updated and deleted;
 *   summary    the signed summary: the report hash the engine stored with the
 *              job, plus the download of the signed file.
 *
 * Downloads go through `GET /api/migrations/:id/report?kind=…&format=…`
 * (#3131). The hash shown here is read from the job payload, never computed in
 * the browser: a hash the client invented would not be evidence. */

(function (namespace) {
  var M = namespace;
  var exec = M.exec;
  var util = M.execUtil;

  var state = {
    kind: "execution",
    loading: false,
    data: null,
    error: null,
    scope: null,
    generation: 0
  };

  function scopeKey() {
    return String(M.state.source || "") + "\u0000" +
      String(M.state.jobId === null || M.state.jobId === undefined ? "" : M.state.jobId);
  }

  function visibleData() {
    if (!state.data) return null;
    if (state.scope !== null && state.scope !== scopeKey()) return null;
    return state.data;
  }

  function q(selector) {
    return document.querySelector(selector);
  }

  function t(key, fallback, params) {
    return M.t(key, fallback, params);
  }

  function rowsFrom(payload) {
    var source = payload && payload.report ? payload.report : payload;
    return Array.isArray(source && source.surfaces) ? source.surfaces : [];
  }

  function summaryValue(payload, keys, fallback) {
    var source = payload && payload.report ? payload.report : payload || {};
    var value = M.pick(source, keys, fallback);
    return value === undefined || value === null || value === "" ? "—" : value;
  }

  function appendReportTable(host, grid, label) {
    var scroll = M.el("div", "gb-mig-report-scroll");
    scroll.tabIndex = 0;
    scroll.setAttribute("role", "region");
    scroll.setAttribute("aria-label", label);
    scroll.appendChild(grid);
    host.appendChild(scroll);
  }

  function renderSummary() {
    var host = q("[data-exec-report]");
    if (!host) return;
    host.textContent = "";
    if (state.loading) {
      host.appendChild(M.el("p", "gb-mig-note", t("migration-exec-report-loading", "Reading the report from the server…")));
      return;
    }
    if (state.scope !== null && state.scope !== scopeKey()) {
      host.appendChild(M.el("p", "gb-mig-note", t("migration-exec-report-empty",
        "Load a report to see the counts, the operator and the signature.")));
      return;
    }
    if (state.error) {
      host.appendChild(M.el("p", "gb-mig-note", M.execApi.describe(state.error)));
      return;
    }
    var payload = visibleData();
    if (!payload) {
      host.appendChild(M.el("p", "gb-mig-note", t("migration-exec-report-empty",
        "Load a report to see the counts, the operator and the signature.")));
      return;
    }
    var table = M.el("dl", "gb-mig-exec-report-meta");
    var pairs = [
      [t("migration-exec-report-operator", "Operator"), summaryValue(payload, ["operator", "created_by", "started_by"])],
      [t("migration-exec-report-start", "Started"), util.fmtClock(summaryValue(payload, ["started_at", "start"], ""))],
      [t("migration-exec-report-end", "Finished"), util.fmtClock(summaryValue(payload, ["finished_at", "end"], ""))],
      [t("migration-exec-report-source", "Source"), summaryValue(payload, ["source_kind", "source"], "")],
      [t("migration-exec-report-target", "Target"), summaryValue(payload, ["target_org", "target"], "")],
      [t("migration-exec-report-skips", "Skips"), M.fmtInt(summaryValue(payload, ["skips", "skipped"], 0))],
      [t("migration-exec-report-errors", "Errors"), M.fmtInt(summaryValue(payload, ["errors", "failed"], 0))],
      [t("migration-exec-report-retries", "Retries"), M.fmtInt(summaryValue(payload, ["retries"], 0))]
    ];
    pairs.forEach(function (pair) {
      var field = M.el("div", "");
      field.appendChild(M.el("dt", "", pair[0]));
      field.appendChild(M.el("dd", "", String(pair[1])));
      table.appendChild(field);
    });
    host.appendChild(table);

    var rows = rowsFrom(payload);
    if (!rows.length) return;
    var grid = M.el("table", "gb-mig-exec-report-table");
    var head = M.el("tr", "");
    [t("migration-exec-log-surface", "Surface"), t("migration-exec-report-done", "Done"),
      t("migration-exec-report-bytes", "Bytes"), t("migration-exec-surface-faults", "Skipped / failed")]
      .forEach(function (label) { head.appendChild(M.el("th", "", label)); });
    grid.appendChild(head);
    rows.forEach(function (row) {
      var line = M.el("tr", "");
      line.appendChild(M.el("td", "", M.surfaceLabel(M.pick(row, ["surface", "key"], ""))));
      line.appendChild(M.el("td", "", M.fmtInt(M.pick(row, ["done"], 0)) + " / " + M.fmtInt(M.pick(row, ["total"], 0))));
      line.appendChild(M.el("td", "", M.fmtBytes(M.pick(row, ["bytes_done", "bytes"], 0))));
      line.appendChild(M.el("td", "", M.fmtInt(M.pick(row, ["skipped"], 0)) + " / " + M.fmtInt(M.pick(row, ["failed"], 0))));
      grid.appendChild(line);
    });
    appendReportTable(host, grid, t("migration-exec-report-title", "Reports"));
  }

  function renderDelta() {
    var host = q("[data-exec-delta]");
    if (!host) return;
    host.textContent = "";
    var payload = visibleData();
    var passes = Array.isArray(M.pick(payload, ["deltas", "delta_passes"], [])) ? M.pick(payload, ["deltas", "delta_passes"], []) : [];
    if (!passes.length) {
      host.appendChild(M.el("p", "gb-mig-note", t("migration-exec-delta-empty",
        "No delta pass has run yet. Each pass lists what it created, updated and deleted.")));
      return;
    }
    var grid = M.el("table", "gb-mig-exec-report-table");
    var head = M.el("tr", "");
    [t("migration-exec-delta-pass", "Pass"), t("migration-exec-delta-at", "At"),
      t("migration-exec-delta-created", "Created"), t("migration-exec-delta-updated", "Updated"),
      t("migration-exec-delta-deleted", "Deleted")]
      .forEach(function (label) { head.appendChild(M.el("th", "", label)); });
    grid.appendChild(head);
    passes.forEach(function (pass) {
      var line = M.el("tr", "");
      line.appendChild(M.el("td", "", M.fmtInt(M.pick(pass, ["pass", "number"], 0))));
      line.appendChild(M.el("td", "", util.fmtClock(M.pick(pass, ["at", "finished_at"], ""))));
      line.appendChild(M.el("td", "", M.fmtInt(M.pick(pass, ["created"], 0))));
      line.appendChild(M.el("td", "", M.fmtInt(M.pick(pass, ["updated"], 0))));
      line.appendChild(M.el("td", "", M.fmtInt(M.pick(pass, ["deleted"], 0))));
      grid.appendChild(line);
    });
    appendReportTable(host, grid, t("migration-exec-report-delta", "Delta"));
  }

  function renderSignature() {
    var host = q("[data-exec-signature]");
    if (!host) return;
    host.textContent = "";
    var hash = exec.report.executionHash || "";
    var signedAt = exec.report.signedAt || "";
    if (!hash) {
      host.appendChild(M.el("p", "gb-mig-note", t("migration-exec-signature-empty",
        "The engine has not signed this run yet. A summary is signed when the job reaches a final state.")));
      return;
    }
    var box = M.el("div", "gb-mig-exec-signature");
    box.appendChild(M.el("span", "gb-mig-exec-signature-label", t("migration-exec-signature-hash", "Report hash")));
    box.appendChild(M.el("code", "gb-mig-mono", hash));
    box.appendChild(M.el("span", "gb-mig-note", signedAt
      ? t("migration-exec-signature-at", "Signed {at}", { at: util.fmtClock(signedAt) })
      : t("migration-exec-signature-unsigned", "Not signed yet")));
    host.appendChild(box);
  }

  function renderNotifications() {
    var host = q("[data-exec-notifications]");
    if (!host) return;
    host.textContent = "";
    if (!exec.notifications.length) {
      host.appendChild(M.el("p", "gb-mig-note", t("migration-exec-notify-empty",
        "No notification recipient is configured for this job. Add one in Migration settings.")));
      return;
    }
    exec.notifications.forEach(function (entry) {
      var row = M.el("li", "gb-mig-exec-notify-row");
      var recipient = String(M.pick(entry, ["recipient", "email"], ""));
      row.appendChild(M.el("span", "", util.redact(recipient)));
      var status = M.pick(entry, ["status", "state"], "queued");
      var pill = M.el("span", "gb-mig-pill", t(M.key("exec-notify", String(status)), status));
      pill.setAttribute("data-state", status === "sent" ? "done" : status === "failed" ? "failed" : "pending");
      row.appendChild(pill);
      var sentAt = M.pick(entry, ["sent_at"], "");
      if (sentAt) row.appendChild(M.el("span", "gb-mig-note", util.fmtClock(sentAt)));
      host.appendChild(row);
    });
  }

  function load(kind) {
    if (kind) state.kind = kind;
    var generation = ++state.generation;
    state.scope = scopeKey();
    state.loading = true;
    state.error = null;
    state.data = null;
    render();
    return M.execApi.report(state.kind).then(function (payload) {
      if (generation !== state.generation || state.scope !== scopeKey()) return null;
      state.loading = false;
      state.data = payload;
      render();
      return payload;
    }).catch(function (error) {
      if (generation !== state.generation) return null;
      state.loading = false;
      if ((M.execApi.isStale && M.execApi.isStale(error)) ||
          (state.scope !== null && state.scope !== scopeKey())) {
        state.error = null;
        state.data = null;
        render();
        return null;
      }
      state.error = error;
      render();
      M.status(M.execApi.describe(error), "error");
      return null;
    });
  }

  function download(kind, format) {
    var url = M.execApi.reportUrl(kind || state.kind, format || "json");
    if (!url) {
      M.status(t("migration-exec-report-unavailable",
        "This report has no downloadable source in the current mode."), "error");
      return;
    }
    window.GBOpen.external(url);
    M.status(t("migration-exec-report-download", "The report is opening in a new tab."), "ok");
  }

  function render() {
    renderSummary();
    renderDelta();
    renderSignature();
    renderNotifications();
  }

  M.execReport = {
    load: load,
    download: download,
    render: render,
    state: state
  };
})(window.GBMigration = window.GBMigration || {});
