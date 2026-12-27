"use strict";

/*
 * #4840 — shared helpers for saved scenarios: cell-set parsing/capture,
 * comparison rendering and the workbook-backed save/load/delete transport.
 * Kept separate from the dialog module so both stay focused and under the
 * project's 450-line guideline.
 */
(function () {
  const S = window.SheetStructured;
  const t = S.t;
  const MAX_CELLS = 500;

  function element(tag, className) {
    const node = document.createElement(tag);
    if (className) node.className = className;
    return node;
  }

  function cellValueString(row, col) {
    const value = S.cellValue(row, col);
    return value == null ? "" : String(value);
  }

  // A ref list is either fully readable or rejected: no silent filtering.
  function parseCellList(raw) {
    const tokens = String(raw || "").split(/[\s,;]+/).filter(function (token) { return Boolean(token); });
    const refs = [];
    const invalid = [];
    tokens.forEach(function (token) {
      const pos = S.parseRef(token);
      if (!pos) invalid.push(token);
      else refs.push(S.refOf(pos.row, pos.col));
    });
    return { refs: refs, invalid: invalid };
  }

  function selectionRefs() {
    const adapter = window.SheetAdvanced;
    if (!adapter || typeof adapter.getSelection !== "function") return { refs: [], tooMany: false };
    let selection = null;
    try {
      selection = adapter.getSelection();
    } catch (_) {
      selection = null;
    }
    if (!selection) return { refs: [], tooMany: false };
    const rows = [Number(selection.startRow), Number(selection.endRow)];
    const cols = [Number(selection.startCol), Number(selection.endCol)];
    if (rows.concat(cols).some(function (value) { return !Number.isFinite(value); })) {
      return { refs: [], tooMany: false };
    }
    const startRow = Math.max(0, Math.min(rows[0], rows[1]));
    const endRow = Math.max(rows[0], rows[1]);
    const startCol = Math.max(0, Math.min(cols[0], cols[1]));
    const endCol = Math.max(cols[0], cols[1]);
    if ((endRow - startRow + 1) * (endCol - startCol + 1) > MAX_CELLS) return { refs: [], tooMany: true };
    const refs = [];
    for (let row = startRow; row <= endRow; row += 1) {
      for (let col = startCol; col <= endCol; col += 1) refs.push(S.refOf(row, col));
    }
    return { refs: refs, tooMany: false };
  }

  // Capture keeps every representable value: 0, false, negatives, decimals and
  // blanks round-trip instead of falling back to an empty string by truthiness.
  function capture(refs) {
    return (refs || []).map(function (ref) {
      const pos = S.parseRef(ref);
      if (!pos) {
        const error = new Error("invalid reference: " + ref);
        error.ref = String(ref);
        throw error;
      }
      return { ref: S.refOf(pos.row, pos.col), value: cellValueString(pos.row, pos.col) };
    });
  }

  function refMessage(key, fallback, ref) {
    return t(key, fallback, { ref: ref });
  }

  function valueOf(scenario, ref) {
    const found = scenario.values.filter(function (item) { return item.ref === ref; })[0];
    return found ? found.value : "";
  }

  function renderComparison(host, scenarios) {
    host.innerHTML = "";
    if (!scenarios.length) return;
    const refs = [];
    scenarios.forEach(function (scenario) {
      scenario.values.forEach(function (item) {
        if (refs.indexOf(item.ref) < 0) refs.push(item.ref);
      });
    });
    const caption = element("h3", "ss-structured-subtitle");
    caption.textContent = t("sheet-structured-scenario-compare", "Comparison");
    caption.setAttribute("data-i18n", "sheet-structured-scenario-compare");
    host.appendChild(caption);
    const html = ["<table class=\"ss-structured-grid\"><thead><tr>"];
    html.push("<th scope=\"col\">" + S.escapeHtml(t("sheet-structured-scenario-cell", "Cell")) + "</th>");
    scenarios.forEach(function (scenario) {
      html.push("<th scope=\"col\">" + S.escapeHtml(scenario.name) + "</th>");
    });
    html.push("<th scope=\"col\">" + S.escapeHtml(t("sheet-structured-scenario-current", "Current")) + "</th>");
    html.push("</tr></thead><tbody>");
    refs.forEach(function (ref) {
      const pos = S.parseRef(ref);
      html.push("<tr><th scope=\"row\">" + S.escapeHtml(ref) + "</th>");
      scenarios.forEach(function (scenario) {
        html.push("<td>" + S.escapeHtml(valueOf(scenario, ref)) + "</td>");
      });
      html.push("<td>" + S.escapeHtml(pos ? cellValueString(pos.row, pos.col) : "") + "</td>");
      html.push("</tr>");
    });
    html.push("</tbody></table>");
    host.innerHTML = html.join("");
  }

  function scenarioLabel(entry) {
    const count = entry.values.length;
    return entry.description
      ? entry.name + " — " + entry.description + " (" + count + ")"
      : entry.name + " (" + count + ")";
  }

  function isShared() {
    return Boolean(S.isSavedWorkbook && S.isSavedWorkbook());
  }

  function errorText(error) {
    return error && error.message ? error.message : String(error);
  }

  function loadFromWorkbook(dialog, onLoaded) {
    if (!isShared()) return Promise.resolve(false);
    return S.requestJson("/api/sheet/scenarios?sheet_id=" + encodeURIComponent(S.sheetId()), { method: "GET" })
      .then(function (payload) {
        const scenarios = Array.isArray(payload.scenarios) ? payload.scenarios : [];
        S.cacheScenarios(scenarios);
        if (typeof onLoaded === "function") onLoaded(scenarios);
        return true;
      })
      .catch(function (error) {
        const message = t("sheet-structured-scenario-sync-failed",
          "Could not load shared scenarios: {error}", { error: errorText(error) });
        if (dialog && dialog.dialog && dialog.dialog.isConnected) dialog.setStatus(message, true);
        return false;
      });
  }

  function persistEntry(dialog, entry, trigger, handlers) {
    if (!isShared()) {
      const next = S.state();
      next.scenarios.push(entry);
      if (S.save(next) !== true) {
        const message = t("sheet-structured-scenario-store-failed", "Could not save the scenario in this browser. Try again.");
        dialog.setStatus(message, true);
        S.notify(message, true);
        if (handlers && handlers.onError) handlers.onError();
        return Promise.resolve(false);
      }
      if (handlers && handlers.onSaved) handlers.onSaved(entry, false);
      return Promise.resolve(true);
    }
    if (trigger) trigger.disabled = true;
    return S.requestJson("/api/sheet/scenarios/save", {
      method: "POST",
      body: { sheet_id: S.sheetId(), scenario: entry },
    }).then(function (payload) {
      const scenarios = Array.isArray(payload.scenarios) ? payload.scenarios : [];
      S.cacheScenarios(scenarios);
      if (handlers && handlers.onSaved) handlers.onSaved(entry, true);
      return true;
    }).catch(function (error) {
      const message = t("sheet-structured-scenario-save-failed",
        "Could not save the scenario in the workbook: {error}", { error: errorText(error) });
      dialog.setStatus(message, true);
      S.notify(message, true);
      if (handlers && handlers.onError) handlers.onError();
      return false;
    }).then(function (result) {
      if (trigger) trigger.disabled = false;
      return result;
    });
  }

  function removeEntry(dialog, entry, trigger, onRemoved) {
    if (!isShared()) {
      S.mutate(function (state) {
        state.scenarios = state.scenarios.filter(function (item) { return item.id !== entry.id; });
      });
      if (typeof onRemoved === "function") onRemoved();
      return Promise.resolve(true);
    }
    if (trigger) trigger.disabled = true;
    return S.requestJson("/api/sheet/scenarios/delete", {
      method: "POST",
      body: { sheet_id: S.sheetId(), scenario_id: entry.id },
    }).then(function (payload) {
      S.cacheScenarios(Array.isArray(payload.scenarios) ? payload.scenarios : []);
      const message = t("sheet-structured-scenario-deleted", "Scenario {name} deleted.", { name: entry.name });
      dialog.setStatus(message, false);
      if (typeof onRemoved === "function") onRemoved();
      return true;
    }).catch(function (error) {
      const message = t("sheet-structured-scenario-delete-failed",
        "Could not delete the scenario: {error}", { error: errorText(error) });
      dialog.setStatus(message, true);
      S.notify(message, true);
      return false;
    }).then(function (result) {
      if (trigger) trigger.disabled = false;
      return result;
    });
  }

  window.SheetStructuredScenariosShared = {
    MAX_CELLS: MAX_CELLS,
    parseCellList: parseCellList,
    selectionRefs: selectionRefs,
    capture: capture,
    refMessage: refMessage,
    valueOf: valueOf,
    renderComparison: renderComparison,
    scenarioLabel: scenarioLabel,
    isShared: isShared,
    loadFromWorkbook: loadFromWorkbook,
    persistEntry: persistEntry,
    removeEntry: removeEntry,
  };
})();
