"use strict";

/* Migration cutover — freeze, final delta and switch plan.
 *
 * Everything here is read from `GET .../cutover` when the engine answers. While
 * it does not, the freeze card shows the *plan* (cutoff typed by the operator,
 * countdown, "not recorded") and the delta/switch cards stay empty with the
 * reason spelled out — no counter is invented.
 */

(function (namespace) {
  var M = namespace;
  var C = M.cutover;

  var FREEZE_TONES = { none: "pending", scheduled: "running", frozen: "ready", released: "stale" };

  var SWITCH_ROWS = [
    { id: "mail", surfaces: ["mail"] },
    { id: "identity", surfaces: ["identity"] },
    { id: "calendar", surfaces: ["calendar", "contacts"] },
    { id: "files", surfaces: ["files"] },
    { id: "bots", surfaces: ["bots"] }
  ];

  function freezeLabel(state) {
    var key = M.key("cutover", "freeze-state", state || "none");
    if (state === "scheduled") return M.t(key, "Scheduled");
    if (state === "frozen") return M.t(key, "Frozen");
    if (state === "released") return M.t(key, "Released");
    return M.t(key, "Not frozen");
  }

  function switchLabel(value) {
    var name = value || "pending";
    var key = M.key("cutover", "switch-state", name);
    if (name === "done") return M.t(key, "Done");
    if (name === "running") return M.t(key, "Running");
    if (name === "failed") return M.t(key, "Failed");
    return M.t(key, "Not started");
  }

  function renderFreeze() {
    var freeze = C.section("freeze");
    var pill = document.querySelector("[data-cutover-freeze-state]");
    if (pill) {
      var state = freeze.state || "none";
      pill.textContent = freezeLabel(state);
      pill.setAttribute("data-state", FREEZE_TONES[state] || "pending");
    }
    var input = document.querySelector("[data-cutover-cutoff]");
    if (input && input !== document.activeElement) input.value = M.state.cutover.freezeDraft;
    renderCountdown();
  }

  /* Called by the 1 s timer in the mount: only the countdown text is touched. */
  function renderCountdown() {
    var node = document.querySelector("[data-cutover-countdown]");
    if (!node) return;
    var time = C.countdown();
    if (!time.target) {
      node.textContent = M.t("migration-cutover-freeze-countdown-none", "No cutoff is recorded.");
      node.removeAttribute("data-tone");
      return;
    }
    var duration = C.fmtDuration(time.remaining);
    if (time.remaining <= 0) {
      node.textContent = M.t("migration-cutover-freeze-countdown-passed",
        "The cutoff passed {time} ago.", { time: duration });
      node.setAttribute("data-tone", "warn");
      return;
    }
    node.textContent = time.planned
      ? M.t("migration-cutover-freeze-countdown-planned",
        "{time} until the planned cutoff — not recorded yet.", { time: duration })
      : M.t("migration-cutover-freeze-countdown", "{time} until the cutoff.", { time: duration });
    node.removeAttribute("data-tone");
  }

  function renderDelta() {
    var delta = C.section("delta");
    var passes = delta.passes || [];
    var unprocessed = delta.unprocessed;
    var label = document.querySelector("[data-cutover-delta-unprocessed]");
    if (label) {
      if (typeof unprocessed === "number") {
        label.textContent = unprocessed === 0
          ? M.t("migration-cutover-delta-clean",
            "Zero unprocessed items — the final pass is complete.")
          : M.t("migration-cutover-delta-unprocessed",
            "{count} unprocessed items still pending.", { count: M.fmtInt(unprocessed) });
        label.setAttribute("data-tone", unprocessed === 0 ? "ok" : "warn");
      } else {
        label.textContent = "";
        label.removeAttribute("data-tone");
      }
    }

    var host = document.querySelector("[data-cutover-delta-passes]");
    if (host) {
      M.cutover.clearNode(host);
      if (!passes.length) {
        host.appendChild(C.emptyState(M.t("migration-cutover-delta-empty",
          "No final delta pass has run for this job.")));
      } else {
        passes.forEach(function (pass) {
          var row = M.el("div", "gb-mig-row");
          row.appendChild(M.el("span", "gb-mig-name",
            M.t("migration-cutover-delta-pass",
              "Pass {pass} · created {created} · updated {updated} · deleted {deleted}", {
                pass: M.fmtInt(pass.pass || 0),
                created: M.fmtInt(pass.created || 0),
                updated: M.fmtInt(pass.updated || 0),
                deleted: M.fmtInt(pass.deleted || 0)
              })));
          row.appendChild(M.el("span", "gb-mig-num", C.fmtWhen(pass.at)));
          host.appendChild(row);
        });
      }
    }

    var changes = document.querySelector("[data-cutover-delta-changes]");
    if (changes) {
      M.cutover.clearNode(changes);
      var list = delta.changes || [];
      if (!list.length) {
        changes.appendChild(C.emptyState(M.t("migration-cutover-delta-changes-empty",
          "No change has been applied in a final pass.")));
      } else {
        list.slice(0, 40).forEach(function (change) {
          var row = M.el("div", "gb-mig-row");
          row.appendChild(M.el("span", "gb-mig-name", change.item || change.id || ""));
          var pill = C.statusPill("pending");
          pill.textContent = change.action || "";
          row.appendChild(pill);
          changes.appendChild(row);
        });
      }
    }
  }

  function switchRow(entry) {
    var served = null;
    var list = C.section("switch").surfaces || [];
    for (var index = 0; index < list.length; index += 1) {
      if (list[index] && list[index].surface === entry.surfaces[0]) served = list[index];
    }
    var row = M.el("div", "gb-mig-cutover-switch-row");
    row.setAttribute("data-surface", entry.id);
    var head = M.el("div", "gb-mig-cutover-switch-head");
    head.appendChild(M.el("span", "gb-mig-cutover-gate-title", entry.surfaces.map(function (name) {
      return M.surfaceLabel(name);
    }).join(" / ")));
    var pill = C.statusPill(served ? (served.state === "done" ? "done" : served.state || "pending") : "pending");
    pill.textContent = switchLabel(served ? served.state : "pending");
    head.appendChild(pill);
    row.appendChild(head);
    row.appendChild(M.el("p", "gb-mig-cutover-gate-detail",
      M.t(M.key("cutover", "switch", entry.id, "detail"), "")));
    if (served && (served.checks || []).length) {
      row.appendChild(M.el("p", "gb-mig-cutover-gate-evidence",
        M.t("migration-cutover-switch-checks", "{count} checks recorded.", {
          count: M.fmtInt((served.checks || []).length)
        })));
    }
    return row;
  }

  function renderSwitch() {
    var state = C.section("switch");
    var pill = document.querySelector("[data-cutover-switch-state]");
    if (pill) {
      var tone = state.state === "done" ? "done" : state.state === "failed" ? "failed" : "pending";
      pill.textContent = switchLabel(state.state);
      pill.setAttribute("data-state", tone);
    }
    var host = document.querySelector("[data-cutover-switch]");
    if (!host) return;
    M.cutover.clearNode(host);
    if (!C.engine()) {
      host.appendChild(C.emptyState(M.t("migration-cutover-switch-empty",
        "The engine has not started the switch. Nothing can be applied without it.")));
    }
    SWITCH_ROWS.forEach(function (entry) {
      host.appendChild(switchRow(entry));
    });
  }

  function render() {
    renderFreeze();
    renderDelta();
    renderSwitch();
  }

  M.cutoverOps = { render: render, renderCountdown: renderCountdown };
})(window.GBMigration = window.GBMigration || {});
