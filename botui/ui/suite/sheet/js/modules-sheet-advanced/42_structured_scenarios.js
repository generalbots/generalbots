"use strict";

(function () {
  const S = window.SheetStructured;
  const t = S.t;
  const Shared = window.SheetStructuredScenariosShared;
  const MAX_CELLS = Shared.MAX_CELLS;
  let activeDialog = null;

  function closeActive() {
    if (activeDialog) {
      activeDialog.close();
      activeDialog = null;
    }
    if (window.SheetStructuredScenariosPreview) {
      window.SheetStructuredScenariosPreview.invalidate();
    }
  }

  function previewScenario(dialog, entry) {
    const Preview = window.SheetStructuredScenariosPreview;
    if (!Preview || !dialog || !dialog.previewNode) return;
    if (!entry) {
      dialog.previewNode.textContent = "";
      return;
    }
    function show(record) {
      if (!activeDialog || activeDialog !== dialog || !dialog.dialog.isConnected) return;
      dialog.previewNode.textContent = Preview.describe(record);
    }
    const record = Preview.preview(entry, { onDone: show });
    if (record && record.done) show(record);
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
          label.textContent = Shared.scenarioLabel(entry);
          row.appendChild(label);
          const recall = button("sheet-structured-scenario-recall", "Apply", "ss-structured-btn");
          recall.addEventListener("click", function () {
            if (recall.disabled) return;
            recall.disabled = true;
            dialog.scenarioId = entry.id;
            previewScenario(dialog, entry);
            const pending = recall.__gbPending;
            S.updateScope(dialog.scopeNode, pending && pending.length ? pending.length : entry.values.length);
            applyScenario(entry, dialog, recall);
          });
          row.appendChild(recall);
          const remove = button("sheet-structured-scenario-delete", "Delete", "ss-structured-btn ss-structured-danger");
          remove.addEventListener("click", function () {
            if (remove.disabled) return;
            Shared.removeEntry(dialog, entry, remove, render);
          });
          row.appendChild(remove);
          list.appendChild(row);
        });
      }
    }
    if (comparison) Shared.renderComparison(comparison, scenarios);
    const selected = scenarios.filter(function (entry) { return entry.id === dialog.scenarioId; })[0] || scenarios[0];
    previewScenario(dialog, selected);
  }

  function open() {
    closeActive();
    const dialog = S.createDialog("sheet-structured-scenarios", "Scenarios");
    activeDialog = dialog;
    dialog.body.appendChild(S.previewNote());
    if (Shared.isShared()) {
      dialog.body.appendChild(S.localNote(
        "sheet-structured-scenario-shared-note",
        "Saved scenarios live in this workbook and are shared across sessions."));
    } else {
      dialog.body.appendChild(S.localNote(
        "sheet-structured-local-note",
        "Local only — kept in this browser, not saved to the workbook."));
    }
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
    const previewNode = element("p", "ss-structured-scenario-preview");
    previewNode.setAttribute("role", "note");
    dialog.body.appendChild(previewNode);
    dialog.previewNode = previewNode;

    let refs = [];
    const initial = Shared.selectionRefs();
    if (initial.tooMany) {
      showError(cellsError, t("sheet-structured-scenario-too-many", "Select at most {count} cells.", { count: String(MAX_CELLS) }));
    } else {
      refs = initial.refs;
    }

    function renderCells() {
      cellsHost.innerHTML = "";
      refs.forEach(function (ref) {
        const pos = S.parseRef(ref);
        const value = pos ? (S.cellValue(pos.row, pos.col) == null ? "" : String(S.cellValue(pos.row, pos.col))) : "";
        const shown = value === "" ? t("sheet-structured-scenario-empty-value", "empty") : value;
        const chip = element("button", "scenario-cell-chip ss-structured-btn");
        chip.type = "button";
        chip.textContent = ref + " · " + shown + " ×";
        chip.setAttribute("aria-label", Shared.refMessage("sheet-structured-scenario-remove", "Remove {ref}", ref));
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
      const parsed = Shared.parseCellList(addInput.value);
      if (!parsed.refs.length && !parsed.invalid.length) {
        showError(cellsError, t("sheet-structured-scenario-enter-cells", "Enter at least one cell reference."));
        addInput.focus();
        return;
      }
      if (parsed.invalid.length) {
        showError(cellsError, parsed.invalid.map(function (ref) {
          return Shared.refMessage("sheet-structured-scenario-invalid-ref", "Cell “{ref}” was not found. Check the reference.", ref);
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
          return Shared.refMessage("sheet-structured-scenario-duplicate-ref", "Cell “{ref}” is already in the list.", ref);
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
      if (save.disabled) return;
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
        values = Shared.capture(refs);
      } catch (error) {
        showError(cellsError, Shared.refMessage("sheet-structured-scenario-invalid-ref", "Cell “{ref}” was not found. Check the reference.", error.ref));
        addInput.focus();
        return;
      }
      const entry = {
        id: "scenario-" + Date.now() + "-" + Math.floor(Math.random() * 1000),
        name: name,
        description: descriptionInput.value.trim(),
        values: values,
        sheetId: (window.__LOADED_SHEET && window.__LOADED_SHEET.id) || "current",
        worksheetId: String((window.__LOADED_SHEET && window.__LOADED_SHEET.worksheets || [])[S.worksheetIndex ? S.worksheetIndex() : 0]?.id || S.scopeInfo?.().worksheet || "current"),
        baseRevision: window.SheetVersion && window.SheetVersion.cursor
          ? window.SheetVersion.cursor((window.__LOADED_SHEET && window.__LOADED_SHEET.id) || "current") : null,
      };
      Shared.persistEntry(dialog, entry, save, {
        onSaved: function (savedEntry, shared) {
          resetFields();
          const message = shared
            ? t("sheet-structured-scenario-saved", "Scenario {name} saved.", { name: savedEntry.name })
            : t("sheet-structured-scenario-saved-local", "Scenario {name} saved in this browser only. Save the workbook to share it across sessions.", { name: savedEntry.name });
          dialog.setStatus(message, false);
          render();
        },
        onError: function () {
          nameInput.focus();
        },
      });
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
    Shared.loadFromWorkbook(dialog, render);
    nameInput.focus();
  }

  if (document && typeof document.addEventListener === "function") {
    document.addEventListener("gb-sheet-scenario-version-changed", function () {
      if (!activeDialog || !activeDialog.dialog.isConnected) return;
      const scenarios = S.state().scenarios;
      const selected = scenarios.filter(function (entry) { return entry.id === activeDialog.scenarioId; })[0] || scenarios[0];
      previewScenario(activeDialog, selected);
    });
  }

  window.SheetStructuredScenarios = { open: open, apply: applyScenario, capture: Shared.capture };
})();
