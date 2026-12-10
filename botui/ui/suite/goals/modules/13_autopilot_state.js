// #3227 — the Autopilot state machine of the key results (pure model).
//
// The state of a key result is read from the goal-run API and never from the
// key result's own status column: `manual` (no run), `running`, `paused`,
// `failed` and `done` map one-to-one onto the five `goal_runs.status` values
// the API emits (`running`, `paused`, `failed`, `completed`, `stopped`), with
// an unknown value degrading to `manual` plus a warning.
//
// A key result and its run are paired by two provable joins, in this order:
//   1. `run.key_result_id` / `run.key_result` / `run.kr_id`, when the API
//      reports the binding (a newer payload may);
//   2. the run's `target_value`, which `RUN_COLUMNS` reads from the key result
//      the run is joined to — accepted only when exactly one key result of the
//      objective carries that target, so an ambiguous target never claims a
//      state. Everything else stays `manual`.
// Nothing is guessed: a key result with no bound run is `manual`, and the run
// list itself is still shown in the Runs tab.
(function (app) {
  "use strict";

  const { state, t } = app;

  const ACTIVE_ORDER = ["running", "paused", "failed"];
  const STATES = ["manual", "running", "paused", "failed", "done"];
  const API_STATUS_STATE = {
    running: "running",
    paused: "paused",
    failed: "failed",
    completed: "done",
    stopped: "manual",
  };
  // Catalogue keys per state, kept literal so the i18n gate can resolve them.
  const STATE_KEYS = {
    manual: "goals-autopilot-state-manual",
    running: "goals-autopilot-state-running",
    paused: "goals-autopilot-state-paused",
    failed: "goals-autopilot-state-failed",
    done: "goals-autopilot-state-done",
  };
  const HINT_KEYS = {
    manual: "goals-autopilot-manual-hint",
    running: "goals-autopilot-running-hint",
    paused: "goals-autopilot-paused-hint",
    failed: "goals-autopilot-failed-hint",
    done: "goals-autopilot-done-hint",
  };
  const REASON_KEYS = {
    paused: "goals-autopilot-reason-owner",
    stopped: "goals-autopilot-reason-stopped",
    failure_limit: "goals-autopilot-reason-failure",
    program_failed: "goals-autopilot-reason-failure",
    run_timeout: "goals-autopilot-reason-failure",
    objective_archived: "goals-autopilot-reason-archived",
    checkpoint_budget: "goals-autopilot-reason-budget",
  };
  const warned = [];

  // gbT with a guaranteed non-empty answer: an empty catalogue value, a missing
  // key or a throwing translator falls back to the English default, so a badge
  // can never render `aria-label=""` (#3227 UAT, "UAT3218 picker goal").
  function translate(key, fallback, params) {
    let value = "";
    try {
      value = typeof t === "function" ? t(key, fallback, params) : "";
    } catch (error) {
      value = "";
    }
    const text = value == null ? "" : String(value).trim();
    if (text && text !== key) return text;
    return fallback == null ? "" : String(fallback);
  }

  // ------------------------------------------------------------- the mapping

  function stateLabel(stateName) {
    return translate(STATE_KEYS[stateName] || STATE_KEYS.manual, defaultLabel(stateName)) ||
      defaultLabel(stateName);
  }

  function defaultLabel(stateName) {
    return {
      manual: "Manual",
      running: "Running",
      paused: "Paused",
      failed: "Failed",
      done: "Done",
    }[stateName] || "Manual";
  }

  function stateHint(stateName) {
    return translate(HINT_KEYS[stateName] || HINT_KEYS.manual, defaultHint(stateName));
  }

  function defaultHint(stateName) {
    return {
      manual: "Human check-ins only.",
      running: "AutoTask bound and executing.",
      paused: "Paused by the owner, a failure budget or a kill switch.",
      failed: "The last run failed or the program is stale.",
      done: "Target reached.",
    }[stateName] || "";
  }

  // One run -> one state. The API may expose a derived `autopilot_state`
  // (#3222: a failure-limit pause stays `status: paused` but is a ⚠ failure);
  // it is used only when it maps to a known state, never guessed.
  function autopilotState(run) {
    if (!run || typeof run !== "object") {
      return { state: "manual", rawStatus: "", warning: "no_run" };
    }
    const raw = String(run.status == null ? "" : run.status).trim().toLowerCase();
    const derived = String(run.autopilot_state == null ? "" : run.autopilot_state)
      .trim()
      .toLowerCase();
    if (!raw && !derived) {
      return { state: "manual", rawStatus: "", warning: "missing_status" };
    }
    const source = API_STATUS_STATE[derived] ? derived : raw;
    const mapped = API_STATUS_STATE[source];
    if (!mapped) {
      return {
        state: "manual",
        rawStatus: raw,
        warning: 'unknown_status:"' + raw + '"',
      };
    }
    return { state: mapped, rawStatus: raw, warning: "" };
  }

  function warnUnknown(info, run) {
    if (!info.warning || info.warning === "no_run") return;
    const key = (run && run.id ? run.id : "?") + "|" + info.warning;
    if (warned.indexOf(key) !== -1) return;
    warned.push(key);
    const message = "[goals] autopilot: " + info.warning + " for run " + (run && run.id);
    if (typeof console !== "undefined" && console.warn) console.warn(message);
  }

  // ------------------------------------------------------- key result binding

  function targetKey(value) {
    if (value === null || value === undefined || value === "") return "";
    const number = Number(value);
    return Number.isFinite(number) ? String(number) : String(value).trim();
  }

  function explicitKeyResultId(run) {
    return (run && (run.key_result_id || run.key_result || run.kr_id)) || "";
  }

  function pickRun(runs) {
    if (!Array.isArray(runs) || runs.length === 0) return null;
    for (let i = 0; i < ACTIVE_ORDER.length; i += 1) {
      const active = runs.find((run) => String(run && run.status) === ACTIVE_ORDER[i]);
      if (active) return active;
    }
    return runs[0];
  }

  // Returns { [keyResultId]: { run, strategy } } for one objective.
  function bindRuns(keyResults, runs) {
    const byKr = {};
    const list = Array.isArray(runs) ? runs : [];
    const krs = Array.isArray(keyResults) ? keyResults : [];
    const targetCount = {};
    krs.forEach((kr) => {
      const key = targetKey(kr && kr.target_value);
      if (key) targetCount[key] = (targetCount[key] || 0) + 1;
    });

    const claimed = [];
    list.forEach((run) => {
      const id = explicitKeyResultId(run);
      if (!id || byKr[id] || !krs.some((kr) => kr.id === id)) return;
      byKr[id] = { run: run, strategy: "id" };
      claimed.push(run);
    });

    krs.forEach((kr) => {
      if (!kr || byKr[kr.id]) return;
      const key = targetKey(kr.target_value);
      if (!key || targetCount[key] !== 1) return;
      const candidates = list.filter(
        (run) => claimed.indexOf(run) === -1 && targetKey(run.target_value) === key,
      );
      const run = pickRun(candidates);
      if (!run) return;
      byKr[kr.id] = { run: run, strategy: "target" };
      claimed.push(run);
    });
    return byKr;
  }

  function byKrMap() {
    if (!state.autopilot) state.autopilot = { byKr: {}, warnings: [] };
    if (!state.autopilot.byKr) state.autopilot.byKr = {};
    return state.autopilot.byKr;
  }

  // Binds the selected objective's key results against its cached runs.
  function bindForObjective(objective) {
    const subject = objective || state.selectedObjective;
    if (!subject || !subject.id) return {};
    const runs = (state.runsByObjective && state.runsByObjective[subject.id]) || [];
    const map = bindRuns(subject.key_results || [], runs);
    state.autopilot = { byKr: map, warnings: [] };
    Object.keys(map).forEach((krId) => {
      const info = autopilotState(map[krId].run);
      if (info.warning) state.autopilot.warnings.push({ krId: krId, warning: info.warning });
    });
    return map;
  }

  function ingestRuns(objectiveId, runs) {
    if (!state.runsByObjective) state.runsByObjective = {};
    if (objectiveId) state.runsByObjective[objectiveId] = Array.isArray(runs) ? runs : [];
    if (state.selectedObjective && state.selectedObjective.id === objectiveId) {
      bindForObjective(state.selectedObjective);
    }
  }

  function autopilotForKr(krId) {
    return byKrMap()[krId] || null;
  }

  // Whether a run provably feeds one key result (used by the Runs tab filter).
  function runMatchesKeyResult(run, krId) {
    if (!run || !krId) return false;
    const explicit = explicitKeyResultId(run);
    if (explicit) return String(explicit) === String(krId);
    const krs = (state.selectedObjective && state.selectedObjective.key_results) || [];
    const kr = krs.find((entry) => entry && entry.id === krId);
    if (!kr) return false;
    const key = targetKey(kr.target_value);
    if (!key) return false;
    const sameTarget = krs.filter((entry) => targetKey(entry && entry.target_value) === key);
    return sameTarget.length === 1 && targetKey(run.target_value) === key;
  }

  // ------------------------------------------------------------- text pieces

  // English defaults for the machine reasons, so a missing catalogue entry
  // still prints a sentence instead of the raw token.
  const REASON_DEFAULTS = {
    paused: "Paused by the owner",
    stopped: "Run stopped",
    failure_limit: "Paused after repeated failures",
    program_failed: "Paused after repeated failures",
    run_timeout: "Paused after repeated failures",
    objective_archived: "Paused because the objective is archived",
    checkpoint_budget: "Paused at the checkpoint budget",
  };

  function reasonText(run) {
    const raw = run && run.reason ? String(run.reason) : "";
    if (!raw) return "";
    const key = REASON_KEYS[raw];
    if (key) return translate(key, REASON_DEFAULTS[raw] || raw);
    return translate("goals-autopilot-reason-generic", "Reason: " + raw, { reason: raw });
  }

  function programText(run) {
    const ref = run && run.program_ref ? String(run.program_ref) : "";
    if (!ref) return translate("goals-autopilot-program-none", "Metric source");
    return ref.indexOf("tool:") === 0 ? ref.slice(5) : ref;
  }

  function failureText(run) {
    const failures = Number(run && run.failure_count);
    const max = Number(run && run.max_failures);
    if (!Number.isFinite(failures) || failures <= 0) return "";
    if (!Number.isFinite(max) || max <= 0) {
      return translate("goals-autopilot-failure-count", "Failures: " + failures, {
        count: failures,
      });
    }
    return translate("goals-autopilot-failure-ratio", "Failures: " + failures + " of " + max, {
      count: failures,
      max: max,
    });
  }

  function lastRunText(run) {
    const at = run && run.last_run_at;
    if (!at) return "";
    const value = typeof app.formatDate === "function" ? app.formatDate(at) : String(at);
    if (!value) return "";
    return translate("goals-autopilot-last-run", "Last run: " + value, { when: value });
  }

  // The run's last output is the "last run result" the issue asks for.
  function lastOutputText(run) {
    const raw = run && run.last_output ? String(run.last_output).replace(/\s+/g, " ").trim() : "";
    if (!raw) return "";
    const clipped = raw.length > 140 ? raw.slice(0, 137) + "\u2026" : raw;
    return translate("goals-autopilot-last-output", "Last output: " + clipped, { text: clipped });
  }

  // Visible second line of the badge: the facts the tooltip repeats.
  function detailText(run) {
    return [lastRunText(run), failureText(run), programText(run)].filter(Boolean).join(" \u00b7 ");
  }

  function stateOf(kr) {
    const binding = (kr && kr.id && autopilotForKr(kr.id)) || null;
    const run = binding ? binding.run : null;
    const info = autopilotState(run);
    warnUnknown(info, run);
    return { state: info.state, info: info, run: run, binding: binding };
  }

  function accessibleName(kr) {
    const resolved = stateOf(kr);
    const fallbackState = defaultLabel(resolved.state);
    const base = translate(
      "goals-autopilot-a11y",
      "Autopilot: " + fallbackState,
      { state: stateLabel(resolved.state) },
    ) || ("Autopilot: " + fallbackState);
    const parts = [base];
    const detail = resolved.run ? detailText(resolved.run) : "";
    if (detail) parts.push(detail);
    const reason = resolved.run ? reasonText(resolved.run) : "";
    if (reason) parts.push(reason);
    const output = resolved.run ? lastOutputText(resolved.run) : "";
    if (output) parts.push(output);
    if (String(resolved.info.warning).indexOf("unknown_status") === 0) {
      parts.push(translate("goals-autopilot-unknown", "Unknown run status: " +
        (resolved.info.rawStatus || "?"), { status: resolved.info.rawStatus || "?" }));
    }
    const name = parts.filter(Boolean).join(" \u00b7 ").trim();
    return name || ("Autopilot: " + fallbackState);
  }

  Object.assign(app, {
    AUTOPILOT_STATES: STATES,
    autopilotState: autopilotState,
    autopilotStateLabel: stateLabel,
    autopilotStateHint: stateHint,
    bindRuns: bindRuns,
    bindForObjective: bindForObjective,
    ingestRuns: ingestRuns,
    autopilotForKr: autopilotForKr,
    autopilotStateOf: stateOf,
    autopilotAccessibleName: accessibleName,
    autopilotDetailText: detailText,
    autopilotReasonText: reasonText,
    autopilotLastOutputText: lastOutputText,
    autopilotFailureText: failureText,
    autopilotText: translate,
    runMatchesKeyResult: runMatchesKeyResult,
  });
})(window.__gbGoals = window.__gbGoals || {});
