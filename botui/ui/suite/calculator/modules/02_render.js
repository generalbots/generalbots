"use strict";


(function (app) {
  var engine = window.GBCalcEngine;

  function normalizeDecimal(value) {
    return String(value).replace(/(\d),(\d)/g, "$1.$2");
  }

  function t(key, fallback, params) {
    return window.gbT ? window.gbT(key, fallback, params || {}) : fallback;
  }

  function root() {
    return document.getElementById("gb-calc-root");
  }

  function buildPad(el, keys) {
    if (!el) return;
    var ariaMap = {
      "÷": "divide", "×": "multiply", "−": "-",
      "⌫": "backspace", "C": "clear", "=": "equals",
      "√": "square root", "π": "pi", "^": "power",
      "±": "plus minus", "%": "percent", "(": "left parenthesis", ")": "right parenthesis",
      "xʸ": "power", "sin⁻¹": "inverse sine", "cos⁻¹": "inverse cosine", "tan⁻¹": "inverse tangent",
      "x²": "square", "eˣ": "e to the x", "|x|": "absolute value", "1/x": "reciprocal", "n!": "factorial"
    };
    el.innerHTML = "";
    keys.forEach(function (row) {
      row.forEach(function (key) {
        var btn = document.createElement("button");
        btn.type = "button";
        btn.className = "gb-calc-key " + key.cls;
        btn.textContent = key.label;
        btn.setAttribute("data-key", key.value);
        var lbl = key.label || key.value;
        if (ariaMap[lbl] || (lbl && lbl.length <= 2 && /[^a-zA-Z0-9\s]/.test(lbl))) {
          btn.setAttribute("aria-label", ariaMap[lbl] || lbl);
        }
        el.appendChild(btn);
      });
    });
  }

  app.renderScreen = function () {
    var box = root();
    if (!box) return;
    var input = box.querySelector("#gb-calc-expr");
    var preview = box.querySelector("#gb-calc-preview");
    if (input) input.value = app.state.expr;
    if (!preview) return;
    preview.innerHTML = "&nbsp;";
    if (!app.state.expr || !engine) return;
    if (app.state.justEvaluated) {
      // The displayed result is rounded. Keep the evaluated value for chaining.
      preview.textContent = "= " + app.state.expr;
      return;
    }
    try {
      var value = engine.evaluate(normalizeDecimal(app.state.expr), { angle: app.state.angle });
      preview.textContent = "= " + engine.format(value);
      app.state.lastResult = value;
    } catch (e) {
      app.state.lastResult = null;
    }
  };

  app.updatePreview = function () {
    var box = root();
    if (!box) return;
    var preview = box.querySelector("#gb-calc-preview");
    if (!preview) return;
    preview.innerHTML = "&nbsp;";
    app.state.lastResult = null;
    if (!app.state.expr || !engine) return;
    try {
      var value = engine.evaluate(normalizeDecimal(app.state.expr), { angle: app.state.angle });
      preview.textContent = "= " + engine.format(value);
      app.state.lastResult = value;
    } catch (e) {   }
  };

  app.renderPads = function () {
    var box = root();
    if (!box) return;
    buildPad(box.querySelector("#gb-calc-pad"), app.STANDARD_KEYS);
    buildPad(box.querySelector("#gb-calc-sci"), app.SCI_KEYS);
    buildPad(box.querySelector("#gb-calc-sci-functions"), app.SCI_MORE_KEYS);
  };

  app.renderTabs = function () {
    var box = root();
    if (!box) return;
    var isConv = app.state.tab === "convert";
    var isSci = app.state.tab === "scientific";
    box.classList.toggle("is-scientific", isSci);
    box.querySelectorAll(".gb-calc-tab").forEach(function (tab) {
      var isActive = tab.getAttribute("data-tab") === app.state.tab;
      tab.classList.toggle("active", isActive);
      tab.setAttribute("aria-selected", isActive ? "true" : "false");
      tab.setAttribute("tabindex", isActive ? "0" : "-1");
    });
    var sci = box.querySelector("#gb-panel-scientific");
    var conv = box.querySelector("#gb-calc-converter");
    var pad = box.querySelector("#gb-calc-pad");
    if (sci) sci.hidden = !isSci;
    if (conv) conv.hidden = !isConv;
    // #3679 — scientific mode owns a complete keypad, so the standard pad is
    // not stacked underneath it (that used to push 0, . and = out of view).
    if (pad) pad.hidden = isConv || isSci;
    var functions = box.querySelector("#gb-calc-sci-functions");
    if (functions) functions.hidden = !app.state.sciMore;
    var more = box.querySelector("#gb-calc-sci-toggle");
    if (more) {
      more.setAttribute("aria-expanded", app.state.sciMore ? "true" : "false");
      var labelKey = app.state.sciMore ? "calculator-fewer-functions" : "calculator-more-functions";
      more.setAttribute("data-i18n", labelKey);
      more.textContent = t(labelKey, app.state.sciMore ? "Less" : "More");
    }
  };

  app.renderAngle = function () {
    var box = root();
    var btn = box ? box.querySelector("#gb-calc-angle") : null;
    if (btn) {
      btn.textContent = app.state.angle.toUpperCase();
      btn.setAttribute("aria-pressed", app.state.angle === "rad" ? "true" : "false");
    }
    app.renderModeHint();
  };

  // #3539 — active conversion direction stays next to the input.
  // #3679 — the angle unit lives in the toolbar button, so repeating it in the
  // hint rendered the angle twice. Keep the hint for conversion units only.
  app.renderModeHint = function () {
    var box = root();
    var hint = box ? box.querySelector("#gb-calc-modehint") : null;
    if (!hint) return;
    var parts = [];
    if (app.state.tab === "convert") {
      var from = box.querySelector("#gb-calc-conv-from");
      var to = box.querySelector("#gb-calc-conv-to");
      if (from && to && from.value && to.value) {
        parts.push(from.value + " → " + to.value);
      }
    }
    hint.textContent = parts.join(" · ");
  };

  app.renderStatus = function (message, isError) {
    var box = root();
    var status = box ? box.querySelector("#gb-calc-status") : null;
    if (!status) return;
    status.textContent = message || "";
    status.classList.toggle("is-error", Boolean(isError));
  };

  app.renderMemory = function () {
    var box = root();
    var btn = box ? box.querySelector("#gb-calc-memory-indicator") : null;
    if (!btn) return;
    var hasMemory = Number(app.state.memory) !== 0;
    btn.classList.toggle("active", hasMemory);
    btn.title = hasMemory
      ? "Memory: " + String(app.state.memory)
      : "Calculator memory";
  };

  app.renderHistory = function () {
    var box = root();
    if (!box) return;
    var panel = box.querySelector("#gb-calc-history");
    var list = box.querySelector("#gb-calc-history-list");
    var toggle = box.querySelector("#gb-calc-history-btn");
    var active = typeof document !== "undefined" ? document.activeElement : null;
    var focusInside = panel && active && typeof panel.contains === "function" && panel.contains(active);
    if (panel) panel.hidden = !app.state.historyOpen;
    if (focusInside && !app.state.historyOpen && toggle && typeof toggle.focus === "function") {
      toggle.focus();
    }
    if (toggle) {
      toggle.classList.toggle("active", app.state.historyOpen);
      toggle.setAttribute("aria-expanded", app.state.historyOpen ? "true" : "false");
    }
    if (!list) return;
    list.innerHTML = "";
    if (!app.history.length) {
      var empty = document.createElement("li");
      empty.className = "gb-calc-history-empty";
      empty.textContent = t("calculator-history-empty", "No calculations yet.");
      list.appendChild(empty);
      return;
    }
    app.history.forEach(function (item, index) {
      var li = document.createElement("li");
      li.className = "gb-calc-history-item";
      li.classList.toggle("is-selected", app.state.selectedHistory === index);
      li.setAttribute("data-index", String(index));
      li.setAttribute("data-value", item.value == null ? "" : String(item.value));
      li.tabIndex = 0;
      li.setAttribute("role", "group");
      li.setAttribute("aria-label", item.expr + " = " + item.result);

      var meta = document.createElement("span");
      meta.className = "h-meta";
      var mode = item.mode || "standard";
      if (mode === "convert" && item.units) mode += " · " + item.units;
      if (mode !== "convert") mode += " · " + String(item.angle || "deg").toUpperCase();
      meta.textContent = mode;

      var exprBtn = document.createElement("button");
      exprBtn.type = "button";
      exprBtn.className = "h-expr";
      exprBtn.textContent = item.expr;
      exprBtn.setAttribute("data-history-edit", String(index));
      exprBtn.title = t("calculator-edit-expression", "Edit this expression");
      exprBtn.setAttribute("aria-label", t("calculator-edit-expression", "Edit this expression") + ": " + item.expr);

      var resultBtn = document.createElement("button");
      resultBtn.type = "button";
      resultBtn.className = "h-result";
      resultBtn.textContent = item.result;
      resultBtn.setAttribute("data-history-insert", String(index));
      resultBtn.title = t("calculator-insert-result", "Insert result at the caret");
      resultBtn.setAttribute("aria-label", t("calculator-insert-result", "Insert result at the caret") + ": " + item.result);

      li.appendChild(meta);
      li.appendChild(exprBtn);
      li.appendChild(resultBtn);
      list.appendChild(li);
    });
    var ask = box.querySelector("#gb-calc-history-ask");
    if (ask) {
      var selected = app.state.selectedHistory;
      ask.disabled = !(selected >= 0 && app.history[selected]);
    }
    app.renderModeHint();
  };


  function convertTemperature(value, from, to) {
    var celsius;
    if (from === "°C") celsius = value;
    else if (from === "°F") celsius = ((value - 32) * 5) / 9;
    else celsius = value - 273.15;
    if (to === "°C") return celsius;
    if (to === "°F") return (celsius * 9) / 5 + 32;
    return celsius + 273.15;
  }

  function fillSelect(select, options) {
    if (!select) return;
    select.innerHTML = "";
    options.forEach(function (opt) {
      var option = document.createElement("option");
      option.value = opt;
      option.textContent = opt;
      select.appendChild(option);
    });
  }

  app.renderConverter = function () {
    var box = root();
    if (!box) return;
    var catSelect = box.querySelector("#gb-calc-conv-cat");
    if (!catSelect) return;
    if (catSelect.options.length) {
      app.computeConverter();
      return;
    }
    fillSelect(catSelect, Object.keys(app.CONV_CATEGORIES));
    catSelect.value = "Length";
    app.onConverterCategory();
  };

  app.onConverterCategory = function () {
    var box = root();
    if (!box) return;
    var catName = box.querySelector("#gb-calc-conv-cat").value;
    var category = app.CONV_CATEGORIES[catName];
    var names = category.special
      ? category.units
      : Object.keys(category.units);
    fillSelect(box.querySelector("#gb-calc-conv-from"), names);
    fillSelect(box.querySelector("#gb-calc-conv-to"), names);
    if (names.length > 1) {
      box.querySelector("#gb-calc-conv-to").value = names[1];
    }
    app.computeConverter();
  };

  function converterDecimalSeparator() {
    var locale = document.documentElement.lang || (window.navigator && window.navigator.language) || "en";
    var parts = new Intl.NumberFormat(locale, { numberingSystem: "latn" }).formatToParts(1.1);
    return parts.find(function (part) { return part.type === "decimal"; }).value;
  }

  function parseConverterAmount(text, separator) {
    if (separator !== ".") {
      if (text.includes(".")) return NaN;
      text = text.replace(separator, ".");
    }
    if (!/^[+-]?(?:\d+(?:\.\d+)?|\.\d+)(?:[eE][+-]?\d+)?$/.test(text)) return NaN;
    return Number(text);
  }

  app.computeConverter = function () {
    var box = root();
    if (!box) return;
    var out = box.querySelector("#gb-calc-conv-out");
    var input = box.querySelector("#gb-calc-conv-amt");
    var error = box.querySelector("#gb-calc-conv-error");
    if (!out || !input || !error) return;
    app.renderModeHint();
    var text = input.value.trim();
    var separator = converterDecimalSeparator();
    var amount = parseConverterAmount(text, separator);
    var from = box.querySelector("#gb-calc-conv-from").value;
    var to = box.querySelector("#gb-calc-conv-to").value;
    var category = app.CONV_CATEGORIES[box.querySelector("#gb-calc-conv-cat").value];
    var result = NaN;
    if (Number.isFinite(amount) && category && from && to) {
      result = category.special
        ? convertTemperature(amount, from, to)
        : amount * (category.units[from] / category.units[to]);
    }
    var validResult = Number.isFinite(result);
    var invalid = text !== "" && !validResult;
    var message = invalid
      ? t(
        "calculator-convert-invalid-amount",
        "Enter a valid number using " + separator + " as the decimal separator. Omit digit grouping.",
        { separator: separator }
      )
      : "";
    input.setAttribute("aria-invalid", String(invalid));
    if (error.textContent !== message) error.textContent = message;
    if (!validResult) {
      out.textContent = "—";
      return;
    }
    var formatted = engine ? engine.format(result) : String(result);
    out.textContent = formatted.replace(".", separator);
  };
})(window.GBCalc);
