"use strict";

/* Migration cutover — readiness gate model (#3139).
 *
 * The seven gates of the issue, in order. Three are derived from what this
 * console already knows (snapshot, identity queue, dry run); four are owned by
 * the migration engine and stay "engine required" until it reports them. This
 * module only evaluates — 08b_cutover_state.js owns the state document and
 * 08d_cutover_render_gates.js owns the DOM.
 */

(function (namespace) {
  var M = namespace;

  var GATE_IDS = ["inventory", "map", "dryrun", "freeze", "verification", "rollback", "approvers"];

  function state() {
    return M.state;
  }

  function cutover() {
    return M.cutover || {};
  }

  function payload() {
    return typeof cutover().payload === "function" ? cutover().payload() : {};
  }

  var GATE_ALIASES = {
    map: ["identity"],
    freeze: ["seed"],
    rollback: ["drill"]
  };

  function servedGate(id) {
    var gates = payload().gates || [];
    var wanted = [id].concat(GATE_ALIASES[id] || []);
    for (var index = 0; index < gates.length; index += 1) {
      if (gates[index] && wanted.indexOf(gates[index].id) !== -1) return gates[index];
    }
    return null;
  }

  function inventoryGate() {
    var inventory = state().inventory;
    if (!inventory.snapshotId || !inventory.loadedAt) {
      return {
        state: "blocked",
        evidence: M.t("migration-cutover-gate-evidence-inventory-missing",
          "No inventory snapshot is loaded in this console yet.")
      };
    }
    return {
      state: "ready",
      evidence: M.t("migration-cutover-gate-evidence-inventory",
        "Snapshot {snapshot} loaded {at}.", {
          snapshot: inventory.snapshotId,
          at: cutover().fmtWhen(inventory.loadedAt)
        })
    };
  }

  function identityGate() {
    var mapping = state().mapping;
    var unmatched = Number(mapping.unmatchedCount || 0);
    var notes = [];
    if (unmatched > 0) {
      notes.push(M.t("migration-cutover-gate-evidence-identity",
        "{count} source users still need a decision.", { count: M.fmtInt(unmatched) }));
    }
    if (mapping.version === null || mapping.version === undefined) {
      notes.push(M.t("migration-cutover-gate-evidence-identity-unsaved",
        "The identity map has never been saved."));
    }
    if (mapping.dirty) {
      notes.push(M.t("migration-cutover-gate-evidence-identity-dirty",
        "The identity map has unsaved changes."));
    }
    if (notes.length) return { state: "blocked", evidence: notes.join(" ") };
    return {
      state: "ready",
      evidence: M.t("migration-cutover-gate-evidence-identity-ready",
        "Every source user is mapped or skipped with a reason.")
    };
  }

  function blockingConflicts() {
    var dryRun = state().dryRun;
    var result = dryRun && dryRun.result;
    var conflicts = (result && result.conflicts) || [];
    return conflicts.filter(function (conflict) {
      return conflict && conflict.class === "blocking" && !conflict.accepted;
    }).length;
  }

  function dryRunGate() {
    var status = state().dryRun ? state().dryRun.status : "none";
    if (status === "ready") {
      return {
        state: "ready",
        evidence: M.t("migration-cutover-gate-evidence-dryrun-ready", "The dry run reported Go.")
      };
    }
    if (status === "stale") {
      return {
        state: "blocked",
        evidence: M.t("migration-cutover-gate-evidence-dryrun-stale",
          "The dry run is out of date; run it again against the saved map.")
      };
    }
    if (status === "blocked") {
      return {
        state: "blocked",
        evidence: M.t("migration-cutover-gate-evidence-dryrun-blocking",
          "The dry run reported {count} blocking conflicts.", { count: M.fmtInt(blockingConflicts()) })
      };
    }
    return {
      state: "blocked",
      evidence: M.t("migration-cutover-gate-evidence-dryrun-none",
        "No dry run has been executed for this map.")
    };
  }

  var CONSOLE_GATES = {
    inventory: inventoryGate,
    map: identityGate,
    dryrun: dryRunGate
  };

  function evaluate(id) {
    var served = servedGate(id);
    if (served && served.state) {
      return {
        id: id,
        state: served.state === "skipped" ? "skipped" : served.state,
        evidence: served.evidence || M.t("migration-cutover-gate-evidence-engine",
          "Reported by the migration engine."),
        owner: served.owner || ""
      };
    }
    if (CONSOLE_GATES[id]) {
      var derived = CONSOLE_GATES[id]();
      return { id: id, state: derived.state, evidence: derived.evidence, owner: "console" };
    }
    var engine = typeof cutover().engine === "function" && cutover().engine();
    return {
      id: id,
      state: "unknown",
      evidence: engine
        ? M.t("migration-cutover-gate-evidence-engine-missing",
          "The engine has not reported this gate for the job.")
        : M.t("migration-cutover-gate-evidence-no-engine",
          "The migration engine is not available, so this gate cannot be evaluated."),
      owner: "engine"
    };
  }

  function gates() {
    return GATE_IDS.map(evaluate);
  }

  function verdict() {
    var rows = gates();
    var ready = rows.filter(function (gate) { return gate.state === "ready"; }).length;
    var blocked = rows.filter(function (gate) { return gate.state === "blocked"; }).length;
    var unknown = rows.filter(function (gate) { return gate.state === "unknown"; }).length;
    return {
      rows: rows,
      ready: ready,
      blocked: blocked,
      unknown: unknown,
      total: rows.length,
      state: ready === rows.length ? "ready" : "blocked",
      waiting: ready !== rows.length && blocked === 0
    };
  }

  M.cutoverGatesModel = {
    GATE_IDS: GATE_IDS,
    gates: gates,
    verdict: verdict,
    blockingConflicts: blockingConflicts
  };
})(window.GBMigration = window.GBMigration || {});
