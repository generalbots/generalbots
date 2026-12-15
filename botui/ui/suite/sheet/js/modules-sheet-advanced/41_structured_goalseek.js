"use strict";

(function () {
  const S = window.SheetStructured;
  const t = S.t;
  const MAX_ITER = 80;
  const MAX_BRACKET = 50;
  const LIMIT = 1e9;
  const TOL = 1e-6;
  const NUM = "(-?(?:\\d+(?:\\.\\d*)?|\\.\\d+))";

  let activeDialog = null;

  function fmt(value) {
    return String(Math.round(value * 1e6) / 1e6);
  }

  function evalNumericTerm(term) {
    const factors = term.split(/[*/]/);
    const ops = term.match(/[*/]/g) || [];
    let result = Number(factors[0]);
    if (!Number.isFinite(result)) return null;
    for (let i = 0; i < ops.length; i++) {
      const operand = Number(factors[i + 1]);
      if (!Number.isFinite(operand)) return null;
      if (ops[i] === "*") result *= operand;
      else {
        if (operand === 0) return null;
        result /= operand;
      }
    }
    return result;
  }

  function linearModel(clean, variable) {
    const escaped = variable.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
    const varOnly = new RegExp("^" + escaped + "$");
    const varTimes = new RegExp("^" + escaped + "\\*" + NUM + "$");
    const timesVar = new RegExp("^(" + NUM + ")\\*" + escaped + "$");
    const varOver = new RegExp("^" + escaped + "/(" + NUM + ")$");
    const hasVar = new RegExp(escaped);
    const terms = clean.match(/[+-]?[^+-]+/g);
    if (!terms) return null;
    let slope = 0;
    let intercept = 0;
    for (let i = 0; i < terms.length; i++) {
      let term = terms[i];
      let sign = 1;
      if (term.charAt(0) === "+") term = term.slice(1);
      else if (term.charAt(0) === "-") { sign = -1; term = term.slice(1); }
      if (!term) return null;
      if (!hasVar.test(term)) {
        const constant = evalNumericTerm(term);
        if (constant === null) return null;
        intercept += sign * constant;
        continue;
      }
      let coefficient = null;
      let match = varOnly.exec(term);
      if (match) coefficient = 1;
      else if ((match = varTimes.exec(term))) coefficient = Number(match[1]);
      else if ((match = timesVar.exec(term))) coefficient = Number(match[1]);
      else if ((match = varOver.exec(term))) {
        if (Number(match[1]) === 0) return null;
        coefficient = 1 / Number(match[1]);
      }
      if (coefficient === null) return null;
      slope += sign * coefficient;
    }
    return { slope: slope, intercept: intercept };
  }

  function simpleModel(formula, changingRef, candidate, fallbackValue) {
    const clean = String(formula || "")
      .replace(/^\s*=/, "").replace(/\s+/g, "").replace(/\$/g, "").toUpperCase();
    const variable = String(changingRef || "").replace(/\$/g, "").toUpperCase();
    if (!clean) return S.numeric(fallbackValue);
    if (!variable) return null;
    const model = linearModel(clean, variable);
    if (!model) return null;
    return model.slope * candidate + model.intercept;
  }

  function evaluateAt(targetPos, changingPos, candidate) {
    const data = S.cellData(targetPos.row, targetPos.col);
    const formula = data && data.formula ? String(data.formula) : "";
    const evaluator = window.SheetAuditEval;
    if (evaluator && typeof evaluator.evaluate === "function" && formula) {
      const ctx = {
        resolve: function (sheetName, row, col) {
          if (row === changingPos.row && col === changingPos.col) {
            return { value: candidate, formula: "" };
          }
          const cell = S.cellData(row, col);
          return cell ? { value: cell.value, formula: cell.formula } : null;
        },
      };
      const result = evaluator.evaluate(formula, ctx);
      if (result && result.error) return { value: NaN, engine: "local" };
      return { value: S.numeric(result && result.value), engine: "local" };
    }
    const changingRef = S.refOf(changingPos.row, changingPos.col);
    const simple = simpleModel(formula, changingRef, candidate, data ? data.value : "");
    return { value: simple, engine: "simple" };
  }

  function solve(targetRef, targetValue, changingRef, onIteration) {
    const targetPos = S.parseRef(targetRef);
    const changingPos = S.parseRef(changingRef);
    const value = S.numeric(targetValue);
    if (!targetPos || !changingPos || value === null) {
      return { converged: false, reason: "invalid", iterations: [], engine: "simple" };
    }
    const start = S.numeric(S.cellValue(changingPos.row, changingPos.col));
    const origin = start === null ? 0 : start;
    const residual = function (x) {
      const evaluated = evaluateAt(targetPos, changingPos, x);
      if (evaluated.value === null || !Number.isFinite(evaluated.value)) return NaN;
      return evaluated.value - value;
    };
    const iterations = [];
    const record = function (index, x, r) {
      iterations.push({ index: index, value: x, residual: r });
      if (onIteration) onIteration(iterations[iterations.length - 1]);
    };
    let engine = "simple";
    const probe = evaluateAt(targetPos, changingPos, origin);
    engine = probe.engine;

    let lo = origin;
    let hi = origin;
    let flo = residual(lo);
    let fhi = flo;
    record(0, origin, flo);
    if (Number.isFinite(flo) && Math.abs(flo) <= TOL) {
      return { converged: true, value: origin, iterations: iterations, engine: engine, residual: flo };
    }
    let bracketed = false;
    for (let step = 1; step <= MAX_BRACKET; step++) {
      const span = Math.max(1, Math.abs(origin) * 0.1) * step;
      lo = Math.max(-LIMIT, origin - span);
      hi = Math.min(LIMIT, origin + span);
      flo = residual(lo);
      fhi = residual(hi);
      if (Number.isFinite(flo) && Math.abs(flo) <= TOL) {
        return { converged: true, value: lo, iterations: iterations, engine: engine, residual: flo };
      }
      if (Number.isFinite(fhi) && Math.abs(fhi) <= TOL) {
        return { converged: true, value: hi, iterations: iterations, engine: engine, residual: fhi };
      }
      if (Number.isFinite(flo) && Number.isFinite(fhi) && flo * fhi <= 0) {
        bracketed = true;
        break;
      }
    }
    if (!bracketed) {
      return { converged: false, reason: "nobacket", iterations: iterations, engine: engine };
    }
    let bestX = (lo + hi) / 2;
    let bestR = residual(bestX);
    for (let index = 1; index <= MAX_ITER; index++) {
      const mid = (lo + hi) / 2;
      const fmid = residual(mid);
      record(index, mid, fmid);
      if (!Number.isFinite(fmid)) break;
      if (Math.abs(fmid) <= TOL || Math.abs(hi - lo) <= TOL * Math.max(1, Math.abs(mid))) {
        bestX = mid;
        bestR = fmid;
        break;
      }
      bestX = mid;
      bestR = fmid;
      if (flo * fmid <= 0) {
        hi = mid;
        fhi = fmid;
      } else {
        lo = mid;
        flo = fmid;
      }
    }
    const converged = Number.isFinite(bestR) && Math.abs(bestR) <= TOL;
    return {
      converged: converged,
      value: bestX,
      residual: bestR,
      iterations: iterations,
      engine: engine,
      reason: converged ? "ok" : "maxiter",
    };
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
      if (cellText(changingPos.row, changingPos.col) !== preview.changingStart) return false;
      return true;
    }

    // Drop the reviewed result so Apply can never write a solution that does
    // not belong to the current destination (#3797). Editing after a solve
    // leaves an explicit "solve again" state instead of a silent stale answer.
    function clearPreview(announceStale) {
      lastSolution = null;
      reviewedPreview = null;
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
      lastSolution = solve(target, targetValue, changing);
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
      Promise.resolve(S.writeValue(changing, fmt(reviewed.proposed), "sheet-structured-goalseek", "Goal Seek"))
        .then(function (result) {
          if (!result || result.ok !== true) {
            if (previewStillValid()) apply.disabled = false;
            else clearPreview(true);
            const error = result && result.error ? result.error : t("sheet-structured-save-unconfirmed", "the workbook did not confirm the save");
            const message = result && result.partial
              ? t("sheet-structured-partial-applied", "Applied {changed} of {total} changes; {error}. Review the remaining cells.", {
                changed: String(result.changed), total: String(result.total), error: error,
              })
              : t("sheet-structured-apply-failed", "Not applied: {error}. The preview is still available.", { error: error });
            dialog.setStatus(message, true);
            S.notify(message, true);
            return;
          }
          reviewedPreview = null;
          lastSolution = null;
          stalePreview = false;
          const message = S.appliedMessage(result,
            "sheet-structured-goalseek-applied", "Wrote {value} to {cell}; undo is available.",
            "sheet-structured-goalseek-applied-local", "Applied {value} to {cell} in this browser only; the workbook was not changed.",
            { value: fmt(reviewed.proposed), cell: changing });
          dialog.setStatus(message, false);
          S.notify(message, false);
        });
    });
    dialog.footer.appendChild(run);
    dialog.footer.appendChild(apply);
    targetInput.focus();
  }

  window.SheetStructuredGoalSeek = { open: open, solve: solve, simpleModel: simpleModel };
})();
