"use strict";

/* Migration cutover — state, approvals and calendar maths (#3139).
 *
 * Owns the engine document, the freeze countdown and the decision of whether an
 * action may run. The seven readiness gates live in 08b2_cutover_gates.js and
 * are re-exported here so the render modules keep one entry point (`M.cutover`).
 * Cutover is never reported ready while a gate is unresolved — criterion 1.
 */

(function (namespace) {
  var M = namespace;
  var state = M.state;

  state.cutover = state.cutover || {
    status: "idle",
    error: null,
    payload: null,
    approvalNote: "",
    freezeDraft: "",
    rollbackReason: "",
    rollbackConfirm: "",
    archiveConfirm: "",
    busy: ""
  };

  function engine() {
    return state.cutover.status === "loaded";
  }

  /* `?job=<uuid>` is the console's documented deep link (01_state.js leaves
   * jobId null and 06_events only adopts the first job the list returns). Read
   * it here so opening the cutover from a job link targets that job. */
  function jobFromLocation() {
    try {
      var params = new URLSearchParams(window.location.search || "");
      var id = params.get("job") || "";
      return /^[0-9a-f-]{36}$/i.test(id) ? id : "";
    } catch (error) {
      return "";
    }
  }

  if (!state.jobId) state.jobId = jobFromLocation();

  function payload() {
    return state.cutover.payload || {};
  }

  function section(name) {
    var value = payload()[name];
    return value && typeof value === "object" ? value : {};
  }

  function ingest(document) {
    state.cutover.payload = document || null;
    state.cutover.status = "loaded";
    state.cutover.error = null;
    var freeze = section("freeze");
    if (freeze.cutoff_at) state.cutover.freezeDraft = String(freeze.cutoff_at).slice(0, 16);
  }

  function fail(error) {
    state.cutover.payload = null;
    state.cutover.error = error || null;
    state.cutover.status = error && error.code === "engine_unavailable" ? "engine_missing" : "error";
  }

  /* --- dates ----------------------------------------------------------- */

  function fmtWhen(value) {
    var ms = Date.parse(value || "");
    if (!isFinite(ms)) return "—";
    var locale = document.documentElement.lang || "en";
    try {
      return new Intl.DateTimeFormat(locale, { dateStyle: "medium", timeStyle: "short" }).format(new Date(ms));
    } catch (error) {
      return new Date(ms).toISOString();
    }
  }

  /* Localised duration ("12 hr 04 min"), no hardcoded unit letters. */
  function fmtDuration(ms) {
    var minutes = Math.max(0, Math.round(Math.abs(ms) / 60000));
    var hours = Math.floor(minutes / 60);
    var rest = minutes % 60;
    var locale = document.documentElement.lang || "en";
    var parts = [];
    function unit(value, name) {
      try {
        return new Intl.NumberFormat(locale, { style: "unit", unit: name, unitDisplay: "short" }).format(value);
      } catch (error) {
        return String(value) + name.charAt(0);
      }
    }
    if (hours) parts.push(unit(hours, "hour"));
    if (rest || !hours) parts.push(unit(rest, "minute"));
    return parts.join(" ");
  }

  /* Freeze countdown. A cutoff typed by the operator is a *plan*: it is shown,
   * counted down and explicitly not recorded while the engine is absent. */
  function countdown() {
    var freeze = section("freeze");
    var recorded = freeze.cutoff_at || null;
    var draft = state.cutover.freezeDraft || "";
    var iso = recorded || draft;
    var target = iso ? Date.parse(iso) : NaN;
    var planned = !recorded && Boolean(draft);
    if (!isFinite(target)) {
      return { planned: false, recorded: false, target: null, remaining: 0 };
    }
    var remaining = target - Date.now();
    return {
      planned: planned,
      recorded: Boolean(recorded),
      state: freeze.state || "none",
      target: target,
      remaining: remaining
    };
  }

  /* --- approvals ------------------------------------------------------- */

  function approvals() {
    var list = Array.isArray(payload().approvals) ? payload().approvals : [];
    var need = Number(payload().approvals_required || 2);
    return {
      list: list,
      need: need,
      have: list.length,
      complete: list.length >= need,
      note: state.cutover.approvalNote || ""
    };
  }

  /* --- action availability --------------------------------------------- */

  function blockedReason(check) {
    return M.t("migration-cutover-blocked-reason",
      "{count} readiness gate(s) are unresolved.",
      { count: M.fmtInt(check.blocked + check.unknown) });
  }

  function whyDisabled(action) {
    if (!engine()) {
      return M.t("migration-cutover-requires-engine",
        "This step is recorded by the migration engine, which is not available on this server.");
    }
    var check = gateModel.verdict ? gateModel.verdict() : { state: "blocked", blocked: 0, unknown: 0 };
    if (action === "freeze" && check.state !== "ready" && check.blocked > 0) {
      return blockedReason(check);
    }
    if (action === "approve" && check.state !== "ready") {
      return blockedReason(check);
    }
    if (action === "switch" && !approvals().complete) {
      return M.t("migration-cutover-switch-needs-approval",
        "Two approvers must sign before the switch plan can be applied.");
    }
    if (action === "switch" && check.state !== "ready") {
      return blockedReason(check);
    }
    if (action === "verify" && section("switch").state !== "done") {
      return M.t("migration-cutover-verify-needs-switch",
        "Verification starts after the switch reported every surface as done.");
    }
    if (action === "rollback" && !section("rollback").armed) {
      return M.t("migration-cutover-rollback-not-armed-hint",
        "No rollback window is armed for this job.");
    }
    if (action === "decommission") {
      var report = section("verification").report;
      if (!section("decommission").available || !(report && report.hash)) {
        return M.t("migration-cutover-decommission-unavailable",
          "Not available while the cutover is open.");
      }
    }
    return "";
  }

  function enabled(action) {
    return whyDisabled(action) === "";
  }

  function busy(name) {
    state.cutover.busy = name || "";
    if (M.cutoverMount && typeof M.cutoverMount.render === "function") M.cutoverMount.render();
  }

  /* Shared small builders so the three render modules stay consistent. */
  function statusPill(tone) {
    var node = M.el("span", "gb-mig-pill");
    node.setAttribute("data-state", tone || "pending");
    return node;
  }

  function emptyState(text) {
    return M.el("p", "gb-mig-empty", text);
  }

  function clearNode(node) {
    if (!node) return;
    while (node.firstChild) node.removeChild(node.firstChild);
  }

  var gateModel = M.cutoverGatesModel || {};

  M.cutover = {
    GATE_IDS: gateModel.GATE_IDS || [],
    ingest: ingest,
    fail: fail,
    engine: engine,
    payload: payload,
    section: section,
    gates: function () { return gateModel.gates ? gateModel.gates() : []; },
    verdict: function () {
      return gateModel.verdict ? gateModel.verdict() : { rows: [], ready: 0, blocked: 0, unknown: 0, total: 0, state: "blocked", waiting: true };
    },
    approvals: approvals,
    countdown: countdown,
    enabled: enabled,
    whyDisabled: whyDisabled,
    busy: busy,
    fmtWhen: fmtWhen,
    fmtDuration: fmtDuration,
    statusPill: statusPill,
    emptyState: emptyState,
    clearNode: clearNode
  };
})(window.GBMigration = window.GBMigration || {});
