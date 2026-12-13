"use strict";

/* Execution console — state, normalisation and formatting.
 *
 * The engine (#3124) owns the payload shape; this module never assumes it.
 * Every field is read through M.pick with known aliases, and a missing value
 * stays missing ("—") instead of becoming a zero the operator would trust.
 *
 * Progress is weighted work units (#3135 "Overall"), not raw item counts: one
 * 68 GB file surface must not be drowned by 48 000 mail items. Weight comes
 * from the engine when it sends one, otherwise from WEIGHTS below. */

(function (namespace) {
  var M = namespace;

  var WEIGHTS = {
    identity: 6,
    mail: 26,
    calendar: 6,
    contacts: 4,
    files: 38,
    knowledge: 8,
    bots: 8,
    settings: 4
  };

  var TERMINAL = ["done", "failed", "cancelled", "rolled_back"];
  var ACTIVE = ["seeding", "delta", "cutover", "verifying", "paused"];

  var exec = {
    phase: "idle",
    job: null,
    runMode: "none",
    runKind: "",
    verified: false,
    surfaces: [],
    overall: { ratio: 0, units: 0, unitsTotal: 0, rate: null, etaSeconds: null, bytes: 0 },
    throttle: { itemsPerSecond: null, mbPerSecond: null, min: null, max: null, appliedAt: null },
    errors: [],
    deadLetters: [],
    timeline: [],
    log: [],
    notifications: [],
    report: { executionHash: "", deltaHash: "", signedAt: "", generatedAt: "" },
    filter: { level: "all", surface: "all", query: "" },
    stream: { phase: "idle", lastEventId: 0, gap: 0, reconnects: 0, since: null },
    heartbeatAt: null,
    busy: {}
  };

  var LOG_LIMIT = 400;
  var ERROR_LIMIT = 400;

  function weightOf(name) {
    return WEIGHTS[name] === undefined ? 4 : WEIGHTS[name];
  }

  function num(source, keys, fallback) {
    var value = Number(M.pick(source, keys, fallback));
    return isFinite(value) ? value : fallback;
  }

  /* One surface row, tolerant to the field names a Go/Rust engine may use. */
  function normalizeSurface(raw, index) {
    var name = M.pick(raw, ["surface", "key", "name"], "surface-" + index);
    var total = num(raw, ["total", "items_total", "count"], 0);
    var done = num(raw, ["done", "items_done", "completed"], 0);
    var unitsTotal = num(raw, ["units_total", "work_units_total", "bytes_total"], total);
    var unitsDone = num(raw, ["units_done", "work_units_done", "bytes_done"], done);
    if (!unitsTotal && total) unitsTotal = total;
    return {
      surface: name,
      total: total,
      done: done,
      skipped: num(raw, ["skipped", "items_skipped"], 0),
      failed: num(raw, ["failed", "errors", "items_error"], 0),
      bytesTotal: num(raw, ["bytes_total", "bytes"], 0),
      bytesDone: num(raw, ["bytes_done", "bytes_transferred"], 0),
      unitsTotal: unitsTotal,
      unitsDone: unitsDone,
      rate: raw && raw.rate !== undefined ? Number(raw.rate) : null,
      rateUnit: M.pick(raw, ["rate_unit", "rateUnit"], "items/s"),
      etaSeconds: raw && raw.eta_seconds !== undefined ? Number(raw.eta_seconds) : null,
      state: M.pick(raw, ["state", "status"], "pending"),
      weight: num(raw, ["weight"], weightOf(name))
    };
  }

  /* Weighted progress over every surface the engine reported. Surfaces the
   * engine did not send are left out entirely — an absent surface is not a
   * finished one. */
  function computeOverall(surfaces) {
    var units = 0;
    var unitsTotal = 0;
    var bytes = 0;
    var rate = 0;
    var eta = 0;
    var etaKnown = false;
    surfaces.forEach(function (row) {
      var weight = row.weight || 1;
      units += row.unitsDone * weight;
      unitsTotal += (row.unitsTotal || row.unitsDone) * weight;
      bytes += row.bytesDone;
      if (row.rate) rate += row.rate;
      if (row.state === "running" && row.etaSeconds !== null) {
        eta += row.etaSeconds;
        etaKnown = true;
      }
    });
    return {
      ratio: unitsTotal > 0 ? Math.min(1, units / unitsTotal) : 0,
      units: Math.round(units),
      unitsTotal: Math.round(unitsTotal),
      rate: rate || null,
      etaSeconds: etaKnown ? eta : null,
      bytes: bytes
    };
  }

  function normalizeError(raw, index) {
    return {
      id: M.pick(raw, ["id", "item_id"], "err-" + index),
      surface: M.pick(raw, ["surface"], "unknown"),
      code: M.pick(raw, ["code", "error_code"], "unknown_error"),
      provider: M.pick(raw, ["provider", "source"], ""),
      item: M.pick(raw, ["item", "item_id", "source_id"], ""),
      message: M.pick(raw, ["message", "safe_message", "error"], ""),
      retries: num(raw, ["retries", "retry_count"], 0),
      firstSeen: M.pick(raw, ["first_seen", "first_at"], ""),
      lastSeen: M.pick(raw, ["last_seen", "last_at", "at"], ""),
      action: M.pick(raw, ["action", "suggested_action"], "")
    };
  }

  function normalizeDeadLetter(raw, index) {
    return {
      itemId: M.pick(raw, ["item_id", "item", "source_id"], "dl-" + index),
      surface: M.pick(raw, ["surface"], "unknown"),
      code: M.pick(raw, ["code", "error_code"], "unknown_error"),
      retries: num(raw, ["retries"], 0),
      at: M.pick(raw, ["at", "last_at"], ""),
      reason: M.pick(raw, ["reason"], "")
    };
  }

  function normalizeTimeline(raw, index) {
    return {
      kind: M.pick(raw, ["kind", "event"], "note"),
      at: M.pick(raw, ["at", "ts", "timestamp"], ""),
      note: M.pick(raw, ["note", "reason", "detail"], ""),
      id: M.pick(raw, ["id"], "tl-" + index)
    };
  }

  /* A dry run and a verified execution can share the same progress shape, so
   * the mode is classified once here instead of being guessed by each render.
   * Server run kinds win; otherwise the durable job state decides. */
  function classifyRun(payload) {
    var kind = String(M.pick(payload, ["kind", "run_kind"], "") || "").toLowerCase();
    var jobState = String(M.pick(payload, ["state", "status"], "") || "").toLowerCase();
    var verification = M.pick(payload, ["verification"], null);
    var verified = M.pick(payload, ["verified"], false) === true ||
      M.pick(payload, ["verification_status"], "") === "verified" ||
      (verification && typeof verification === "object" && verification.status === "verified");
    if (kind === "verification" || jobState === "verified" || verified) {
      return { mode: "verified", kind: kind || "verification", verified: true };
    }
    if (kind === "dry-run" || jobState === "dry_run" || jobState === "dry-run") {
      return { mode: "dry-run", kind: kind || "dry-run", verified: false };
    }
    if (kind || jobState) return { mode: "execution", kind: kind, verified: false };
    return { mode: "none", kind: "", verified: false };
  }

  function applySnapshot(job) {
    var payload = job && job.job ? job.job : job;
    if (!payload || typeof payload !== "object") return exec;
    exec.job = payload;
    var classified = classifyRun(payload);
    exec.runMode = classified.mode;
    exec.runKind = classified.kind;
    exec.verified = classified.verified;
    var rows = M.pick(payload, ["surfaces", "surface_progress"], []) || [];
    exec.surfaces = Array.isArray(rows) ? rows.map(normalizeSurface) : [];
    exec.overall = computeOverall(exec.surfaces);
    var throttle = M.pick(payload, ["throttle", "rate_limit"], {}) || {};
    exec.throttle = {
      itemsPerSecond: throttle.items_per_second === undefined ? null : Number(throttle.items_per_second),
      mbPerSecond: throttle.mb_per_second === undefined ? null : Number(throttle.mb_per_second),
      min: throttle.min_items === undefined ? null : Number(throttle.min_items),
      max: throttle.max_items === undefined ? null : Number(throttle.max_items),
      appliedAt: M.pick(throttle, ["applied_at"], null)
    };
    var errors = M.pick(payload, ["errors", "failures"], []) || [];
    exec.errors = Array.isArray(errors) ? errors.map(normalizeError).slice(0, ERROR_LIMIT) : [];
    var dead = M.pick(payload, ["dead_letters", "dead_letter"], []) || [];
    exec.deadLetters = Array.isArray(dead) ? dead.map(normalizeDeadLetter) : [];
    var timeline = M.pick(payload, ["timeline", "events"], []) || [];
    exec.timeline = Array.isArray(timeline) ? timeline.map(normalizeTimeline) : [];
    var notes = M.pick(payload, ["notifications", "recipients"], []) || [];
    exec.notifications = Array.isArray(notes) ? notes : [];
    var report = M.pick(payload, ["report", "signed_summary"], {}) || {};
    exec.report = {
      executionHash: M.pick(report, ["execution_hash", "hash"], ""),
      deltaHash: M.pick(report, ["delta_hash"], ""),
      signedAt: M.pick(report, ["signed_at"], ""),
      generatedAt: M.pick(report, ["generated_at", "at"], "")
    };
    exec.heartbeatAt = M.pick(payload, ["heartbeat_at", "updated_at"], null);
    /* A snapshot may carry the last N log rows (the replay the stream does on
     * reconnect). Ingesting it keeps the tail truthful after a gap instead of
     * showing an empty console until the next event. */
    var tail = M.pick(payload, ["log", "log_tail"], null);
    if (Array.isArray(tail)) {
      exec.log = tail.slice(-LOG_LIMIT).map(function (row) {
        return {
          at: M.pick(row, ["at", "ts"], ""),
          level: M.pick(row, ["level"], "info"),
          surface: M.pick(row, ["surface"], ""),
          text: M.pick(row, ["text", "message"], "")
        };
      });
    }
    return exec;
  }

  function jobState() {
    return M.pick(exec.job, ["state", "status"], "draft");
  }

  function isTerminal() {
    return TERMINAL.indexOf(jobState()) !== -1;
  }

  function isActive() {
    return ACTIVE.indexOf(jobState()) !== -1;
  }

  function pushLog(entry) {
    exec.log.push(entry);
    if (exec.log.length > LOG_LIMIT) exec.log = exec.log.slice(exec.log.length - LOG_LIMIT);
  }

  /* One server-sent event, applied to the live slices. Unknown kinds are kept
   * only in the log so a new engine event never blanks the console. */
  function ingestEvent(event) {
    if (!event || typeof event !== "object") return exec;
    var kind = M.pick(event, ["kind", "type", "event"], "note");
    var at = M.pick(event, ["at", "ts", "timestamp"], "");
    var seq = num(event, ["id", "seq", "sequence"], 0);
    if (seq && seq > exec.stream.lastEventId) exec.stream.lastEventId = seq;

    if (kind === "snapshot") {
      applySnapshot(M.pick(event, ["job", "data", "payload"], event));
      pushLog({ at: at, level: "info", surface: "", text: M.t("migration-exec-log-snapshot", "Snapshot reconciled with the server.") });
      return exec;
    }
    if (kind === "progress") {
      var surface = M.pick(event, ["surface"], "");
      exec.surfaces.forEach(function (row) {
        if (row.surface !== surface) return;
        if (event.done !== undefined) row.done = Number(event.done);
        if (event.total !== undefined) row.total = Number(event.total);
        if (event.bytes_done !== undefined) row.bytesDone = Number(event.bytes_done);
        if (event.units_done !== undefined) row.unitsDone = Number(event.units_done);
        if (event.rate !== undefined) row.rate = Number(event.rate);
        if (event.eta_seconds !== undefined) row.etaSeconds = Number(event.eta_seconds);
        row.state = M.pick(event, ["state"], row.state);
      });
      exec.overall = computeOverall(exec.surfaces);
      return exec;
    }
    if (kind === "state") {
      if (!exec.job) exec.job = {};
      exec.job.state = M.pick(event, ["state", "value"], jobState());
      exec.timeline.push(normalizeTimeline({ kind: exec.job.state, at: at, note: M.pick(event, ["note"], "") }, exec.timeline.length));
      pushLog({ at: at, level: "info", surface: "", text: M.t("migration-exec-log-state", "State is now {state}.", { state: exec.job.state }) });
      return exec;
    }
    if (kind === "error") {
      var error = normalizeError(event, exec.errors.length);
      exec.errors.unshift(error);
      if (exec.errors.length > ERROR_LIMIT) exec.errors.length = ERROR_LIMIT;
      pushLog({ at: at, level: "error", surface: error.surface, text: error.code + " · " + error.message });
      return exec;
    }
    if (kind === "dead_letter") {
      exec.deadLetters.push(normalizeDeadLetter(event, exec.deadLetters.length));
      pushLog({ at: at, level: "error", surface: M.pick(event, ["surface"], ""), text: M.t("migration-exec-log-dead-letter", "Item moved to the dead-letter queue.") });
      return exec;
    }
    if (kind === "throttle") {
      exec.throttle.itemsPerSecond = num(event, ["items_per_second"], exec.throttle.itemsPerSecond);
      exec.throttle.mbPerSecond = num(event, ["mb_per_second"], exec.throttle.mbPerSecond);
      exec.throttle.appliedAt = at;
      pushLog({ at: at, level: "info", surface: "", text: M.t("migration-exec-log-throttle", "Rate limit is now {rate} items/s.", { rate: exec.throttle.itemsPerSecond }) });
      return exec;
    }
    if (kind === "report") {
      exec.report.executionHash = M.pick(event, ["execution_hash"], exec.report.executionHash);
      exec.report.signedAt = M.pick(event, ["signed_at"], exec.report.signedAt);
      pushLog({ at: at, level: "info", surface: "", text: M.t("migration-exec-log-report", "The execution report is ready.") });
      return exec;
    }
    exec.timeline.push(normalizeTimeline(event, exec.timeline.length));
    pushLog({ at: at, level: "info", surface: M.pick(event, ["surface"], ""), text: kind });
    return exec;
  }

  /* --- formatting ------------------------------------------------------ */

  function fmtRate(value, unit) {
    var number = Number(value);
    if (!isFinite(number) || number <= 0) return "—";
    var text = number < 10 ? number.toFixed(1) : String(Math.round(number));
    return text + " " + (unit || "items/s");
  }

  function fmtEta(seconds) {
    var value = Number(seconds);
    if (!isFinite(value) || value < 0) return "—";
    if (value === 0) return M.t("migration-exec-eta-none", "now");
    var minutes = Math.round(value / 60);
    if (minutes < 60) return M.t("migration-exec-eta-min", "{count} min", { count: minutes });
    var hours = Math.floor(minutes / 60);
    var rest = minutes % 60;
    if (hours < 24) {
      return rest
        ? M.t("migration-exec-eta-hm", "{hours} h {minutes} min", { hours: hours, minutes: rest })
        : M.t("migration-exec-eta-h", "{hours} h", { hours: hours });
    }
    return M.t("migration-exec-eta-dh", "{days} d {hours} h", { days: Math.floor(hours / 24), hours: hours % 24 });
  }

  /* Timestamps go through the suite formatter (gb-shared_b.js) so a log line
   * reads the same way as the rest of the console. The fallback is the ISO
   * date without the zone, never a raw locale call. */
  function fmtClock(value) {
    if (!value) return "—";
    var date = new Date(value);
    if (isNaN(date.getTime())) return String(value);
    if (typeof window.gbFormatDateTime === "function") {
      return window.gbFormatDateTime(date) || "—";
    }
    return String(date.toISOString()).replace("T", " ").slice(0, 16);
  }

  /* Log and error text is displayed to the operator, so it must never carry an
   * address or a credential even if an adapter leaked one (#3135 "Log tail",
   * #3131 "No customer data"). Masking is local and irreversible. */
  function redact(text) {
    var value = String(text === undefined || text === null ? "" : text);
    value = value.replace(/[\w.+-]+@[\w-]+(\.[\w-]+)+/g, function (match) {
      var domain = match.slice(match.indexOf("@") + 1);
      return match.charAt(0) + "***@***." + domain.split(".").pop();
    });
    value = value.replace(/\b(Bearer|Basic)\s+[A-Za-z0-9._~+/=-]{8,}/gi, "$1 ***");
    value = value.replace(/\b(?:sk|pk|ghp|gho|xox[bp])[-_][A-Za-z0-9_-]{12,}/g, "***");
    value = value.replace(/\b[A-Fa-f0-9]{32,}\b/g, "***");
    return value;
  }

  M.exec = exec;
  M.execUtil = {
    WEIGHTS: WEIGHTS,
    applySnapshot: applySnapshot,
    computeOverall: computeOverall,
    ingestEvent: ingestEvent,
    jobState: jobState,
    runMode: function () { return exec.runMode || "none"; },
    isTerminal: isTerminal,
    isActive: isActive,
    pushLog: pushLog,
    fmtRate: fmtRate,
    fmtEta: fmtEta,
    fmtClock: fmtClock,
    redact: redact,
    weightOf: weightOf
  };
})(window.GBMigration = window.GBMigration || {});
