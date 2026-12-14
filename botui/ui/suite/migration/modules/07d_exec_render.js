"use strict";

/* Execution console — rendering (#3135 "Live progress").
 *
 * Reads only M.exec (normalised by 07b_exec_state.js) and writes only into the
 * elements the mount module (07h) created. Nothing here fetches, and nothing
 * here decides a job state: the strings come either from the server payload or
 * from a translation key, never from a guess. */

(function (namespace) {
  var M = namespace;
  var exec = M.exec;
  var util = M.execUtil;

  var LOG_VISIBLE = 200;

  function q(selector, root) {
    return (root || document).querySelector(selector);
  }

  function t(key, fallback, params) {
    return M.t(key, fallback, params);
  }

  /* State names come from the engine (`dry_run`, `rolled_back`), while the
   * catalogue key grammar only allows [a-z0-9-]. Compose through M.key so the
   * linter never reads a partial prefix as a missing key. */
  function stateSlug(state) {
    return String(state).toLowerCase().replace(/_/g, "-").replace(/[^a-z0-9-]/g, "-");
  }

  function stateLabel(state) {
    return t(M.key("exec-state", stateSlug(state)), String(state).replace(/_/g, " "));
  }

  function toneFor(state) {
    if (state === "failed" || state === "error") return "danger";
    if (state === "paused" || state === "cancelled") return "warn";
    if (state === "done") return "ok";
    return "info";
  }

  function runModeLabel(mode) {
    if (M.state.source === "preview") {
      return t("migration-exec-mode-preview", "Preview fixture — not a real run");
    }
    if (mode === "dry-run") return t("migration-exec-mode-dry-run", "Dry run — no writes");
    if (mode === "verified") return t("migration-exec-mode-verified", "Verified execution");
    if (mode === "execution") return t("migration-exec-mode-run", "Execution — verification pending");
    return t("migration-exec-mode-none", "No run selected");
  }

  function runModeTone(mode) {
    if (M.state.source === "preview") return "pending";
    if (mode === "verified") return "ready";
    if (mode === "dry-run") return "stale";
    if (mode === "execution") return "pending";
    return "pending";
  }

  function renderMode() {
    var pill = q("[data-exec-mode]");
    if (!pill) return;
    var mode = util.runMode();
    pill.textContent = runModeLabel(mode);
    pill.setAttribute("data-state", runModeTone(mode));
  }

  /* --- banner ---------------------------------------------------------- */

  function renderBanner() {
    var banner = q("[data-exec-banner]");
    if (!banner) return;
    var message = "";
    var tone = "info";

    if (exec.stream.phase === "denied" || exec.stream.phase === "unavailable" || exec.stream.phase === "offline") {
      message = exec.stream.detail || t("migration-exec-stream-offline",
        "The live stream is offline. Progress shown below is the last state the server sent.");
      tone = "danger";
    } else if (exec.stream.phase === "reconnecting") {
      message = exec.stream.detail;
      tone = "warn";
    } else if (!exec.job) {
      message = M.state.source === "preview"
        ? t("migration-preview-banner",
          "Preview data: the console is rendering a local fixture. Nothing here comes from a server and no job exists.")
        : t("migration-exec-no-job", "No job is loaded. Open a job from the Migration dashboard.");
    } else if (M.state.source === "preview") {
      message = t("migration-preview-banner",
        "Preview data: the console is rendering a local fixture. Nothing here comes from a server and no job exists.");
    } else if (util.isTerminal()) {
      message = t("migration-exec-terminal", "This run is finished. The report below is final and can be downloaded.");
      tone = util.jobState() === "failed" ? "danger" : "ok";
    }

    banner.hidden = !message;
    banner.textContent = message;
    if (message) banner.setAttribute("data-tone", tone);
    else banner.removeAttribute("data-tone");
  }

  /* --- overall progress ------------------------------------------------ */

  function renderOverall() {
    var bar = q("[data-exec-overall]");
    var overall = exec.overall;
    var percent = Math.round(overall.ratio * 1000) / 10;
    if (bar) {
      bar.setAttribute("aria-valuenow", String(percent));
      bar.setAttribute("aria-valuetext", percent + "%");
    }
    var fill = q("[data-exec-overall-fill]");
    if (fill) fill.style.width = percent + "%";

    var text = q("[data-exec-overall-text]");
    if (text) {
      text.textContent = exec.job
        ? t("migration-exec-overall-text", "{percent}% of the weighted work", { percent: percent })
        : t("migration-exec-overall-idle", "Waiting for the job");
    }

    var stats = q("[data-exec-overall-stats]");
    if (!stats) return;
    stats.textContent = "";
    var rows = [
      { key: "migration-exec-stat-state", label: "Job state", value: exec.job ? stateLabel(util.jobState()) : "—" },
      { key: "migration-exec-stat-rate", label: "Current rate", value: util.fmtRate(overall.rate, "items/s") },
      { key: "migration-exec-stat-eta", label: "ETA", value: util.fmtEta(overall.etaSeconds) },
      { key: "migration-exec-stat-bytes", label: "Transferred", value: M.fmtBytes(overall.bytes) }
    ];
    rows.forEach(function (row) {
      var box = M.el("div", "gb-mig-stat");
      box.setAttribute("data-tone", toneFor(util.jobState()));
      var label = M.el("span", "gb-mig-stat-label", t(row.key, row.label));
      var value = M.el("span", "gb-mig-stat-value", row.value);
      box.appendChild(label);
      box.appendChild(value);
      stats.appendChild(box);
    });
  }

  /* --- per-surface table ---------------------------------------------- */

  function renderSurfaces() {
    var body = q("[data-exec-surfaces]");
    if (!body) return;
    body.textContent = "";
    if (!exec.surfaces.length) {
      var empty = M.el("p", "gb-mig-note", t("migration-exec-surfaces-empty",
        "No surface has reported progress yet. The console lists a surface as soon as the worker touches it."));
      body.appendChild(empty);
      return;
    }
    var order = (exec.job && exec.job.priority) || [];
    var rows = exec.surfaces.slice().sort(function (a, b) {
      var ai = order.indexOf(a.surface);
      var bi = order.indexOf(b.surface);
      if (ai === -1 && bi === -1) return 0;
      if (ai === -1) return 1;
      if (bi === -1) return -1;
      return ai - bi;
    });
    rows.forEach(function (row) {
      var item = M.el("article", "gb-mig-exec-surface");
      item.setAttribute("data-state", row.state);
      item.setAttribute("data-surface", row.surface);

      var head = M.el("div", "gb-mig-exec-surface-head");
      head.appendChild(M.el("h3", "gb-mig-exec-surface-name", M.surfaceLabel(row.surface)));
      var pill = M.el("span", "gb-mig-pill", stateLabel(row.state));
      pill.setAttribute("data-state", row.state);
      head.appendChild(pill);
      item.appendChild(head);

      var ratio = row.unitsTotal > 0 ? Math.min(1, row.unitsDone / row.unitsTotal) : 0;
      var bar = M.el("div", "gb-mig-exec-bar");
      bar.setAttribute("role", "progressbar");
      bar.setAttribute("aria-valuemin", "0");
      bar.setAttribute("aria-valuemax", "100");
      bar.setAttribute("aria-valuenow", String(Math.round(ratio * 100)));
      var fill = M.el("div", "gb-mig-exec-bar-fill");
      fill.style.width = Math.round(ratio * 100) + "%";
      bar.appendChild(fill);
      item.appendChild(bar);

      var meta = M.el("dl", "gb-mig-exec-meta");
      var pairs = [
        { label: t("migration-exec-surface-done", "Done"), value: M.fmtInt(row.done) + " / " + M.fmtInt(row.total) },
        { label: t("migration-exec-surface-bytes", "Size"), value: M.fmtBytes(row.bytesDone) + " / " + M.fmtBytes(row.bytesTotal) },
        { label: t("migration-exec-surface-rate", "Rate"), value: util.fmtRate(row.rate, row.rateUnit) },
        { label: t("migration-exec-surface-eta", "ETA"), value: util.fmtEta(row.etaSeconds) }
      ];
      if (row.skipped || row.failed) {
        pairs.push({
          label: t("migration-exec-surface-faults", "Skipped / failed"),
          value: M.fmtInt(row.skipped) + " / " + M.fmtInt(row.failed),
          danger: row.failed > 0
        });
      }
      pairs.forEach(function (pair) {
        meta.appendChild(M.el("dt", "", pair.label));
        valueCell(meta, pair.value, pair.danger);
      });
      item.appendChild(meta);
      body.appendChild(item);
    });
  }

  function valueCell(parent, text, danger) {
    var cell = M.el("dd", "", text);
    if (danger) cell.setAttribute("data-tone", "danger");
    parent.appendChild(cell);
  }

  /* --- timeline -------------------------------------------------------- */

  function renderTimeline() {
    var list = q("[data-exec-timeline]");
    if (!list) return;
    list.textContent = "";
    if (!exec.timeline.length) {
      list.appendChild(M.el("li", "gb-mig-note", t("migration-exec-timeline-empty",
        "Nothing has happened yet in this run.")));
      return;
    }
    exec.timeline.slice().reverse().forEach(function (entry) {
      var item = M.el("li", "gb-mig-exec-timeline-row");
      item.setAttribute("data-kind", entry.kind);
      item.appendChild(M.el("span", "gb-mig-exec-timeline-when", util.fmtClock(entry.at)));
      item.appendChild(M.el("span", "gb-mig-exec-timeline-kind", stateLabel(entry.kind)));
      var note = util.redact(entry.note || "");
      if (note) item.appendChild(M.el("span", "gb-mig-exec-timeline-note", note));
      list.appendChild(item);
    });
  }

  /* --- log tail -------------------------------------------------------- */

  function visibleLog() {
    var filter = exec.filter;
    var query = (filter.query || "").toLowerCase();
    return exec.log.filter(function (entry) {
      if (filter.level !== "all" && entry.level !== filter.level) return false;
      if (filter.surface !== "all" && entry.surface !== filter.surface) return false;
      if (query && util.redact(entry.text).toLowerCase().indexOf(query) === -1) return false;
      return true;
    });
  }

  function renderLog() {
    var list = q("[data-exec-log]");
    if (!list) return;
    list.textContent = "";
    var rows = visibleLog();
    if (!rows.length) {
      list.appendChild(M.el("p", "gb-mig-note", t("migration-exec-log-empty",
        "The log is empty for this filter.")));
      return;
    }
    rows.slice(-LOG_VISIBLE).forEach(function (entry) {
      var line = M.el("div", "gb-mig-exec-log-line");
      line.setAttribute("data-level", entry.level || "info");
      line.appendChild(M.el("span", "gb-mig-exec-log-time", util.fmtClock(entry.at)));
      if (entry.surface) line.appendChild(M.el("span", "gb-mig-exec-log-surface", M.surfaceLabel(entry.surface)));
      line.appendChild(M.el("span", "gb-mig-exec-log-text", util.redact(entry.text)));
      list.appendChild(line);
    });
    list.scrollTop = list.scrollHeight;
  }

  function render() {
    renderMode();
    renderBanner();
    renderOverall();
    renderSurfaces();
    renderTimeline();
    renderLog();
  }

  /* Copy/download the filtered log as plain text. Redacted at this boundary
   * too: the clipboard is as public as the screen. */
  function logText() {
    return visibleLog().map(function (entry) {
      return [entry.at || "", entry.level || "info", entry.surface || "-", util.redact(entry.text)].join("\t");
    }).join("\n");
  }

  M.execRender = {
    render: render,
    logText: logText,
    visibleLog: visibleLog
  };
})(window.GBMigration = window.GBMigration || {});
