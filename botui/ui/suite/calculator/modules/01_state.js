"use strict";


window.GBCalc = window.GBCalc || {};

(function (app) {
  var STORAGE_KEYS = {
    history: "gb-calc-history",
    memory: "gb-calc-memory",
    angle: "gb-calc-angle",
  };

  app.state = {
    expr: "",
    tab: "standard",
    angle: "deg",
    memory: 0,
    historyOpen: false,
    lastResult: null,
    justEvaluated: false,
    selectedHistory: -1,
    sciMore: false,
  };

  function k(value, label, cls) {
    return { value: value, label: label || value, cls: cls || "" };
  }

  // #3679 — the standard pad stays a plain calculator: no scientific
  // operators such as powers, roots or constants.
  app.STANDARD_KEYS = [
    [k("C", "C", "warn"), k("⌫", "⌫", "warn"), k("%", "%", "op"), k("/", "÷", "op")],
    [k("7"), k("8"), k("9"), k("*", "×", "op")],
    [k("4"), k("5"), k("6"), k("-", "−", "op")],
    [k("1"), k("2"), k("3"), k("+", "+", "op")],
    [k("±", "±"), k("0"), k("."), k("=", "=", "equals")],
  ];

  // #3679 — scientific mode replaces the standard pad, so it carries the
  // complete number/entry row itself: 0, the decimal point, backspace and
  // equals must never disappear when another function row is added.
  app.SCI_KEYS = [
    [k("sin(", "sin", "fn"), k("cos(", "cos", "fn"), k("tan(", "tan", "fn"), k("ln(", "ln", "fn"), k("log(", "log", "fn")],
    [k("asin(", "sin⁻¹", "fn"), k("acos(", "cos⁻¹", "fn"), k("atan(", "tan⁻¹", "fn"), k("sqrt(", "√", "fn"), k("^2", "x²", "fn")],
    [k("C", "C", "warn"), k("⌫", "⌫", "warn"), k("%", "%", "op"), k("/", "÷", "op"), k("*", "×", "op")],
    [k("7"), k("8"), k("9"), k("-", "−", "op"), k("+", "+", "op")],
    [k("4"), k("5"), k("6"), k("±", "±"), k(".")],
    [k("1"), k("2"), k("3"), k("0"), k("=", "=", "equals")],
  ];

  // #3679 — secondary functions live in an expandable bank so the entry row
  // stays visible when the window is only tall enough for the core pad.
  app.SCI_MORE_KEYS = [
    [k("e", "e", "fn"), k("abs(", "|x|", "fn"), k("exp(", "eˣ", "fn"), k("1/", "1/x", "fn"), k("!", "n!", "fn")],
    [k("^", "xʸ", "op"), k("(", "(", "op"), k(")", ")", "op"), k("π", "π", "fn")],
  ];

  app.CONV_CATEGORIES = {
    Length: {
      base: "m",
      units: { m: 1, km: 1000, cm: 0.01, mm: 0.001, mi: 1609.344, yd: 0.9144, ft: 0.3048, in: 0.0254 },
    },
    Mass: {
      base: "g",
      units: { kg: 1000, g: 1, mg: 0.001, t: 1000000, lb: 453.59237, oz: 28.349523125 },
    },
    Temperature: {
      special: true,
      units: ["°C", "°F", "K"],
    },
  };

  function userScope() {
    try {
      if (window.GBAuthGuard && typeof window.GBAuthGuard.getUser === "function") {
        var u = window.GBAuthGuard.getUser();
        if (u && u.id) return String(u.id);
      }
      var raw = localStorage.getItem("gb-user-data");
      if (raw) {
        var data = JSON.parse(raw);
        var id = data && (data.id || data.sub || data.user_id);
        if (id) return String(id);
      }
    } catch (e) {   }
    return "anonymous";
  }

  function storageKey(name) {
    return STORAGE_KEYS[name] + ":" + userScope();
  }

  app.readStore = function (key, fallback) {
    try {
      var raw = localStorage.getItem(storageKey(key));
      return raw === null ? fallback : JSON.parse(raw);
    } catch (e) {
      return fallback;
    }
  };

  app.writeStore = function (key, value) {
    try {
      localStorage.setItem(storageKey(key), JSON.stringify(value));
    } catch (e) { window.gbLogError ? gbLogError(e, "writeStore") : console.error("writeStore", e); }
  };

  app.loadState = function () {
    var history = app.readStore("history", []);
    if (!Array.isArray(history)) history = [];
    // Older entries stored only the rounded display string. Keep them readable;
    // history reuse replays the stored expression when one exists, so a
    // legacy row is not forced to use its rounded label as input.
    app.history = history.map(function (item) {
      if (item && typeof item === "object") return item;
      return { expr: String(item), result: String(item), value: null, mode: "standard", angle: "deg", ts: 0 };
    });
    app.state.memory = Number(app.readStore("memory", 0)) || 0;
    var angle = app.readStore("angle", "deg");
    app.state.angle = angle === "rad" ? "rad" : "deg";
  };

  app.pushHistory = function (entry) {
    var item = {
      expr: entry && entry.expr != null ? String(entry.expr) : "",
      result: entry && entry.result != null ? String(entry.result) : "",
      // #3539 — the raw value keeps the engine's precision; `result` is only
      // the rounded label shown in the list.
      value: entry && typeof entry.value === "number" && isFinite(entry.value) ? entry.value : null,
      mode: entry && entry.mode ? String(entry.mode) : app.state.tab,
      angle: entry && entry.angle ? String(entry.angle) : app.state.angle,
      units: entry && entry.units ? String(entry.units) : "",
      ts: Date.now(),
    };
    app.history.unshift(item);
    if (app.history.length > 50) app.history.length = 50;
    app.writeStore("history", app.history);
    return item;
  };

  app.clearHistory = function () {
    app.history = [];
    app.writeStore("history", app.history);
  };
})(window.GBCalc);
