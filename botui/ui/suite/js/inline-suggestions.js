/* Issue #3943 — shared inline suggestion surface.
 *
 * Every app surface uses this one controller instead of inventing its own
 * request loop. It keeps a small suggestion chip, an uncommitted text
 * continuation and a structured preview apart, owns the per-surface request
 * limits (one in-flight request, bounded input/output, a per-user budget and
 * error backoff), and records a reversible undo entry for every applied edit.
 *
 * The controller never renders user copy and never sends model text anywhere:
 * callers present the returned value and decide what a hint may touch. Events
 * carry counts and status only, never the prompt, the selection or the model
 * output. */
"use strict";

(function (window) {
  if (window.GBInlineSuggestions) return;

  var KINDS = { chip: "chip", continuation: "continuation", preview: "preview" };
  var STORAGE_KEY = "gb.inline-suggestions.enabled";
  var DEFAULT_LIMITS = {
    maxInput: 240,
    maxOutput: 180,
    minuteWindowMs: 60000,
    requestsPerMinute: 12,
    requestsPerSession: 120,
    minIntervalMs: 350,
    backoffMs: 800,
    maxBackoffMs: 15000
  };
  var focused = null;
  var sequence = 0;
  // #3943 — request volume is budgeted per user, not per surface, so opening
  // many app surfaces cannot multiply the allowance.
  var userBudgets = Object.create(null);

  function userBudget(key, clock) {
    if (!userBudgets[key]) {
      userBudgets[key] = { minuteStart: clock(), minuteCount: 0, sessionCount: 0 };
    }
    return userBudgets[key];
  }

  function storage() {
    try { return window.localStorage || null; } catch (error) { return null; }
  }

  function isEnabled() {
    var store = storage();
    if (!store) return true;
    try { return store.getItem(STORAGE_KEY) !== "0"; } catch (error) { return true; }
  }

  function notify(detail) {
    try {
      if (typeof window.dispatchEvent !== "function") return;
      if (typeof window.CustomEvent === "function") {
        window.dispatchEvent(new window.CustomEvent("gb:inline-suggestions", { detail: detail }));
      } else {
        window.dispatchEvent({ type: "gb:inline-suggestions", detail: detail });
      }
    } catch (error) { void error; }
  }

  function setEnabled(value, source) {
    var store = storage();
    try { if (store) store.setItem(STORAGE_KEY, value ? "1" : "0"); } catch (error) { void error; }
    notify({ type: "preference", enabled: !!value, source: source || "api" });
    return !!value;
  }

  // Model and provider text is untrusted: drop control/bidi/markup characters,
  // collapse whitespace and cap the length before anything is displayed.
  function clean(value, max) {
    return String(value == null ? "" : value)
      .replace(/[\u0000-\u001f\u007f\u202a-\u202e\u2066-\u2069<>]/g, " ")
      .replace(/\s+/g, " ")
      .trim()
      .slice(0, Math.max(0, Number(max) || 0));
  }

  function normalizeSuggestions(values, max) {
    var seen = Object.create(null);
    var out = [];
    var limit = Math.max(1, Number(max) || 6);
    (Array.isArray(values) ? values : []).forEach(function (value) {
      var text = clean(value, 160);
      if (text && !seen[text] && out.length < limit) {
        seen[text] = true;
        out.push(text);
      }
    });
    return out;
  }

  // A typed UI hint may only name one of the supported local affordances; a
  // free-form model sentence never becomes an executable action here.
  function validateHint(hint, allowedKinds) {
    if (!hint || typeof hint !== "object") return null;
    var kind = KINDS[hint.kind] ? hint.kind : "";
    if (!kind) return null;
    if (Array.isArray(allowedKinds) && allowedKinds.indexOf(kind) === -1) return null;
    var text = clean(hint.text, 240);
    if (!text) return null;
    return { kind: kind, text: text, action: clean(hint.action, 40) };
  }

  function createSurface(options) {
    var opts = options || {};
    var id = clean(opts.id || "surface", 80);
    var kind = KINDS[opts.kind] ? opts.kind : "chip";
    var locale = clean(opts.locale || "en", 20);
    var limits = {};
    Object.keys(DEFAULT_LIMITS).forEach(function (name) {
      limits[name] = opts.limits && opts.limits[name] != null ? opts.limits[name] : DEFAULT_LIMITS[name];
    });
    var clock = typeof opts.now === "function" ? opts.now : function () { return Date.now(); };
    var userId = clean(opts.user || "local", 80);
    var shared = userBudget(userId, clock);
    var budget = {
      lastAt: 0, failures: 0, backoffUntil: 0
    };
    var active = null;
    var lastRequest = null;
    var undoStack = [];
    var enabled = opts.enabled == null ? isEnabled() : !!opts.enabled;

    function emit(type, extra) {
      var detail = { surface: id, kind: kind, type: type };
      Object.keys(extra || {}).forEach(function (name) { detail[name] = extra[name]; });
      notify(detail);
    }

    function cancel(reason) {
      if (!active) return false;
      active.cancelled = reason || "cancelled";
      active = null;
      emit("cancel", { reason: reason || "cancelled" });
      return true;
    }

    function blocked(at) {
      if (!enabled || !isEnabled()) return "disabled";
      if (window.document && window.document.hidden) return "hidden";
      if (at < budget.backoffUntil) return "backoff";
      if (at - shared.minuteStart >= limits.minuteWindowMs) {
        shared.minuteStart = at;
        shared.minuteCount = 0;
      }
      if (shared.minuteCount >= limits.requestsPerMinute) return "budget";
      if (shared.sessionCount >= limits.requestsPerSession) return "budget";
      if (budget.lastAt && at - budget.lastAt < limits.minIntervalMs) return "throttled";
      return "";
    }

    function consume(at) {
      shared.minuteCount += 1;
      shared.sessionCount += 1;
      budget.lastAt = at;
    }

    function output(value, format) {
      if (format === "list") return { values: normalizeSuggestions(value, 6) };
      return { value: clean(value, limits.maxOutput) };
    }

    function request(input) {
      var source = input || {};
      if (focused && focused !== surface) focused.cancel("superseded");
      focused = surface;
      cancel("superseded");
      var at = clock();
      var reason = blocked(at);
      if (reason) {
        emit("blocked", { reason: reason });
        return Promise.resolve({ status: reason });
      }
      var prompt = clean(source.prompt != null ? source.prompt : source.text, limits.maxInput);
      if (!prompt) return Promise.resolve({ status: "empty" });
      var key = clean(source.key, 160);
      var format = source.format === "list" ? "list" : "text";
      var seq = ++sequence;
      consume(at);
      active = { seq: seq, key: key, prompt: prompt, startedAt: at };
      lastRequest = { prompt: prompt, key: key, format: format, provider: source.provider };
      emit("request", { seq: seq, key: key, inputLength: prompt.length, locale: locale });
      var provider = typeof source.provider === "function" ? source.provider : null;
      return Promise.resolve().then(function () {
        if (!provider) return null;
        return provider({
          text: prompt, prefix: prompt, locale: locale, snapshot: key,
          surface: id, kind: kind, format: format, revision: seq
        });
      }).then(function (value) {
        if (!active || active.seq !== seq) return { status: "stale" };
        var latencyMs = Math.max(0, clock() - active.startedAt);
        active = null;
        budget.failures = 0;
        var result = output(value, format);
        var ok = format === "list" ? result.values.length > 0 : !!result.value;
        emit("result", { seq: seq, status: ok ? "ok" : "empty", latencyMs: latencyMs });
        return ok ? { status: "ok", seq: seq, latencyMs: latencyMs, value: result.value, values: result.values }
          : { status: "empty", seq: seq, latencyMs: latencyMs };
      }).catch(function () {
        if (!active || active.seq !== seq) return { status: "stale" };
        var latencyMs = Math.max(0, clock() - active.startedAt);
        active = null;
        budget.failures += 1;
        var delay = Math.min(limits.backoffMs * Math.pow(2, budget.failures - 1), limits.maxBackoffMs);
        budget.backoffUntil = clock() + delay;
        emit("error", { seq: seq, failures: budget.failures, backoffMs: delay, latencyMs: latencyMs });
        return { status: "error", failures: budget.failures, backoffMs: delay, latencyMs: latencyMs };
      });
    }

    function retry() {
      if (!lastRequest) return Promise.resolve({ status: "empty" });
      return request(lastRequest);
    }

    function recordUndo(revert, label) {
      if (typeof revert !== "function") return false;
      undoStack.push({ revert: revert, label: clean(label, 80) });
      if (undoStack.length > 20) undoStack.shift();
      return true;
    }

    function apply(edit) {
      if (!edit || typeof edit.apply !== "function") return false;
      if (edit.apply() === false) return false;
      var label = clean(edit.label, 80);
      recordUndo(edit.revert, label);
      emit("apply", { label: label });
      return true;
    }

    function undo() {
      var entry = undoStack.pop();
      if (!entry) return false;
      try { entry.revert(); } catch (error) { return false; }
      emit("undo", { label: entry.label });
      return true;
    }

    function setSurfaceEnabled(value) {
      enabled = !!value;
      if (!enabled) cancel("disabled");
      return enabled;
    }

    var surface = {
      id: id,
      kind: kind,
      locale: locale,
      limits: limits,
      request: request,
      retry: retry,
      cancel: cancel,
      dismiss: function () { return cancel("dismissed"); },
      apply: apply,
      recordUndo: recordUndo,
      undo: undo,
      canUndo: function () { return undoStack.length > 0; },
      isActive: function () { return !!active; },
      setEnabled: setSurfaceEnabled,
      enabled: function () { return enabled; },
      sequence: function () { return sequence; },
      budget: function () {
        return {
          minuteCount: shared.minuteCount,
          sessionCount: shared.sessionCount,
          failures: budget.failures,
          backoffUntil: budget.backoffUntil
        };
      }
    };
    return surface;
  }

  window.GBInlineSuggestions = {
    KINDS: Object.freeze(KINDS),
    createSurface: createSurface,
    normalizeSuggestions: normalizeSuggestions,
    validateHint: validateHint,
    clean: clean,
    isEnabled: isEnabled,
    setEnabled: setEnabled,
    defaultLimits: DEFAULT_LIMITS
  };
})(window);
