"use strict";

/* Migration cutover — readiness verdict, gate list and four-eyes approval.
 *
 * Read-only with respect to the server: the gates are rendered from the engine
 * document when it exists and from this console's own state (snapshot, identity
 * queue, dry-run verdict) when a gate is derivable. A gate the engine owns and
 * has not reported stays "engine required" — never a green tick.
 */

(function (namespace) {
  var M = namespace;
  var C = M.cutover;

  function gateTone(state) {
    if (state === "ready") return "ready";
    if (state === "blocked") return "blocked";
    if (state === "skipped") return "stale";
    return "pending";
  }

  /* English fallbacks for the gate names: the catalogue carries the translated
   * text, this map keeps the list readable if a key is missing. */
  var GATE_TEXT = {
    inventory: ["Inventory complete",
      "Every surface has a timestamped snapshot and none is waiting for a rescan."],
    identity: ["Identity map complete",
      "Every source principal is mapped or skipped with a written reason."],
    dryrun: ["Dry run clean",
      "No blocking conflict remains, or each exception carries an approver signature."],
    seed: ["Seed complete",
      "The seed pass finished and dead letters stay under the approved threshold."],
    verification: ["Verification sample passed",
      "Counts, checksums, opens and permissions were sampled on the target."],
    drill: ["Rollback drill passed",
      "A rehearsal of this job type restored routing inside the window."],
    approvers: ["Two approvers available",
      "Two distinct SuperAdmins reviewed the evidence and signed."]
  };

  function gateText(id, part) {
    var entry = GATE_TEXT[id] || [id, ""];
    return part === "detail" ? entry[1] : entry[0];
  }

  function gateLabel(state) {
    var key = M.key("cutover", "gate-state", state);
    if (state === "ready") return M.t(key, "Ready");
    if (state === "blocked") return M.t(key, "Blocked");
    if (state === "skipped") return M.t(key, "Skipped");
    return M.t(key, "Engine required");
  }

  function renderVerdict() {
    var check = C.verdict();
    var pill = document.querySelector("[data-cutover-verdict]");
    if (pill) {
      pill.textContent = check.state === "ready"
        ? M.t("migration-cutover-verdict-ready", "Ready to cut over")
        : M.t("migration-cutover-verdict-blocked", "Cutover blocked");
      pill.setAttribute("data-state", check.state === "ready" ? "ready" : "blocked");
    }
    var summary = document.querySelector("[data-cutover-summary]");
    if (summary) {
      summary.textContent = M.t("migration-cutover-verdict-summary",
        "{ready} of {total} readiness gates are ready.", {
          ready: M.fmtInt(check.ready),
          total: M.fmtInt(check.total)
        });
    }
    var hint = document.querySelector("[data-cutover-hint]");
    if (hint) {
      if (check.state === "ready") {
        hint.textContent = M.t("migration-cutover-verdict-ready-hint",
          "Every gate is satisfied. Request the second approval, then schedule the freeze.");
      } else if (check.waiting) {
        hint.textContent = M.t("migration-cutover-verdict-unknown-hint",
          "Gates the engine owns cannot be claimed here. Cutover stays blocked until the engine reports them.");
      } else {
        hint.textContent = M.t("migration-cutover-verdict-blocked-hint",
          "Resolve every blocking gate before asking for approval. One unresolved gate keeps the cutover blocked.");
      }
    }
  }

  function renderGates() {
    var host = document.querySelector("[data-cutover-gates]");
    if (!host) return;
    M.cutover.clearNode(host);
    C.gates().forEach(function (gate, index) {
      var row = M.el("div", "gb-mig-cutover-gate");
      row.setAttribute("data-gate", gate.id);
      row.setAttribute("data-state", gate.state);

      var head = M.el("div", "gb-mig-cutover-gate-head");
      var mark = M.el("span", "gb-mig-cutover-gate-mark", String(index + 1));
      mark.setAttribute("aria-hidden", "true");
      head.appendChild(mark);
      head.appendChild(M.el("span", "gb-mig-cutover-gate-title",
        M.t(M.key("cutover", "gate", gate.id), gateText(gate.id, "label"))));
      var pill = C.statusPill(gateTone(gate.state));
      pill.textContent = gateLabel(gate.state);
      head.appendChild(pill);

      row.appendChild(head);
      row.appendChild(M.el("p", "gb-mig-cutover-gate-detail",
        M.t(M.key("cutover", "gate", gate.id, "detail"), gateText(gate.id, "detail"))));
      row.appendChild(M.el("p", "gb-mig-cutover-gate-evidence", gate.evidence));
      host.appendChild(row);
    });
  }

  function renderApprovalList() {
    var host = document.querySelector("[data-cutover-approval-list]");
    if (!host) return;
    M.cutover.clearNode(host);
    var approval = C.approvals();
    if (!approval.list.length) {
      host.appendChild(C.emptyState(M.t("migration-cutover-approval-empty",
        "No approval is recorded for this job.")));
      return;
    }
    approval.list.forEach(function (entry) {
      var row = M.el("div", "gb-mig-row gb-mig-cutover-approval-row");
      row.appendChild(M.el("span", "gb-mig-name",
        M.t("migration-cutover-approval-row", "{actor} · {role} · {at}", {
          actor: entry.approver || M.pick(entry, ["actor", "user"], ""),
          role: entry.role || "",
          at: C.fmtWhen(entry.at || entry.created_at)
        })));
      var pill = C.statusPill(entry.decision === "rejected" ? "failed" : "ready");
      pill.textContent = entry.decision === "rejected"
        ? M.t("migration-cutover-approval-rejected", "Rejected")
        : M.t("migration-cutover-approval-approved", "Approved");
      row.appendChild(pill);
      host.appendChild(row);
    });
  }

  function renderApproval() {
    var approval = C.approvals();
    var count = document.querySelector("[data-cutover-approval-count]");
    if (count) {
      count.textContent = M.t("migration-cutover-approval-count",
        "{have} of {need} approvals recorded", {
          have: M.fmtInt(approval.have),
          need: M.fmtInt(approval.need)
        });
    }
    var note = document.querySelector("[data-cutover-approval-note]");
    if (note && note !== document.activeElement) note.value = approval.note;
    renderApprovalList();
  }

  function render() {
    renderVerdict();
    renderGates();
    renderApproval();
  }

  M.cutoverGates = { render: render, renderVerdict: renderVerdict };
})(window.GBMigration = window.GBMigration || {});
