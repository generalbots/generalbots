"use strict";

(function () {
  const S = window.SheetStructured;
  const t = S.t;
  const MAX_CELLS = 500;
  let activeDialog = null;

  function closeActive() {
    if (activeDialog) {
      activeDialog.close();
      activeDialog = null;
    }
  }

  function element(tag, className) {
    const node = document.createElement(tag);
    if (className) node.className = className;
    return node;
  }

  function fieldRow(labelKey, fallback, control) {
    const row = element("label", "ss-structured-field");
    const caption = element("span");
    caption.textContent = t(labelKey, fallback);
    caption.setAttribute("data-i18n", labelKey);
    control.style.width = "100%";
    row.appendChild(caption);
    row.appendChild(control);
    return row;
  }

  function errorLine(className) {
    const node = element("p", "ss-structured-field-error " + className);
    node.setAttribute("role", "alert");
    node.hidden = true;
    return node;
  }

  function showError(node, message) {
    if (!node) return;
    node.textContent = message || "";
    node.hidden = !message;
  }

  function textInput(className) {
    const node = element("input", "ss-structured-input" + (className ? " " + className : ""));
    node.type = "text";
    return node;
  }

  function button(labelKey, fallback, className) {
    const node = element("button", className || "ss-structured-btn");
    node.type = "button";
    node.textContent = t(labelKey, fallback);
    node.setAttribute("data-i18n", labelKey);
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

  function applyScenario(entry, dialog, trigger) {
    const stored = trigger && trigger.__gbPending;
    const entries = stored && stored.length ? stored
      : entry.values.map(function (item) { return { ref: item.ref, value: item.value }; });
    const atomic = window.SheetAPI && typeof window.SheetAPI.applyScenario === "function"
      ? window.SheetAPI.applyScenario({
        id: entry.id,
        name: entry.name,
        sheetId: entry.sheetId || (window.__LOADED_SHEET && window.__LOADED_SHEET.id) || "current",
        worksheetId: entry.worksheetId || String((window.__LOADED_SHEET && window.__LOADED_SHEET.worksheets || [])[S.worksheetIndex ? S.worksheetIndex() : 0]?.id || S.scopeInfo?.().worksheet || "current"),
        baseRevision: entry.baseRevision == null ? null : entry.baseRevision,
        values: entries,
      })
      : null;
    return Promise.resolve(atomic || S.writeValues(entries, "sheet-structured-scenarios", "Scenarios", { reconcile: true }))
      .then(function (result) {
        if (!result || result.ok !== true) {
          if (trigger) {
            trigger.disabled = false;
            trigger.__gbPending = result && result.pending && result.pending.length ? result.pending : entries;
          }
          const message = S.failureMessage(result);
          if (dialog) dialog.setStatus(message, true);
          S.notify(message, true);
          return false;
        }
        if (trigger) { trigger.disabled = false; trigger.__gbPending = null; }
        const message = result.reconciled > 0 && result.written === 0
          ? t("sheet-structured-save-reconciled", "The workbook had already accepted the earlier edit; {count} cell(s) now match it.", {
            count: String(result.reconciled),
          })
          : S.appliedMessage(result,
            "sheet-structured-scenario-applied", "Scenario {name} applied.",
            "sheet-structured-scenario-applied-local", "Scenario {name} applied in this browser only; the workbook was not changed.",
            { name: entry.name });
        if (dialog) dialog.setStatus(message, false);
        S.notify(message, false);
        render();
        return true;
      });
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

  function render() {
    if (!activeDialog || !activeDialog.dialog.isConnected) return;
    const dialog = activeDialog;
    const list = dialog.body.querySelector(".ss-structured-scenario-list");
    const comparison = dialog.body.querySelector(".ss-structured-scenario-compare-host");
    const scenarios = S.state().scenarios;
    if (list) {
      list.innerHTML = "";
      if (!scenarios.length) {
        const empty = element("p", "ss-structured-empty");
        empty.textContent = t("sheet-structured-scenario-empty", "No scenarios saved yet.");
        empty.setAttribute("data-i18n", "sheet-structured-scenario-empty");
        list.appendChild(empty);
      } else {
        scenarios.forEach(function (entry) {
          const row = element("div", "ss-structured-list-row");
          const label = element("span");
          label.textContent = scenarioLabel(entry);
          row.appendChild(label);
          const recall = button("sheet-structured-scenario-recall", "Apply", "ss-structured-btn");
          recall.addEventListener("click", function () {
            if (recall.disabled) return;
            recall.disabled = true;
            const pending = recall.__gbPending;
            S.updateScope(dialog.scopeNode, pending && pending.length ? pending.length : entry.values.length);
            applyScenario(entry, dialog, recall);
          });
          row.appendChild(recall);
          const remove = button("sheet-structured-scenario-delete", "Delete", "ss-structured-btn ss-structured-danger");
          remove.addEventListener("click", function () {
            S.mutate(function (state) {
              state.scenarios = state.scenarios.filter(function (item) { return item.id !== entry.id; });
            });
            render();
          });
          row.appendChild(remove);
          list.appendChild(row);
        });
      }
    }
    if (comparison) renderComparison(comparison, scenarios);
  }

  function open() {
    closeActive();
    const dialog = S.createDialog("sheet-structured-scenarios", "Scenarios");
    activeDialog = dialog;
    dialog.body.appendChild(S.previewNote());
    const scope = S.scopeLine(0);
    dialog.body.appendChild(scope);
    dialog.scopeNode = scope;

    const form = element("div", "ss-structured-form");
    const nameInput = textInput();
    nameInput.setAttribute("maxlength", "120");
    form.appendChild(fieldRow("sheet-structured-scenario-name", "Scenario name", nameInput));
    const nameError = errorLine("ss-structured-scenario-name-error");
    form.appendChild(nameError);

    const descriptionInput = textInput();
    descriptionInput.setAttribute("maxlength", "280");
    form.appendChild(fieldRow("sheet-structured-scenario-description", "Description", descriptionInput));

    const valuesField = element("div", "ss-structured-field");
    const valuesCaption = element("span");
    valuesCaption.textContent = t("sheet-structured-scenario-cells", "Values to save");
    valuesCaption.setAttribute("data-i18n", "sheet-structured-scenario-cells");
    valuesField.appendChild(valuesCaption);
    const cellsHost = element("div", "scenario-cells ss-structured-scenario-cells");
    valuesField.appendChild(cellsHost);
    const count = element("p", "ss-structured-scenario-count");
    valuesField.appendChild(count);
    const addField = element("label", "ss-structured-field ss-structured-scenario-add-field");
    const addCaption = element("span");
    addCaption.textContent = t("sheet-structured-scenario-add-cells", "Add cells (comma-separated)");
    addCaption.setAttribute("data-i18n", "sheet-structured-scenario-add-cells");
    addField.appendChild(addCaption);
    const addLine = element("div", "ss-structured-scenario-add-line");
    const addInput = textInput();
    addInput.setAttribute("placeholder", t("sheet-structured-scenario-add-cells", "Add cells (comma-separated)"));
    addInput.setAttribute("data-i18n-placeholder", "sheet-structured-scenario-add-cells");
    addInput.setAttribute("aria-label", t("sheet-structured-scenario-add-cells", "Add cells (comma-separated)"));
    addInput.setAttribute("data-i18n-aria-label", "sheet-structured-scenario-add-cells");
    const addButton = button("sheet-structured-scenario-add", "Add", "ss-structured-btn");
    addLine.appendChild(addInput);
    addLine.appendChild(addButton);
    addField.appendChild(addLine);
    valuesField.appendChild(addField);
    const cellsError = errorLine("ss-structured-scenario-cells-error");
    valuesField.appendChild(cellsError);
    form.appendChild(valuesField);
    dialog.body.appendChild(form);

    const list = element("div", "ss-structured-list ss-structured-scenario-list");
    dialog.body.appendChild(list);
    const comparison = element("div", "ss-structured-scenario-compare-host");
    dialog.body.appendChild(comparison);

    let refs = [];
    const initial = selectionRefs();
    if (initial.tooMany) {
      showError(cellsError, t("sheet-structured-scenario-too-many", "Select at most {count} cells.", { count: String(MAX_CELLS) }));
    } else {
      refs = initial.refs;
    }

    function renderCells() {
      cellsHost.innerHTML = "";
      refs.forEach(function (ref) {
        const pos = S.parseRef(ref);
        const value = pos ? cellValueString(pos.row, pos.col) : "";
        const shown = value === "" ? t("sheet-structured-scenario-empty-value", "empty") : value;
        const chip = element("button", "scenario-cell-chip ss-structured-btn");
        chip.type = "button";
        chip.textContent = ref + " · " + shown + " ×";
        chip.setAttribute("aria-label", refMessage("sheet-structured-scenario-remove", "Remove {ref}", ref));
        chip.addEventListener("click", function () {
          refs = refs.filter(function (item) { return item !== ref; });
          showError(cellsError, "");
          renderCells();
        });
        cellsHost.appendChild(chip);
      });
      count.textContent = t("sheet-structured-scenario-cells-count", "{count} cells", { count: String(refs.length) });
      S.updateScope(scope, refs.length);
    }

    function addCells() {
      const parsed = parseCellList(addInput.value);
      if (!parsed.refs.length && !parsed.invalid.length) {
        showError(cellsError, t("sheet-structured-scenario-enter-cells", "Enter at least one cell reference."));
        addInput.focus();
        return;
      }
      if (parsed.invalid.length) {
        showError(cellsError, parsed.invalid.map(function (ref) {
          return refMessage("sheet-structured-scenario-invalid-ref", "Cell “{ref}” was not found. Check the reference.", ref);
        }).join(" "));
        addInput.focus();
        return;
      }
      const next = refs.slice();
      const duplicates = [];
      parsed.refs.forEach(function (ref) {
        if (next.indexOf(ref) >= 0) duplicates.push(ref);
        else next.push(ref);
      });
      if (duplicates.length) {
        showError(cellsError, duplicates.map(function (ref) {
          return refMessage("sheet-structured-scenario-duplicate-ref", "Cell “{ref}” is already in the list.", ref);
        }).join(" "));
        addInput.focus();
        return;
      }
      if (next.length > MAX_CELLS) {
        showError(cellsError, t("sheet-structured-scenario-too-many", "Select at most {count} cells.", { count: String(MAX_CELLS) }));
        addInput.focus();
        return;
      }
      refs = next;
      addInput.value = "";
      showError(cellsError, "");
      renderCells();
      addInput.focus();
    }

    function resetFields() {
      nameInput.value = "";
      descriptionInput.value = "";
      addInput.value = "";
      refs = [];
      showError(nameError, "");
      showError(cellsError, "");
      renderCells();
    }

    const save = button("sheet-structured-scenario-save", "Save scenario", "ss-structured-btn ss-structured-primary");
    save.addEventListener("click", function () {
      showError(nameError, "");
      showError(cellsError, "");
      const name = nameInput.value.trim();
      const duplicate = name
        ? S.state().scenarios.some(function (entry) {
          return String(entry.name || "").trim().toLowerCase() === name.toLowerCase();
        })
        : false;
      let nameInvalid = false;
      let cellsInvalid = false;
      if (!name) {
        showError(nameError, t("sheet-structured-scenario-name-required", "Give the scenario a name."));
        nameInvalid = true;
      } else if (duplicate) {
        showError(nameError, t("sheet-structured-scenario-name-duplicate", "A scenario named “{name}” already exists.", { name: name }));
        nameInvalid = true;
      }
      if (!refs.length) {
        showError(cellsError, t("sheet-structured-scenario-no-cells", "Choose at least one cell to save."));
        cellsInvalid = true;
      }
      if (nameInvalid) {
        nameInput.focus();
        return;
      }
      if (cellsInvalid) {
        addInput.focus();
        return;
      }
      let values;
      try {
        values = capture(refs);
      } catch (error) {
        showError(cellsError, refMessage("sheet-structured-scenario-invalid-ref", "Cell “{ref}” was not found. Check the reference.", error.ref));
        addInput.focus();
        return;
      }
      const entry = {
        id: "scenario-" + Date.now() + "-" + Math.floor(Math.random() * 1000),
        name: name,
        description: descriptionInput.value.trim(),
        values: values,
        sheetId: sheetId(),
        worksheetId: String((window.__LOADED_SHEET && window.__LOADED_SHEET.worksheets || [])[S.worksheetIndex ? S.worksheetIndex() : 0]?.id || S.scopeInfo?.().worksheet || "current"),
        baseRevision: window.SheetVersion && window.SheetVersion.cursor
          ? window.SheetVersion.cursor(sheetId()) : null,
      };
      if (window.SheetAPI && typeof window.SheetAPI.saveScenario === "function") {
        Promise.resolve(window.SheetAPI.saveScenario(entry)).catch(function () {});
      }
      const next = S.state();
      next.scenarios.push(entry);
      if (S.save(next) !== true) {
        const message = t("sheet-structured-scenario-store-failed", "Could not save the scenario in this browser. Try again.");
        dialog.setStatus(message, true);
        S.notify(message, true);
        nameInput.focus();
        return;
      }
      resetFields();
      dialog.setStatus(t("sheet-structured-scenario-saved", "Scenario {name} saved.", { name: name }), false);
      render();
    });
    dialog.footer.appendChild(save);
    addButton.addEventListener("click", addCells);
    addInput.addEventListener("keydown", function (event) {
      if (event.key !== "Enter") return;
      event.preventDefault();
      addCells();
    });
    renderCells();
    render();
    nameInput.focus();
  }

  window.SheetStructuredScenarios = { open: open, apply: applyScenario, capture: capture };
})();
