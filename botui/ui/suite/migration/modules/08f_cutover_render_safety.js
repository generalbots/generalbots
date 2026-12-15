"use strict";

/* Migration cutover — verification, rollback, decommission and the coexistence
 * handoff. Every row states where its evidence comes from; nothing is rendered
 * unless the engine document carries it.
 */

(function (namespace) {
  var M = namespace;
  var C = M.cutover;

  function row(label, evidence, tone) {
    var node = M.el("div", "gb-mig-cutover-check");
    node.appendChild(M.el("span", "gb-mig-cutover-gate-title", label));
    var pill = C.statusPill(tone || "pending");
    pill.textContent = evidence || M.t("migration-cutover-verify-missing", "Not reported");
    node.appendChild(pill);
    return node;
  }

  function verificationState(verification) {
    if (verification.state === "passed") return { tone: "ready", key: "passed", text: "Passed" };
    if (verification.state === "failed") return { tone: "blocked", key: "failed", text: "Failed" };
    if (verification.state === "running") return { tone: "running", key: "running", text: "Running" };
    return { tone: "pending", key: "none", text: "Not verified" };
  }

  function renderVerification() {
    var verification = C.section("verification");
    var state = verificationState(verification);
    var pill = document.querySelector("[data-cutover-verify-state]");
    if (pill) {
      pill.textContent = M.t(M.key("cutover", "verify-state", state.key), state.text);
      pill.setAttribute("data-state", state.tone);
    }
    var host = document.querySelector("[data-cutover-verify]");
    if (!host) return;
    M.cutover.clearNode(host);

    if (!C.engine()) {
      host.appendChild(C.emptyState(M.t("migration-cutover-verify-empty",
        "The engine has not produced a verification report for this job.")));
    }

    var counts = verification.counts || [];
    if (counts.length) {
      var table = M.el("div", "gb-mig-cutover-table");
      var head = M.el("div", "gb-mig-row gb-mig-cutover-table-head");
      head.appendChild(M.el("span", "gb-mig-name", M.t("migration-cutover-verify-surface", "Surface")));
      head.appendChild(M.el("span", "gb-mig-num", M.t("migration-cutover-verify-source", "Source")));
      head.appendChild(M.el("span", "gb-mig-num", M.t("migration-cutover-verify-target", "Target")));
      table.appendChild(head);
      counts.forEach(function (entry) {
        var line = M.el("div", "gb-mig-row");
        line.appendChild(M.el("span", "gb-mig-name", M.surfaceLabel(entry.surface)));
        line.appendChild(M.el("span", "gb-mig-num", M.fmtInt(entry.source)));
        var target = M.el("span", "gb-mig-num", M.fmtInt(entry.target));
        target.setAttribute("data-tone", Number(entry.source) === Number(entry.target) ? "ok" : "danger");
        line.appendChild(target);
        table.appendChild(line);
      });
      host.appendChild(table);
    } else {
      host.appendChild(row(M.t("migration-cutover-verify-counts", "Counts per surface"),
        M.t("migration-cutover-verify-missing", "Not reported")));
    }

    var checksums = verification.checksums || {};
    host.appendChild(row(
      M.t("migration-cutover-verify-checksums", "Checksums — files and message sample"),
      checksums.sampled !== undefined
        ? M.t("migration-cutover-verify-checksums-row", "{sampled} sampled · {matched} matched", {
          sampled: M.fmtInt(checksums.sampled),
          matched: M.fmtInt(checksums.matched || 0)
        })
        : M.t("migration-cutover-verify-missing", "Not reported"),
      checksums.mismatched ? "blocked" : checksums.sampled !== undefined ? "ready" : "pending"
    ));

    var opens = verification.opens || [];
    host.appendChild(row(
      M.t("migration-cutover-verify-opens", "Opens — mail, attachment, event, contact, file, KB doc, bot chat"),
      opens.length
        ? M.t("migration-cutover-verify-opens-row", "{count} samples opened on the target", {
          count: M.fmtInt(opens.length)
        })
        : M.t("migration-cutover-verify-missing", "Not reported"),
      opens.length ? "ready" : "pending"
    ));

    var permissions = verification.permissions || {};
    var permissionText = M.t("migration-cutover-verify-missing", "Not reported");
    var permissionTone = "pending";
    if (permissions.second_user !== undefined) {
      permissionText = M.t("migration-cutover-verify-permissions-row",
        "Second user {allowed} · guest {denied}", {
          allowed: permissions.second_user ? M.t("migration-cutover-verify-allowed", "allowed")
            : M.t("migration-cutover-verify-denied", "denied"),
          denied: permissions.guest ? M.t("migration-cutover-verify-allowed", "allowed")
            : M.t("migration-cutover-verify-denied", "denied")
        });
      permissionTone = permissions.second_user && !permissions.guest ? "ready" : "blocked";
    }
    host.appendChild(row(
      M.t("migration-cutover-verify-permissions", "Permissions — second user and guest"),
      permissionText, permissionTone));

    var report = verification.report || {};
    host.appendChild(row(
      M.t("migration-cutover-verify-report", "Signed report"),
      report.hash
        ? M.t("migration-cutover-verify-report-hash", "Hash {hash} · signed {at}", {
          hash: String(report.hash).slice(0, 16),
          at: C.fmtWhen(report.signed_at)
        })
        : M.t("migration-cutover-verify-report-unsigned", "Not signed yet."),
      report.hash ? "ready" : "pending"
    ));

    var exceptions = verification.exceptions || [];
    if (exceptions.length) {
      host.appendChild(C.emptyState(M.t("migration-cutover-verify-exceptions",
        "Accepted gaps: {count}. Each needs an owner and an expiry.", {
          count: M.fmtInt(exceptions.length)
        })));
    }
  }

  function renderRollbackImpact() {
    var host = document.querySelector("[data-cutover-rollback-impact]");
    if (!host) return;
    C.clearNode(host);
    var impact = C.section("rollback_impact");
    if (M.state.cutover.impactJobId !== M.state.jobId || !impact.assessed_at) {
      host.appendChild(C.emptyState(M.t("migration-rollback-impact-unavailable",
        "No post-cutover assessment is available for this job.")));
      return;
    }

    host.appendChild(M.el("p", "gb-mig-note", M.t("migration-rollback-impact-assessed",
      "Cutover: {cutover} · Read-only report generated: {assessed}.", {
        cutover: C.fmtWhen(impact.cutover_at),
        assessed: C.fmtWhen(impact.assessed_at)
      })));
    var deadline = Date.parse(C.section("rollback").deadline || "");
    if (Number.isFinite(deadline) && deadline <= Date.now()) {
      host.appendChild(M.el("p", "gb-mig-note", M.t("migration-rollback-impact-expired",
        "The recorded recovery deadline has passed.")));
    }
    if (impact.coverage !== "complete") {
      host.appendChild(M.el("p", "gb-mig-note", M.t("migration-rollback-impact-unknown",
        "Record changes cannot be verified. The migration administrator must review both systems before choosing a recovery plan.")));
    }
    if (Array.isArray(impact.surfaces) && impact.surfaces.length) {
      var list = M.el("ul", "gb-mig-cutover-list");
      impact.surfaces.forEach(function (surface) {
        list.appendChild(M.el("li", "gb-mig-cutover-list-item",
          M.t(M.key("surface", surface), surface)));
      });
      host.appendChild(list);
    }
    var counts = impact.counts || {};
    if (impact.coverage === "complete") {
      [
        ["destination_only", "migration-rollback-impact-destination", "Changed only at the destination"],
        ["source_only", "migration-rollback-impact-source", "Changed only at the source"],
        ["conflicts", "migration-rollback-impact-conflicts", "Changed on both sides. Review required"],
        ["unchanged", "migration-rollback-impact-unchanged", "Unchanged"]
      ].forEach(function (group) {
        if (!Number.isSafeInteger(counts[group[0]]) || counts[group[0]] < 0) return;
        host.appendChild(row(M.t(group[1], group[2]), M.fmtInt(counts[group[0]]),
          group[0] === "conflicts" && counts[group[0]] ? "blocked" : "pending"));
      });
    }
  }

  function renderRollback() {
    renderRollbackImpact();
    var rollback = C.section("rollback");
    var hours = Number(rollback.window_hours || 72);
    var pill = document.querySelector("[data-cutover-rollback-state]");
    if (pill) {
      pill.textContent = rollback.armed
        ? M.t("migration-cutover-rollback-armed", "Armed")
        : M.t("migration-cutover-rollback-not-armed", "Not armed");
      pill.setAttribute("data-state", rollback.armed ? "ready" : "pending");
    }
    var windowNode = document.querySelector("[data-cutover-rollback-window]");
    if (windowNode) {
      windowNode.textContent = rollback.armed && rollback.deadline
        ? M.t("migration-cutover-rollback-deadline", "{window} window · undo available until {at}", {
          window: C.fmtDuration(hours * 3600000),
          at: C.fmtWhen(rollback.deadline)
        })
        : M.t("migration-cutover-rollback-window", "{window} window", {
          window: C.fmtDuration(hours * 3600000)
        });
    }

    var host = document.querySelector("[data-cutover-rollback-drill]");
    if (!host) return;
    M.cutover.clearNode(host);
    var drill = rollback.drill || {};
    host.appendChild(row(
      M.t("migration-cutover-rollback-drill", "Rollback drill"),
      drill.state === "passed" && drill.at
        ? M.t("migration-cutover-rollback-drill-row", "{at} · measured RTO {rto}", {
          at: C.fmtWhen(drill.at),
          rto: C.fmtDuration(Number(drill.rto_minutes || 0) * 60000)
        })
        : M.t("migration-cutover-rollback-drill-none", "No rehearsal is recorded for this job type."),
      drill.state === "passed" ? "ready" : "pending"
    ));
    if (rollback.last && rollback.last.at) {
      host.appendChild(row(
        M.t("migration-cutover-rollback-last-label", "Last rollback"),
        M.t("migration-cutover-rollback-last", "{at} by {actor}", {
          at: C.fmtWhen(rollback.last.at),
          actor: rollback.last.actor || ""
        }),
        "stale"
      ));
    }
  }

  function renderDecommission() {
    var decommission = C.section("decommission");
    var host = document.querySelector("[data-cutover-decommission]");
    if (!host) return;
    M.cutover.clearNode(host);
    var list = M.el("ul", "gb-mig-cutover-list");
    [["source", "Source connection and its stored credentials"],
      ["staging", "Target staging data and the transfer ledger"],
      ["keep", "Kept: the migrated data and the signed reports"]].forEach(function (item) {
      var key = M.key("cutover", "decommission-item", item[0]);
      var node = M.el("li", "gb-mig-cutover-list-item", M.t(key, item[1]));
      node.setAttribute("data-tone", item[0] === "keep" ? "ok" : "warn");
      list.appendChild(node);
    });
    host.appendChild(list);
    if (decommission.retention_days) {
      host.appendChild(C.emptyState(M.t("migration-cutover-decommission-retention",
        "Retention {window} before archiving is allowed.", {
          window: C.fmtDuration(Number(decommission.retention_days) * 86400000)
        })));
    }
  }

  function renderCoexistence() {
    var coexistence = C.section("coexistence");
    var job = document.querySelector("[data-cutover-job]");
    if (job) {
      job.textContent = M.state.jobId
        ? M.t("migration-cutover-coexist-job", "Job context: {job}", { job: M.state.jobId })
        : M.t("migration-cutover-coexist-no-job", "No job is selected, so the handoff carries no context.");
    }
    var link = document.querySelector("[data-cutover-integrations]");
    if (link) {
      var slot = link.parentNode ? link.parentNode.querySelector("[data-cutover-last-import]") : null;
      if (!slot && coexistence.last_import_at) {
        slot = M.el("p", "gb-mig-note");
        slot.setAttribute("data-cutover-last-import", "");
        if (link.parentNode) link.parentNode.appendChild(slot);
      }
      if (slot) {
        slot.textContent = M.t("migration-cutover-coexist-last-import",
          "Last scheduled import {at} · {count} files", {
            at: C.fmtWhen(coexistence.last_import_at),
            count: M.fmtInt(coexistence.last_import_files || 0)
          });
      }
    }
  }

  function render() {
    renderVerification();
    renderRollback();
    renderDecommission();
    renderCoexistence();
  }

  M.cutoverSafety = { render: render };
})(window.GBMigration = window.GBMigration || {});
