"use strict";

(function () {
  const DECIMAL_COMMA = /^(?:pt|es|fr|de|it|ru|nl|pl|tr|id|vi)(?:-|$)/i;

  function sheetId() {
    return window.__SHEET_INITIAL_ID || "current";
  }

  function wsIndex() {
    try {
      const v = parseInt(sessionStorage.getItem("sheet_active_index") || "0", 10);
      return isNaN(v) || v < 0 ? 0 : v;
    } catch (_) {
      return 0;
    }
  }

  function t(key, fallback) {
    if (window.SheetI18n && window.SheetI18n.t) return window.SheetI18n.t(key, fallback);
    if (typeof window.gbT === "function") return window.gbT(key, fallback);
    return fallback || key;
  }

  function localeTag() {
    if (window.__SHEET_LOCALE__) return String(window.__SHEET_LOCALE__);
    var root = document && document.documentElement;
    if (root && root.lang) return String(root.lang);
    if (window.GB_LOCALE) return String(window.GB_LOCALE);
    return "";
  }

  /**
   * Parses a user-typed bound. Accepts both "10.50" and pt-BR "10,50";
   * returns NaN for blanks, text or malformed grouping so callers never
   * substitute a default for an empty field.
   */
  function parseLocalizedNumber(raw, locale) {
    var text = raw == null ? "" : String(raw).trim();
    if (!text) return NaN;
    text = text.replace(/\u2212/g, "-").replace(/\u00a0/g, "").replace(/\s/g, "");
    if (!text) return NaN;
    var dots = (text.match(/\./g) || []).length;
    var commas = (text.match(/,/g) || []).length;
    var tag = locale == null ? localeTag() : String(locale);
    if (dots && commas) {
      var decimal = text.lastIndexOf(".") > text.lastIndexOf(",") ? "." : ",";
      var group = decimal === "." ? "," : ".";
      if (text.split(decimal).length !== 2) return NaN;
      var whole = text.split(decimal)[0];
      var groupPattern = group === "." ? /^-?\d{1,3}(?:\.\d{3})+$/ : /^-?\d{1,3}(?:,\d{3})+$/;
      if (whole.indexOf(group) >= 0 && !groupPattern.test(whole)) return NaN;
      text = whole.split(group).join("") + "." + text.split(decimal)[1];
    } else if (commas) {
      if (commas > 1) {
        if (DECIMAL_COMMA.test(tag) || !/^-?\d{1,3}(?:,\d{3})+$/.test(text)) return NaN;
        text = text.replace(/,/g, "");
      } else {
        text = text.replace(/,/g, ".");
      }
    } else if (dots > 1) {
      if (!/^-?\d{1,3}(?:\.\d{3})+$/.test(text)) return NaN;
      text = text.replace(/\./g, "");
    }
    if (!/^-?(?:\d+(?:\.\d+)?|\.\d+)$/.test(text)) return NaN;
    var value = Number(text);
    return isFinite(value) ? value : NaN;
  }

  function transportNumber(value) {
    return Object.is(value, -0) ? "0" : String(value);
  }

  /**
   * Reads both visible bounds. `ok` is false when either field is blank or
   * non-numeric, or when the range is reversed; no value is ever reused for
   * the missing side.
   */
  function readBetweenBounds(lowerRaw, upperRaw, locale) {
    var lowerText = lowerRaw == null ? "" : String(lowerRaw).trim();
    var upperText = upperRaw == null ? "" : String(upperRaw).trim();
    var required = t("sheet-cf-between-limits-required", "Enter both the minimum and the maximum.");
    if (!lowerText || !upperText) {
      return {
        ok: false,
        code: "missing-limit",
        focus: lowerText ? "upper" : "lower",
        message: required,
      };
    }
    var lower = parseLocalizedNumber(lowerText, locale);
    var upper = parseLocalizedNumber(upperText, locale);
    if (!isFinite(lower)) {
      return {
        ok: false,
        code: "invalid-lower",
        focus: "lower",
        message: t("validation-number-invalid", "Please enter a valid number"),
      };
    }
    if (!isFinite(upper)) {
      return {
        ok: false,
        code: "invalid-upper",
        focus: "upper",
        message: t("validation-number-invalid", "Please enter a valid number"),
      };
    }
    if (lower > upper) {
      return {
        ok: false,
        code: "reversed",
        focus: "upper",
        message: t("sheet-cf-between-order", "The end value must be greater than or equal to the start value."),
      };
    }
    var value = transportNumber(lower) + ":" + transportNumber(upper);
    return { ok: true, lower: lower, upper: upper, value: value, condition: "between:" + value };
  }

  function betweenMatches(value, lower, upper) {
    if (value == null || value === "") return false;
    var number = Number(value);
    if (!isFinite(number) || !isFinite(lower) || !isFinite(upper)) return false;
    return number >= lower && number <= upper;
  }

  function currentSelection() {
    const adv = window.SheetAdvanced;
    if (adv && adv.getSelection) return adv.getSelection();
    return null;
  }

  function applyRule(rule) {
    const sel = currentSelection();
    if (!sel) return Promise.resolve(null);
    const payload = {
      sheet_id: sheetId(),
      worksheet_index: wsIndex(),
      start_row: sel.startRow,
      start_col: sel.startCol,
      end_row: sel.endRow,
      end_col: sel.endCol,
      rule_type: rule.rule_type || "cellValue",
      condition: rule.condition || ">0",
      style: rule.style || { background: "#ffeb3b", color: "#000000" },
    };
    return fetch("/api/sheet/conditional-format", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(payload),
    })
      .then(function (r) { return r.json(); })
      .then(function (j) { return j.success !== false ? { success: true } : j; })
      .catch(function () { return null; });
  }

  function highlightGreaterThan(value) {
    return applyRule({ condition: ">" + value, style: { background: "#4caf50", color: "#ffffff" } });
  }

  function highlightLessThan(value) {
    return applyRule({ condition: "<" + value, style: { background: "#f44336", color: "#ffffff" } });
  }

  function applyBetween(lowerRaw, upperRaw, options) {
    var bounds = readBetweenBounds(
      lowerRaw,
      upperRaw,
      options && options.locale ? options.locale : localeTag()
    );
    if (!bounds.ok) {
      return Promise.resolve({ success: false, error: bounds.message, code: bounds.code });
    }
    return applyRule({
      rule_type: "between",
      condition: bounds.condition,
      style: (options && options.style) || { background: "#2196f3", color: "#ffffff" },
    });
  }

  function highlightBetween(v1, v2) {
    return applyBetween(v1, v2);
  }

  function highlightDuplicates() {
    return applyRule({
      rule_type: "duplicates",
      condition: "countif",
      style: { background: "#ff9800", color: "#000000" },
    });
  }

  function colorScale(minColor, maxColor) {
    return applyRule({
      rule_type: "colorScale",
      condition: "min:max",
      style: {
        background: minColor || "#fff3cd",
        color: "#000000",
        gradient_max: maxColor || "#c8e6c9",
      },
    });
  }

  function ensureStyles() {
    if (document.getElementById && document.getElementById("ss-rule-bounds-style")) return;
    if (!document.head || !document.createElement) return;
    var style = document.createElement("style");
    style.id = "ss-rule-bounds-style";
    style.textContent =
      ".ss-rule-bounds{display:grid;gap:.75rem;grid-template-columns:repeat(auto-fit,minmax(min(100%,10rem),1fr));}" +
      ".ss-rule-bounds[hidden]{display:none;}" +
      ".ss-rule-bounds label{display:flex;flex-direction:column;gap:6px;font-size:13px;color:var(--sheet-fg,var(--id-gray-100));}" +
      ".ss-rule-bounds input{inline-size:100%;min-inline-size:0;min-block-size:44px;padding:8px;background:var(--sheet-bg,var(--id-ink));border:1px solid var(--sheet-border,var(--id-gray-400));border-radius:var(--id-radius-sm);color:var(--sheet-fg,var(--id-gray-100));font-size:1rem;}" +
      ".ss-rule-error{color:var(--id-danger-icon,#f87171);font-size:var(--id-text-xs);}" +
      ".ss-rule-error[hidden]{display:none;}";
    document.head.appendChild(style);
  }

  function makeBoundField(labelText, name, placeholder) {
    var label = document.createElement("label");
    label.className = "ss-rule-bound";
    label.textContent = labelText;
    var input = document.createElement("input");
    input.type = "text";
    input.setAttribute("name", name);
    input.id = "cf-" + name;
    input.autocomplete = "off";
    input.inputMode = "decimal";
    input.placeholder = placeholder;
    input.setAttribute("aria-label", labelText);
    label.appendChild(input);
    return { label: label, input: input };
  }

  function appendAfter(parent, node, reference) {
    if (!parent) return node;
    if (parent.insertBefore && reference && reference.nextSibling) {
      parent.insertBefore(node, reference.nextSibling);
      return node;
    }
    parent.appendChild(node);
    return node;
  }

  function findControl(form, selector, name) {
    if (form.querySelector) {
      var found = form.querySelector(selector);
      if (found) return found;
    }
    if (form.elements && form.elements[name]) return form.elements[name];
    return null;
  }

  /**
   * Turns the server-rendered "one Value input" conditional-format dialog into
   * a rule editor: two labelled bounds shown only for Between, inline error
   * feedback, and one value for every other comparison.
   */
  function enhanceBetweenForm(form) {
    if (!form) return null;
    if (form.__sheetBetween) return form.__sheetBetween;
    var select = findControl(form, 'select[name="rule_type"]', "rule_type");
    var valueInput = findControl(form, 'input[name="value"]', "value");
    if (!select || !valueInput) return null;
    ensureStyles();

    var valueRow = valueInput.parentNode || form;
    var group = document.createElement("div");
    group.className = "ss-rule-bounds";
    group.setAttribute("data-sheet-rule-bounds", "between");
    var lower = makeBoundField(t("label-minimum", "Minimum"), "value_min", "10");
    var upper = makeBoundField(t("label-maximum", "Maximum"), "value_max", "20");
    group.appendChild(lower.label);
    group.appendChild(upper.label);

    var error = document.createElement("div");
    error.className = "ss-rule-error";
    error.id = "cf-between-error";
    error.setAttribute("role", "alert");
    error.setAttribute("aria-live", "polite");
    error.hidden = true;

    appendAfter(valueRow.parentNode || form, group, valueRow);
    appendAfter(group.parentNode || form, error, group);

    function clearError() {
      error.textContent = "";
      error.hidden = true;
    }

    function showError(message, focus) {
      error.textContent = message;
      error.hidden = false;
      var input = focus === "upper" ? upper.input : lower.input;
      if (input && input.focus) input.focus();
    }

    function sync() {
      var between = select.value === "between";
      group.hidden = !between;
      group.style.display = between ? "grid" : "none";
      valueRow.hidden = between;
      valueRow.style.display = between ? "none" : "";
      lower.input.disabled = !between;
      upper.input.disabled = !between;
      if (!between) {
        clearError();
        return;
      }
      if (valueInput.value && !lower.input.value && !upper.input.value) {
        var parts = String(valueInput.value).split(":");
        if (parts.length === 2) {
          lower.input.value = parts[0] || "";
          upper.input.value = parts[1] || "";
        }
      }
    }

    function validate(event) {
      if (select.value !== "between") {
        clearError();
        return { ok: true };
      }
      var bounds = readBetweenBounds(lower.input.value, upper.input.value, localeTag());
      if (!bounds.ok) {
        showError(bounds.message, bounds.focus);
        if (event && event.preventDefault) event.preventDefault();
        if (event && event.stopImmediatePropagation) event.stopImmediatePropagation();
        return bounds;
      }
      clearError();
      valueInput.value = bounds.value;
      return bounds;
    }

    function onConfigRequest(event) {
      if (select.value !== "between") return;
      var bounds = readBetweenBounds(lower.input.value, upper.input.value, localeTag());
      if (!bounds.ok) {
        showError(bounds.message, bounds.focus);
        if (event && event.preventDefault) event.preventDefault();
        return;
      }
      clearError();
      valueInput.value = bounds.value;
      if (event && event.detail && event.detail.parameters) {
        event.detail.parameters.value = bounds.value;
      }
    }

    var handle = {
      form: form,
      lower: lower.input,
      upper: upper.input,
      error: error,
      group: group,
      valueInput: valueInput,
      valueRow: valueRow,
      sync: sync,
      validate: validate,
      read: function () {
        return readBetweenBounds(lower.input.value, upper.input.value, localeTag());
      },
    };
    form.__sheetBetween = handle;

    select.addEventListener("change", sync);
    lower.input.addEventListener("input", clearError);
    upper.input.addEventListener("input", clearError);
    form.addEventListener("submit", validate, true);
    form.addEventListener("htmx:configRequest", onConfigRequest);
    sync();
    return handle;
  }

  function autoEnhance() {
    if (!document.getElementById) return;
    var form = document.getElementById("cf-form");
    if (form) enhanceBetweenForm(form);
  }

  window.SheetConditional = {
    applyRule: applyRule,
    highlightGreaterThan: highlightGreaterThan,
    highlightLessThan: highlightLessThan,
    highlightBetween: highlightBetween,
    applyBetween: applyBetween,
    betweenMatches: betweenMatches,
    readBetweenBounds: readBetweenBounds,
    parseLocalizedNumber: parseLocalizedNumber,
    enhanceBetweenForm: enhanceBetweenForm,
    highlightDuplicates: highlightDuplicates,
    colorScale: colorScale,
  };

  if (document && document.addEventListener) {
    document.addEventListener("htmx:afterSwap", autoEnhance);
    document.addEventListener("gb-sheet-tab", autoEnhance);
  }
  setTimeout(autoEnhance, 0);
})();
