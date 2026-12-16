"use strict";

/* Dry-run panel: run the validation, group conflicts by class, show the
 * estimate and the go/no-go. The engine writes nothing during a dry run; this
 * module never mutates inventory or target data either. */

(function (namespace) {
  var M = namespace;
  var state = M.state;

  function fmtDuration(seconds) {
    var value = Number(seconds);
    if (!isFinite(value) || value < 0) return "—";
    var minutes = Math.round(value / 60);
    if (minutes < 60) return minutes + " min";
    var hours = Math.floor(minutes / 60);
    var rest = minutes % 60;
    return hours + " h" + (rest ? " " + rest + " min" : "");
  }

  function setStatePill() {
    var pill = document.querySelector("[data-dryrun-state]");
    if (!pill) return;
    var status = state.dryRun.status;
    if (status === "none") {
      pill.textContent = M.t("migration-dryrun-not-run", "Not run");
      pill.removeAttribute("data-state");
      return;
    }
    if (status === "running") {
      pill.textContent = M.t("migration-dryrun-running", "Validating");
      pill.setAttribute("data-state", "stale");
      return;
    }
    if (status === "stale") {
      pill.textContent = M.t("migration-dryrun-stale", "Out of date");
      pill.setAttribute("data-state", "stale");
      return;
    }
    var blocked = status === "blocked";
    pill.textContent = blocked
      ? M.t("migration-dryrun-no-go", "No-go")
      : M.t("migration-dryrun-go", "Go");
    pill.setAttribute("data-state", blocked ? "blocked" : "ready");
  }

  function setBanner() {
    var banner = document.querySelector("[data-dryrun-banner]");
    if (!banner) return;
    var conflictState = state.dryRun.status;
    if (conflictState === "none") {
      banner.hidden = true;
      return;
    }
    banner.hidden = false;
    banner.removeAttribute("data-tone");
    if (conflictState === "running") {
      banner.textContent = M.t("migration-dryrun-running-note",
        "Validating the snapshot and the map version. Nothing is written to the target.");
      banner.setAttribute("data-tone", "info");
      return;
    }
    if (conflictState === "stale") {
      banner.textContent = M.t("migration-dryrun-stale-note",
        "The map or the snapshot changed after this dry run. The result below no longer describes the job; run it again.");
      banner.setAttribute("data-tone", "danger");
      return;
    }
    var result = state.dryRun.result || {};
    var blocking = (result.conflicts || []).filter(function (conflict) {
      return conflict.class === "blocking" && !conflict.accepted;
    }).length;
    if (blocking) {
      banner.textContent = M.t("migration-dryrun-blocked-note",
        "No-go: {count} blocking conflicts must be resolved before this job can be scheduled.", {
          count: M.fmtInt(blocking)
        });
      banner.setAttribute("data-tone", "danger");
      return;
    }
    banner.textContent = M.t("migration-dryrun-ready-note",
      "Go: no blocking conflict remains. Warnings accepted by the operator stay in the signed report.");
    banner.setAttribute("data-tone", "info");
  }

  function renderChangeSummary() {
    var host = document.querySelector("[data-dryrun-changes]");
    if (!host) return;
    var changes = M.mapping && typeof M.mapping.changes === "function"
      ? M.mapping.changes()
      : { added: [], changed: [], cleared: [], skipped: [], unresolved: [], total: 0 };
    host.textContent = M.mappingReview && typeof M.mappingReview.changeText === "function"
      ? M.mappingReview.changeText(changes)
      : "";
    host.setAttribute("data-tone", changes.total || changes.unresolved.length ? "warn" : "ok");
  }

  function renderEstimate() {
    var host = document.querySelector("[data-dryrun-estimate]");
    var signature = document.querySelector("[data-report-signature]");
    if (!host) return;
    host.textContent = "";
    var result = state.dryRun.result;
    var estimate = result ? result.estimate || {} : null;
    if (signature) {
      signature.textContent = result && result.report
        ? M.t("migration-dryrun-signed", "Signed {at}", {
            at: (result.report && (result.report.signed_at || result.report.signature)) ||
              result.report_sha256 || ""
          })
        : "";
      if (result && result.counts) {
        signature.textContent = M.t("migration-dryrun-run-id", "Run {id} · {sha}", {
          id: String(result.run_id || "").slice(0, 8),
          sha: String(result.report_sha256 || "").slice(0, 12)
        });
      }
    }
    if (result && result.counts) {
      var serverCards = [
        {
          key: "tables",
          label: M.t("migration-dryrun-count-tables", "Tables"),
          value: M.fmtInt(result.counts.tables || 0)
        },
        {
          key: "rows",
          label: M.t("migration-dryrun-count-rows", "Rows"),
          value: M.fmtInt(result.counts.rows || 0)
        },
        {
          key: "duplicates",
          label: M.t("migration-dryrun-count-duplicates", "Duplicates"),
          value: M.fmtInt(result.counts.duplicates || 0),
          tone: (result.counts.duplicates || 0) > 0 ? "warn" : null
        },
        {
          key: "rejects",
          label: M.t("migration-dryrun-count-rejects", "Rejects"),
          value: M.fmtInt(result.counts.rejects || 0),
          tone: (result.counts.rejects || 0) > 0 ? "warn" : null
        },
        {
          key: "unsupported",
          label: M.t("migration-dryrun-count-unsupported", "Archive-only"),
          value: M.fmtInt(result.counts.unsupported || 0)
        }
      ];
      host.textContent = "";
      serverCards.forEach(function (card) {
        var node = M.el("div", "gb-mig-stat");
        if (card.tone) node.setAttribute("data-tone", card.tone);
        node.appendChild(M.el("span", "gb-mig-stat-label", card.label));
        node.appendChild(M.el("span", "gb-mig-stat-value", card.value));
        host.appendChild(node);
      });
      return;
    }
    if (!estimate) {
      host.appendChild(M.el("p", "gb-mig-note",
        M.t("migration-dryrun-no-estimate", "Run a dry run to get the estimate.")));
      return;
    }
    var cards = [
      {
        key: "bytes",
        label: M.t("migration-dryrun-estimate-bytes", "Payload"),
        value: M.fmtBytes(M.pick(estimate, ["bytes", "total_bytes"], 0))
      },
      {
        key: "time",
        label: M.t("migration-dryrun-estimate-time", "Window"),
        value: fmtDuration(M.pick(estimate, ["seconds_min"], 0)) + " – " +
          fmtDuration(M.pick(estimate, ["seconds_max"], 0))
      },
      {
        key: "calls",
        label: M.t("migration-dryrun-estimate-calls", "API calls"),
        value: M.fmtInt(M.pick(estimate, ["api_calls", "calls"], 0))
      },
      {
        key: "quota",
        label: M.t("migration-dryrun-estimate-quota", "Target quota impact"),
        value: M.fmtBytes(M.pick(estimate, ["quota_bytes", "target_bytes"], 0))
      }
    ];
    cards.forEach(function (card) {
      var node = M.el("div", "gb-mig-stat");
      node.appendChild(M.el("span", "gb-mig-stat-label", card.label));
      node.appendChild(M.el("span", "gb-mig-stat-value", card.value));
      host.appendChild(node);
    });
  }

  function classLabel(name) {
    return M.t(M.key("conflict", name), name);
  }

  function conflictRow(conflict) {
    var row = M.el("div", "gb-mig-conflict");
    var pill = M.el("span", "gb-mig-pill", classLabel(conflict.class || "info"));
    pill.setAttribute("data-class", conflict.class || "info");
    if (conflict.accepted) pill.setAttribute("data-state", "ready");
    row.appendChild(pill);

    var body = M.el("div", null);
    body.appendChild(M.el("div", null, conflict.message || conflict.code || ""));
    var meta = [conflict.surface ? M.surfaceLabel(conflict.surface) : "", conflict.item || ""]
      .filter(Boolean)
      .join(" · ");
    if (meta) body.appendChild(M.el("span", "gb-mig-sub gb-mig-mono", meta));
    if (conflict.accepted && conflict.reason) {
      body.appendChild(M.el("span", "gb-mig-sub",
        M.t("migration-conflict-accepted", "Accepted: {reason}", { reason: conflict.reason })));
    }
    row.appendChild(body);

    var action = M.el("div", null);
    if (conflict.class === "warning" && !conflict.accepted) {
      var accept = M.el("div", "gb-mig-accept");
      var reason = document.createElement("input");
      reason.type = "text";
      reason.setAttribute("data-accept-reason", conflict.code || "");
      reason.setAttribute("placeholder", M.t("migration-conflict-reason", "Reason"));
      reason.setAttribute("aria-label", M.t("migration-conflict-reason-aria", "Reason for accepting this warning"));
      var button = M.el("button", "gb-mig-btn", M.t("migration-conflict-accept", "Accept"));
      button.type = "button";
      button.addEventListener("click", function () {
        var value = reason.value.trim();
        if (!value) {
          M.status(M.t("migration-conflict-reason-required",
            "A written reason is required to accept a warning."), "error");
          return;
        }
        state.dryRun.accepted[(conflict.code || "") + "|" + (conflict.item || "")] = value;
        M.dryRun.run();
      });
      accept.appendChild(reason);
      accept.appendChild(button);
      action.appendChild(accept);
    }
    if (M.mappingReview && typeof M.mappingReview.explainButton === "function") {
      action.appendChild(M.mappingReview.explainButton(conflict, "dryrun"));
    }
    row.appendChild(action);
    return row;
  }

  function renderConflicts() {
    var host = document.querySelector("[data-conflict-list]");
    var counts = document.querySelector("[data-conflict-counts]");
    if (!host) return;
    host.textContent = "";
    var result = state.dryRun.result;
    var conflicts = result ? result.conflicts || [] : [];
    if (counts) {
      var totals = { blocking: 0, warning: 0, info: 0 };
      conflicts.forEach(function (conflict) {
        if (totals[conflict.class] === undefined) totals.info += 1;
        else totals[conflict.class] += 1;
      });
      counts.textContent = result && result.counts
        ? M.t("migration-dryrun-xrm-counts",
            "{tables} tables · {rows} rows · {duplicates} duplicates · {rejects} rejects", {
              tables: M.fmtInt(result.counts.tables || 0),
              rows: M.fmtInt(result.counts.rows || 0),
              duplicates: M.fmtInt(result.counts.duplicates || 0),
              rejects: M.fmtInt(result.counts.rejects || 0)
            })
        : M.t("migration-dryrun-counts",
            "{blocking} blocking · {warning} warning · {info} info", {
              blocking: M.fmtInt(totals.blocking),
              warning: M.fmtInt(totals.warning),
              info: M.fmtInt(totals.info)
            });
    }
    if (result && Array.isArray(result.tables) && result.tables.length) {
      result.tables.forEach(function (table) {
        var row = M.el("div", "gb-mig-conflict");
        var pill = M.el("span", "gb-mig-pill", table.decision || "");
        pill.setAttribute("data-class", table.status === "ok" ? "info" : "warning");
        if (table.status === "ok") pill.setAttribute("data-state", "ready");
        row.appendChild(pill);
        var body = M.el("div", null);
        body.appendChild(M.el("div", null, table.table || ""));
        body.appendChild(M.el("span", "gb-mig-sub gb-mig-mono",
          M.t("migration-dryrun-table-meta",
            "{rows} rows · {duplicates} duplicates · checksum {checksum}", {
              rows: M.fmtInt(table.source_rows || 0),
              duplicates: M.fmtInt(table.duplicate_rows || 0),
              checksum: String(table.checksum || "").slice(0, 12)
            })));
        row.appendChild(body);
        if (table.reason) {
          row.appendChild(M.el("span", "gb-mig-sub", table.reason));
        }
        if (table.status !== "ok" && M.mappingReview &&
            typeof M.mappingReview.explainButton === "function") {
          row.appendChild(M.mappingReview.explainButton({ class: "warning" }, "dryrun"));
        }
        host.appendChild(row);
      });
      return;
    }
    if (!conflicts.length) {
      host.appendChild(M.el("div", "gb-mig-empty", result
        ? M.t("migration-dryrun-no-conflicts", "No conflict found.")
        : M.t("migration-dryrun-no-conflicts-yet", "Run a dry run to list the conflicts.")));
      return;
    }
    conflicts.forEach(function (conflict) {
      host.appendChild(conflictRow(conflict));
    });
  }

  function render() {
    setStatePill();
    setBanner();
    renderChangeSummary();
    renderEstimate();
    renderConflicts();
  }

  function ingest(payload) {
    state.dryRun.result = payload || null;
    var ready = payload && (payload.go === true || payload.status === "ready");
    state.dryRun.status = ready ? "ready" : "blocked";
    state.dryRun.mode = "dry-run";
    state.dryRun.kind = payload && payload.kind ? payload.kind : "dry-run";
    state.dryRun.verified = false;
    state.dryRun.mapVersionAtRun = state.mapping.version;
    state.dryRun.snapshotIdAtRun = state.inventory.snapshotId;
    render();
  }

  function planKey() {
    return [state.jobId || "", state.mapping.version == null ? "" : state.mapping.version,
      state.inventory.snapshotId || ""].join("|");
  }

  function run() {
    if (!state.jobId && state.source !== "preview") {
      M.status(M.t("migration-no-job",
        "No migration job selected. Open this console from a job or add ?job=<id> to the address."), "error");
      return Promise.resolve(null);
    }
    state.dryRun.status = "running";
    var run = { generation: ++state.dryRun.runGeneration, plan: planKey(),
      jobId: state.jobId, mapVersion: state.mapping.version, snapshotId: state.inventory.snapshotId };
    setStatePill();
    setBanner();
    var acceptances = Object.keys(state.dryRun.accepted).map(function (key) {
      var parts = key.split("|");
      return { code: parts[0], item: parts[1], reason: state.dryRun.accepted[key] };
    });
    return M.api.dryRun({
      snapshot_id: state.inventory.snapshotId,
      map_version: state.mapping.version,
      acceptances: acceptances
    }).then(function (payload) {
      if (run.generation !== state.dryRun.runGeneration || run.plan !== planKey()) {
        state.dryRun.status = "stale";
        state.dryRun.staleReason = "inputs-changed";
        render();
        M.status(M.t("migration-dryrun-obsolete", "The dry run finished for an older map or snapshot."), "error");
        return null;
      }
      state.dryRun.mapVersionAtRun = run.mapVersion;
      state.dryRun.snapshotIdAtRun = run.snapshotId;
      ingest(payload);
      M.status(M.t("migration-dryrun-done", "Dry run finished: nothing was written to the target."), "ok");
      return payload;
    }).catch(function (error) {
      if (run.generation !== state.dryRun.runGeneration || run.plan !== planKey()) {
        state.dryRun.status = "stale";
        state.dryRun.staleReason = "inputs-changed";
        render();
        return null;
      }
      state.dryRun.status = "none";
      state.dryRun.result = null;
      setStatePill();
      render();
      M.status(M.api.describe(error), "error");
      return null;
    });
  }

  function invalidate(reason) {
    state.dryRun.runGeneration += 1;
    if (!state.dryRun.result && state.dryRun.status !== "running") return;
    state.dryRun.status = "stale";
    state.dryRun.staleReason = reason || "";
    render();
  }

  function download() {
    if (!state.dryRun.result) {
      M.status(M.t("migration-dryrun-download-empty", "Run a dry run before downloading its report."), "error");
      return;
    }
    var url = M.api.reportUrl();
    if (!url) {
      M.status(M.t("migration-dryrun-download-unavailable",
        "This report has no downloadable source in the current mode."), "error");
      return;
    }
    window.GBOpen.external(url);
    M.status(M.t("migration-dryrun-download-started", "The signed report is opening in a new tab."), "ok");
  }

  M.dryRun = {
    run: run,
    invalidate: invalidate,
    ingest: ingest,
    render: render,
    download: download
  };
})(window.GBMigration = window.GBMigration || {});
