"use strict";


(function (app) {
  function root() {
    return document.getElementById("gb-calc-root");
  }

  function t(key, fallback, params) {
    return window.gbT ? window.gbT(key, fallback, params || {}) : fallback;
  }

  // #3539 — a decimal comma between digits is accepted as a decimal point.
  function normalizeDecimal(value) {
    return String(value).replace(/(\d),(\d)/g, "$1.$2");
  }

  function insertAtCaret(text) {
    var box = root();
    var input = box ? box.querySelector("#gb-calc-expr") : null;
    var expr = app.state.expr || "";
    if (!input || typeof input.selectionStart !== "number") {
      app.state.expr = expr + text;
      app.state.justEvaluated = false;
      app.renderScreen();
      return;
    }
    var start = input.selectionStart;
    var end = input.selectionEnd;
    app.state.expr = expr.slice(0, start) + text + expr.slice(end);
    app.state.justEvaluated = false;
    app.renderScreen();
    try {
      input.focus();
      input.setSelectionRange(start + text.length, start + text.length);
    } catch (e) { /* no selection */ }
  }

  function historyValue(item) {
    if (!item) return "";
    // The raw value is the authoritative record; `result` is only the rounded
    // label shown in the list.
    if (typeof item.value === "number" && isFinite(item.value)) {
      return String(item.value);
    }
    // Legacy entries saved only the display text but kept the expression.
    // Re-evaluate it at the angle that produced it instead of reusing the
    // rounded label, so a calculation restored from history keeps its
    // precision.
    var engine = window.GBCalcEngine;
    if (engine && item.expr) {
      var angle = item.angle === "rad" ? "rad" : "deg";
      try {
        var raw = engine.evaluate(normalizeDecimal(item.expr), { angle: angle });
        if (typeof raw === "number" && isFinite(raw)) return String(raw);
      } catch (e) { /* an unreadable legacy entry keeps its label */ }
    }
    return item.result != null ? String(item.result) : "";
  }
  app.historyValue = historyValue;

  function editHistory(index) {
    var item = app.history[index];
    if (!item) return;
    app.state.expr = item.expr || "";
    if (item.angle === "deg" || item.angle === "rad") {
      app.state.angle = item.angle;
      app.writeStore("angle", app.state.angle);
    }
    // Reopen the tab that produced the expression (converter entries have no
    // expression to edit).
    if (item.mode === "standard" || item.mode === "scientific") {
      app.state.tab = item.mode;
      app.renderTabs();
    }
    app.state.selectedHistory = index;
    app.state.justEvaluated = false;
    app.renderAngle();
    app.renderScreen();
    app.renderHistory();
    var box = root();
    var input = box ? box.querySelector("#gb-calc-expr") : null;
    if (input) input.focus();
  }

  function useHistory(index) {
    var item = app.history[index];
    if (!item) return;
    app.state.selectedHistory = index;
    app.state.justEvaluated = false;
    insertAtCaret(historyValue(item));
    app.renderHistory();
  }

  function explainHistory(index) {
    var item = app.history[index];
    if (!item) return;
    app.state.selectedHistory = index;
    app.renderHistory();
    var box = root();
    if (!window.GBEntityChat || typeof window.GBEntityChat.open !== "function") {
      app.renderStatus(t("calculator-chat-unavailable",
        "Chat is not available here. Open Chat from the desktop to explain a calculation."), true);
      return;
    }
    var label = item.expr + " = " + item.result;
    window.GBEntityChat.open({
      app: "calculator",
      title: t("calculator-explain-title", "Explain this calculation"),
      question: t("calculator-explain-question", "Can you explain how this calculation works?"),
      // One explicitly selected expression only; the memory register and the
      // rest of the history never leave the calculator.
      context: { label: t("calculator-explain-context", "Calculation: {label}", { label: label }) },
      resolve: function () {
        return { allowed: !!box && box.isConnected && app.history.indexOf(item) !== -1 };
      }
    });
  }

  function toggleSignExpression(expression) {
    var expr = String(expression || "").replace(/−/g, "-");
    var numberPattern = "(?:\\d+(?:\\.\\d*)?|\\.\\d+)(?:e[+-]?\\d+)?";
    var completeWrapped = expr.match(new RegExp("\\(-(" + numberPattern + ")\\)$", "i"));
    if (completeWrapped) return expr.slice(0, -completeWrapped[0].length) + completeWrapped[1];

    var number = expr.match(new RegExp(numberPattern + "$", "i"));
    if (!number) return expr + "(-";

    var start = expr.length - number[0].length;
    var before = expr.slice(0, start);
    if (before.endsWith("(-")) return before.slice(0, -2) + number[0];
    if (before === "-") return number[0];
    if (before.endsWith("-")) {
      var previous = before.charAt(before.length - 2);
      if (before.length === 1 || /[+*/%^(-]/.test(previous)) {
        return before.slice(0, -1) + number[0];
      }
    }
    return before + "(-" + number[0] + ")";
  }
  app.toggleSignExpression = toggleSignExpression;

  function isContinuationOperator(value) {
    return /^[+\-*/^]$/.test(value);
  }

  function pressKey(value) {
    var expr = app.state.expr;
    if (value === "C") {
      expr = "";
      app.state.lastResult = null;
      app.state.justEvaluated = false;
    } else if (value === "⌫") {
      expr = expr.slice(0, -1);
      app.state.lastResult = null;
      app.state.justEvaluated = false;
    } else if (value === "=") {
      var engine = window.GBCalcEngine;
      if (!engine || !expr) return;
      try {
        var raw = engine.evaluate(normalizeDecimal(expr), { angle: app.state.angle });
        var result = engine.format(raw);
        // #3539 — persist the raw value, then show the rounded label.
        app.pushHistory({ expr: expr, result: result, value: raw, mode: app.state.tab, angle: app.state.angle });
        expr = result;
        app.state.lastResult = raw;
        app.state.justEvaluated = true;
        app.state.selectedHistory = -1;
        app.renderStatus("");
        app.renderHistory();
      } catch (e) {
        app.renderStatus(t("calculator-invalid", "That expression cannot be evaluated. Edit it and try again."), true);
        app.renderScreen();
        return;
      }
    } else if (value === "±") {
      expr = toggleSignExpression(expr);
      app.state.lastResult = null;
      app.state.justEvaluated = false;
    } else {
      if (isContinuationOperator(value) && app.state.justEvaluated && typeof app.state.lastResult === "number" && isFinite(app.state.lastResult)) {
        expr = String(app.state.lastResult) + value;
      } else {
        expr += value;
      }
      app.state.justEvaluated = false;
    }
    app.state.expr = expr;
    app.renderScreen();
  }

  function copyResult() {
    var text = app.state.lastResult !== null && window.GBCalcEngine
      ? window.GBCalcEngine.format(app.state.lastResult)
      : app.state.expr;
    if (!text || !navigator.clipboard) return;
    navigator.clipboard.writeText(text).catch(function (err) {
      console.debug("[gb-calculator] Clipboard copy failed:", err);
    });
  }

  function toggleMemory(action) {
    var engine = window.GBCalcEngine;
    switch (action) {
      case "mc":
        app.state.memory = 0;
        break;
      case "mr":
        if (engine) {
          app.state.expr += String(app.state.memory);
          app.state.justEvaluated = false;
          app.renderScreen();
        }
        break;
      case "mplus":
      case "mminus":
        if (!engine) return;
        try {
          var value = engine.evaluate(app.state.expr || "0", { angle: app.state.angle });
          var sign = action === "mplus" ? 1 : -1;
          app.state.memory = Number(app.state.memory) + sign * value;
        } catch (e) {   }
        break;
      default:
        break;
    }
    app.writeStore("memory", app.state.memory);
    app.renderMemory();
  }

  function closeHistory() {
    app.state.historyOpen = false;
    app.renderHistory();
    var box = root();
    var toggle = box ? box.querySelector("#gb-calc-history-btn") : null;
    if (toggle && typeof toggle.focus === "function") toggle.focus();
  }

  function bindPadClicks(box) {
    box.addEventListener("click", function (e) {
      var keyBtn = e.target.closest("[data-key]");
      if (keyBtn) {
        pressKey(keyBtn.getAttribute("data-key"));
        return;
      }
      var editBtn = e.target.closest("[data-history-edit]");
      if (editBtn) {
        editHistory(parseInt(editBtn.getAttribute("data-history-edit"), 10));
        return;
      }
      var insertBtn = e.target.closest("[data-history-insert]");
      if (insertBtn) {
        useHistory(parseInt(insertBtn.getAttribute("data-history-insert"), 10));
        return;
      }
      var item = e.target.closest(".gb-calc-history-item");
      if (item) {
        var index = parseInt(item.getAttribute("data-index"), 10);
        if (!isNaN(index)) {
          app.state.selectedHistory = index;
          app.renderHistory();
        }
      }
    });
    box.addEventListener("keydown", function (e) {
      if (e.key === "Escape" && app.state.historyOpen) {
        var boxEl = root();
        var panel = boxEl ? boxEl.querySelector("#gb-calc-history") : null;
        if (panel && e.target && typeof panel.contains === "function" && panel.contains(e.target)) {
          e.preventDefault();
          closeHistory();
          return;
        }
      }
      var item = e.target.closest ? e.target.closest(".gb-calc-history-item") : null;
      if (!item) return;
      var index = parseInt(item.getAttribute("data-index"), 10);
      if (isNaN(index)) return;
      if (e.key === "ArrowDown" || e.key === "ArrowUp") {
        var next = e.key === "ArrowDown" ? item.nextElementSibling : item.previousElementSibling;
        if (next && next.classList.contains("gb-calc-history-item")) {
          e.preventDefault();
          next.focus();
        }
        return;
      }
      // Nested buttons own Enter/Space: the expression button edits and the
      // result button inserts. Only the row itself falls back to inserting the
      // result, so keyboard and pointer do the same thing.
      if (e.target.closest && e.target.closest("button")) return;
      if (e.key === "Enter" || e.key === " ") {
        e.preventDefault();
        useHistory(index);
      } else if (e.key === "e" || e.key === "E") {
        e.preventDefault();
        editHistory(index);
      }
    });
  }

  function clearEntry() {
    app.state.expr = "";
    app.state.lastResult = null;
    app.state.justEvaluated = false;
    app.state.selectedHistory = -1;
    app.renderStatus("");
    app.renderScreen();
    var box = root();
    var input = box ? box.querySelector("#gb-calc-expr") : null;
    if (input) input.focus();
  }
  app.clearEntry = clearEntry;

  function bindToolbar(box) {
    var tabs = Array.from(box.querySelectorAll(".gb-calc-tab"));
    tabs.forEach(function (tab, index) {
      tab.addEventListener("click", function () {
        app.state.tab = tab.getAttribute("data-tab");
        app.renderTabs();
        app.renderModeHint();
        if (app.state.tab === "convert") app.renderConverter();
      });
      tab.addEventListener("keydown", function (e) {
        var next;
        switch (e.key) {
          case "ArrowLeft": next = (index + tabs.length - 1) % tabs.length; break;
          case "ArrowRight": next = (index + 1) % tabs.length; break;
          case "Home": next = 0; break;
          case "End": next = tabs.length - 1; break;
          default: return;
        }
        e.preventDefault();
        tabs[next].click();
        tabs[next].focus();
      });
    });

    var sciMore = box.querySelector("#gb-calc-sci-toggle");
    if (sciMore) {
      sciMore.addEventListener("click", function () {
        app.state.sciMore = !app.state.sciMore;
        app.renderTabs();
      });
    }

    var angle = box.querySelector("#gb-calc-angle");
    if (angle) {
      angle.addEventListener("click", function () {
        app.state.angle = app.state.angle === "deg" ? "rad" : "deg";
        app.writeStore("angle", app.state.angle);
        app.renderAngle();
        app.renderScreen();
      });
    }

    var copy = box.querySelector("#gb-calc-copy");
    if (copy) copy.addEventListener("click", copyResult);

    var clearEntryBtn = box.querySelector("#gb-calc-clear-entry");
    if (clearEntryBtn) clearEntryBtn.addEventListener("click", clearEntry);

    var histBtn = box.querySelector("#gb-calc-history-btn");
    if (histBtn) {
      histBtn.addEventListener("click", function () {
        app.state.historyOpen = !app.state.historyOpen;
        app.renderHistory();
        if (app.state.historyOpen && app.state.tab === "scientific") {
          var panel = box.querySelector("#gb-calc-history");
          if (panel && typeof panel.scrollIntoView === "function") {
            panel.scrollIntoView({ block: "nearest" });
          }
        }
      });
    }

    var histClear = box.querySelector("#gb-calc-history-clear");
    if (histClear) {
      histClear.addEventListener("click", function () {
        app.clearHistory();
        app.state.selectedHistory = -1;
        app.renderHistory();
      });
    }

    var histAsk = box.querySelector("#gb-calc-history-ask");
    if (histAsk) {
      histAsk.addEventListener("click", function () {
        if (app.state.selectedHistory >= 0) explainHistory(app.state.selectedHistory);
      });
    }

    var memIndicator = box.querySelector("#gb-calc-memory-indicator");
    if (memIndicator) {
      memIndicator.addEventListener("click", function () { toggleMemory("mr"); });
      memIndicator.addEventListener("contextmenu", function (e) {
        e.preventDefault();
        toggleMemory("mc");
      });
    }
  }

  function bindInput(box) {
    var input = box.querySelector("#gb-calc-expr");
    if (!input) return;
    input.addEventListener("input", function () {
      app.state.expr = input.value;
      app.state.justEvaluated = false;
      app.updatePreview();
    });
    input.addEventListener("keydown", function (e) {
      if (e.key === "Enter") {
        e.preventDefault();
        pressKey("=");
      } else if (e.key === "Escape") {
        e.preventDefault();
        clearEntry();
      } else if (app.state.justEvaluated && isContinuationOperator(e.key) &&
        !e.ctrlKey && !e.metaKey && !e.altKey &&
        input.selectionStart === input.value.length && input.selectionEnd === input.value.length) {
        e.preventDefault();
        pressKey(e.key);
      } else if (
        e.key.length === 1 &&
        !"0123456789+-*/.()%^!,".includes(e.key) &&
        !/[a-zπ]/i.test(e.key)
      ) {
        e.preventDefault();
      }
    });
  }

  function bindConverter(box) {
    var cat = box.querySelector("#gb-calc-conv-cat");
    if (!cat) return;
    cat.addEventListener("change", app.onConverterCategory);
    var amt = box.querySelector("#gb-calc-conv-amt");
    if (amt) amt.addEventListener("input", app.computeConverter);
    box.querySelector("#gb-calc-conv-from").addEventListener("change", app.computeConverter);
    box.querySelector("#gb-calc-conv-to").addEventListener("change", app.computeConverter);
    var swap = box.querySelector("#gb-calc-conv-swap");
    if (swap) {
      swap.addEventListener("click", function () {
        var from = box.querySelector("#gb-calc-conv-from");
        var to = box.querySelector("#gb-calc-conv-to");
        var tmp = from.value;
        from.value = to.value;
        to.value = tmp;
        app.computeConverter();
      });
    }
  }

  app.bindEvents = function () {
    var box = root();
    if (!box) return;
    bindPadClicks(box);
    bindToolbar(box);
    bindInput(box);
    bindConverter(box);
  };

  app.pressKeyForTests = pressKey;
})(window.GBCalc);
