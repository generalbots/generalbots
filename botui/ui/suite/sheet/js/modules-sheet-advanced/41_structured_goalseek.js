"use strict";

(function () {
  const S = window.SheetStructured;
  const t = S.t;
  const Solver = window.SheetStructuredGoalSeekSolver;

  let activeDialog = null;

  function fmt(value) {
    return String(Math.round(value * 1e6) / 1e6);
  }

  function fieldRow(labelKey, fallback, control) {
    const row = document.createElement("label");
    row.className = "ss-structured-field";
    const caption = document.createElement("span");
    caption.textContent = t(labelKey, fallback);
    caption.setAttribute("data-i18n", labelKey);
    control.style.width = "100%";
    row.appendChild(caption);
    row.appendChild(control);
    return row;
  }

  function button(labelKey, fallback, className) {
    const node = document.createElement("button");
    node.type = "button";
    node.className = className || "ss-structured-btn";
    node.textContent = t(labelKey, fallback);
    node.setAttribute("data-i18n", labelKey);
    return node;
  }

  function renderIterations(host, iterations) {
    host.innerHTML = "";
    const shown = iterations.slice(-12);
    const html = ["<table class=\"ss-structured-grid ss-structured-iterations\"><thead><tr>"];
    html.push("<th scope=\"col\">" + S.escapeHtml(t("sheet-structured-goalseek-iterations", "Iterations")) + "</th>");
    html.push("<th scope=\"col\">" + S.escapeHtml(t("sheet-structured-goalseek-value-col", "Value")) + "</th>");
    html.push("<th scope=\"col\">" + S.escapeHtml(t("sheet-structured-goalseek-residual", "Residual")) + "</th>");
    html.push("</tr></thead><tbody>");
    shown.forEach(function (item) {
      html.push("<tr><td>" + item.index + "</td><td>" + S.escapeHtml(fmt(item.value)) + "</td><td>" + S.escapeHtml(fmt(item.residual)) + "</td></tr>");
    });
    html.push("</tbody></table>");
    host.innerHTML = html.join("");
  }

  function upperRef(value) {
    return String(value == null ? "" : value).trim().toUpperCase();
  }

  function sheetContext() {
    let workbook = "current";
    if (window.__LOADED_SHEET && window.__LOADED_SHEET.id) workbook = String(window.__LOADED_SHEET.id);
    else if (window.__SHEET_INITIAL_ID) workbook = String(window.__SHEET_INITIAL_ID);
    let worksheet = 0;
    try { worksheet = Math.max(0, parseInt(sessionStorage.getItem("sheet_active_index") || "0", 10) || 0); } catch (_) {   }
    return { workbook: workbook, worksheet: worksheet, grid: window.SheetVirtualGrid || null };
  }

  function cellText(row, col) {
    const data = S.cellData(row, col);
    if (!data) return "";
    if (data.value != null && String(data.value) !== "") return String(data.value);
    return data.formula ? String(data.formula) : "";
  }

  function formulaOf(row, col) {
    const data = S.cellData(row, col);
    return data && data.formula ? String(data.formula) : "";
  }

  // Freeze the destination, goal, source cell and workbook revision the user
  // reviewed. Apply writes only this snapshot (#3797).
  function capturePreview(target, goal, changing, solution) {
    const targetPos = S.parseRef(target);
    const changingPos = S.parseRef(changing);
    if (!targetPos || !changingPos) return null;
    const context = sheetContext();
    return Object.freeze({
      target: target, goal: goal, changing: changing, proposed: solution.value,
      targetFormula: formulaOf(targetPos.row, targetPos.col),
      changingStart: cellText(changingPos.row, changingPos.col),
      workbook: context.workbook, worksheet: context.worksheet, grid: context.grid,
    });
  }

  function open() {
    if (activeDialog) activeDialog.close();
    const dialog = S.createDialog("sheet-structured-goalseek", "Goal Seek");
    activeDialog = dialog;
    dialog.body.appendChild(S.previewNote());
    const scope = S.scopeLine(1);
    dialog.body.appendChild(scope);

    const form = document.createElement("div");
    form.className = "ss-structured-form";
    const targetInput = document.createElement("input");
    targetInput.type = "text";
    targetInput.className = "ss-structured-input";
    const valueInput = document.createElement("input");
    valueInput.type = "number";
    valueInput.className = "ss-structured-input";
    valueInput.step = "any";
    const changingInput = document.createElement("input");
    changingInput.type = "text";
    changingInput.className = "ss-structured-input";
    const selection = window.SheetAdvanced && window.SheetAdvanced.getSelection ? window.SheetAdvanced.getSelection() : null;
    if (selection) {
      targetInput.value = S.refOf(selection.startRow, selection.startCol);
      changingInput.value = targetInput.value;
    }
    form.appendChild(fieldRow("sheet-structured-goalseek-target", "Set cell", targetInput));
    form.appendChild(fieldRow("sheet-structured-goalseek-value", "To value", valueInput));
    form.appendChild(fieldRow("sheet-structured-goalseek-changing", "By changing cell", changingInput));
    dialog.body.appendChild(form);

    const engine = document.createElement("p");
    engine.className = "ss-structured-goalseek-engine";
    dialog.body.appendChild(engine);
    const result = document.createElement("p");
    result.className = "ss-structured-goalseek-result";
    dialog.body.appendChild(result);
    const iterations = document.createElement("div");
    iterations.className = "ss-structured-table-host";
    dialog.body.appendChild(iterations);

    const run = button("sheet-structured-goalseek-run", "Solve", "ss-structured-btn ss-structured-primary");
    const apply = button("sheet-structured-apply", "Apply", "ss-structured-btn");
    apply.disabled = true;

    let lastSolution = null;
    let reviewedPreview = null;
    let stalePreview = false;
    // A timed-out attempt may still have been accepted by the workbook. The
    // next click reconciles the cell before resending, so the same write is
    // never sent twice (#3809).
    let uncertainRetry = false;

    function resetApplyLabel() {
      apply.textContent = t("sheet-structured-apply", "Apply");
      apply.setAttribute("data-i18n", "sheet-structured-apply");
    }

    function currentInputs() {
      return {
        target: upperRef(targetInput.value),
        goal: S.numeric(valueInput.value),
        changing: upperRef(changingInput.value),
      };
    }

    function previewStillValid() {
      const preview = reviewedPreview;
      if (!preview) return false;
      const inputs = currentInputs();
      if (inputs.target !== preview.target || inputs.changing !== preview.changing || inputs.goal !== preview.goal) return false;
      const context = sheetContext();
      if (context.workbook !== preview.workbook || context.worksheet !== preview.worksheet || context.grid !== preview.grid) return false;
      const targetPos = S.parseRef(preview.target);
      const changingPos = S.parseRef(preview.changing);
      if (!targetPos || !changingPos) return false;
      if (formulaOf(targetPos.row, targetPos.col) !== preview.targetFormula) return false;
      const changingText = cellText(changingPos.row, changingPos.col);
      // After a timeout the workbook may already hold the proposed value: the
      // reconcile retry stays valid, but any other edit still invalidates it.
      if (uncertainRetry && changingText === fmt(preview.proposed)) return true;
      if (changingText !== preview.changingStart) return false;
      return true;
    }

    // Drop the reviewed result so Apply can never write a solution that does
    // not belong to the current destination (#3797). Editing after a solve
    // leaves an explicit "solve again" state instead of a silent stale answer.
    function clearPreview(announceStale) {
      lastSolution = null;
      reviewedPreview = null;
      uncertainRetry = false;
      apply.disabled = true;
      result.textContent = "";
      iterations.innerHTML = "";
      if (announceStale) {
        stalePreview = true;
        apply.textContent = t("sheet-structured-goalseek-apply-stale", "Re-solve first");
        apply.setAttribute("data-i18n", "sheet-structured-goalseek-apply-stale");
        const message = t("sheet-structured-goalseek-stale", "The inputs changed. Solve again.");
        result.textContent = message;
        dialog.setStatus(message, true);
      } else {
        stalePreview = false;
        resetApplyLabel();
      }
    }

    function invalidateFromInput() {
      if (reviewedPreview || lastSolution || stalePreview) return clearPreview(true);
      // A consumed solution is no longer valid for the edited inputs either.
      result.textContent = "";
      iterations.innerHTML = "";
    }

    form.addEventListener("input", invalidateFromInput);
    form.addEventListener("change", invalidateFromInput);

    run.addEventListener("click", function () {
      clearPreview(false);
      const targetValue = S.numeric(valueInput.value);
      const target = upperRef(targetInput.value);
      const changing = upperRef(changingInput.value);
      if (targetValue === null || !S.parseRef(target) || !S.parseRef(changing)) {
        dialog.setStatus(t("sheet-structured-goalseek-invalid", "Enter numeric values for the target and changing cells."), true);
        valueInput.focus();
        return;
      }
      lastSolution = Solver.solve(target, targetValue, changing);
      engine.textContent = lastSolution.engine === "local"
        ? t("sheet-structured-goalseek-engine-local", "Engine: local formula evaluator.")
        : t("sheet-structured-goalseek-engine-simple", "Engine: simple-dependency mode (direct/linear).");
      renderIterations(iterations, lastSolution.iterations);
      if (lastSolution.converged) {
        reviewedPreview = capturePreview(target, targetValue, changing, lastSolution);
        result.textContent = t("sheet-structured-goalseek-result", "Solution") + ": " + fmt(lastSolution.value);
        dialog.setStatus(t("sheet-structured-goalseek-converged", "Converged in {count} iterations.", { count: String(lastSolution.iterations.length) }), false);
        apply.disabled = false;
      } else if (lastSolution.reason === "nobacket") {
        dialog.setStatus(t("sheet-structured-goalseek-nobacket", "Could not bracket the target; try another value."), true);
        apply.disabled = true;
      } else {
        dialog.setStatus(t("sheet-structured-goalseek-maxiter", "No convergence after {count} iterations.", { count: String(lastSolution.iterations.length) }), true);
        apply.disabled = true;
      }
    });

    apply.addEventListener("click", function () {
      const reviewed = reviewedPreview;
      if (!reviewed) {
        clearPreview(true);
        return;
      }
      if (!previewStillValid()) {
        clearPreview(true);
        return;
      }
      apply.disabled = true;
      const changing = reviewed.changing;
      const proposed = fmt(reviewed.proposed);
      Promise.resolve(S.writeValue(changing, proposed, "sheet-structured-goalseek", "Goal Seek", {
        reconcile: uncertainRetry,
        uncertain: uncertainRetry,
      }))
        .then(function (result) {
          if (!result || result.ok !== true) {
            uncertainRetry = Boolean(result && result.uncertain);
            if (previewStillValid()) apply.disabled = false;
            else clearPreview(true);
            const message = S.failureMessage(result);
            dialog.setStatus(message, true);
            S.notify(message, true);
            return;
          }
          reviewedPreview = null;
          lastSolution = null;
          stalePreview = false;
          uncertainRetry = false;
          const message = result.reconciled > 0 && result.written === 0
            ? t("sheet-structured-save-reconciled", "The workbook had already accepted the earlier edit; {count} cell(s) now match it.", {
              count: String(result.reconciled),
            })
            : S.appliedMessage(result,
              "sheet-structured-goalseek-applied", "Wrote {value} to {cell}; undo is available.",
              "sheet-structured-goalseek-applied-local", "Applied {value} to {cell} in this browser only; the workbook was not changed.",
              { value: proposed, cell: changing });
          dialog.setStatus(message, false);
          S.notify(message, false);
        });
    });
    dialog.footer.appendChild(run);
    dialog.footer.appendChild(apply);
    targetInput.focus();
  }

  window.SheetStructuredGoalSeek = {
    open: open,
    solve: Solver.solve,
    simpleModel: Solver.simpleModel,
  };
})();
