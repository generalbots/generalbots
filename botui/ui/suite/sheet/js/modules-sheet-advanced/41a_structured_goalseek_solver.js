"use strict";

// #3879 — Goal Seek math, kept out of 41_structured_goalseek.js so the dialog
// stays below the file-size limit. It solves supported linear formulas
// directly and otherwise brackets the target with bounded adaptive expansion,
// recording every probe — including the winning candidate.
(function () {
  const S = window.SheetStructured;
  const MAX_ITER = 80;
  const MAX_BRACKET = 50;
  const LIMIT = 1e9;
  const TOL = 1e-6;
  const NUM = "(-?(?:\\d+(?:\\.\\d*)?|\\.\\d+))";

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

  function normalize(formula) {
    return String(formula || "")
      .replace(/^\s*=/, "").replace(/\s+/g, "").replace(/\$/g, "").toUpperCase();
  }

  function modelOf(formula, changingRef) {
    const clean = normalize(formula);
    const variable = normalize(changingRef);
    if (!clean || !variable) return null;
    return linearModel(clean, variable);
  }

  function simpleModel(formula, changingRef, candidate, fallbackValue) {
    if (!normalize(formula)) return S.numeric(fallbackValue);
    const model = modelOf(formula, changingRef);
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
    let engine = "simple";
    const record = function (x, r) {
      const item = { index: iterations.length, value: x, residual: r };
      iterations.push(item);
      if (onIteration) onIteration(item);
    };
    const finish = function (converged, x, r, reason) {
      return {
        converged: converged, value: x, residual: r, iterations: iterations,
        engine: engine, reason: converged ? "ok" : reason,
      };
    };
    const close = function (r) { return Number.isFinite(r) && Math.abs(r) <= TOL; };
    const crosses = function (fa, fb) { return Number.isFinite(fa) && Number.isFinite(fb) && fa * fb <= 0; };

    engine = evaluateAt(targetPos, changingPos, origin).engine;
    const r0 = residual(origin);
    record(origin, r0);
    if (close(r0)) return finish(true, origin, r0, "ok");

    // A supported linear formula has an exact root, so a target beyond the old
    // one-unit-per-step bracket (2×A1 = 102 or 2000 from A1 = 0) solves here.
    const data = S.cellData(targetPos.row, targetPos.col);
    const model = modelOf(data && data.formula ? String(data.formula) : "",
      S.refOf(changingPos.row, changingPos.col));
    const hint = model && model.slope !== 0 ? (value - model.intercept) / model.slope : null;
    if (hint !== null && Number.isFinite(hint) && Math.abs(hint) <= LIMIT) {
      const rh = residual(hint);
      record(hint, rh);
      if (close(rh)) return finish(true, hint, rh, "ok");
    }

    // Bounded adaptive expansion: each sweep doubles the span so a remote target
    // is reached in a few probes instead of one unit per step.
    const base = Math.max(1, Math.abs(origin) * 0.1);
    const directions = [1, -1];
    let bracket = null;
    for (let d = 0; d < directions.length && !bracket; d++) {
      let prevX = origin;
      let prevF = r0;
      for (let step = 1; step <= MAX_BRACKET; step++) {
        const span = base * Math.pow(2, step - 1);
        const x = Math.max(-LIMIT, Math.min(LIMIT, origin + directions[d] * span));
        if (step > 1 && x === prevX) break;
        const fx = residual(x);
        record(x, fx);
        if (close(fx)) return finish(true, x, fx, "ok");
        if (!Number.isFinite(fx)) break;
        if (crosses(prevF, fx)) {
          bracket = { left: prevX, fleft: prevF, right: x };
          break;
        }
        prevX = x;
        prevF = fx;
      }
    }
    if (!bracket) return finish(false, origin, r0, "nobacket");

    let left = bracket.left;
    let right = bracket.right;
    let fleft = bracket.fleft;
    let bestX = (left + right) / 2;
    let bestR = residual(bestX);
    for (let index = 1; index <= MAX_ITER; index++) {
      const mid = (left + right) / 2;
      const fmid = residual(mid);
      record(mid, fmid);
      bestX = mid;
      bestR = fmid;
      if (!Number.isFinite(fmid)) break;
      if (close(fmid) || Math.abs(right - left) <= TOL * Math.max(1, Math.abs(mid))) break;
      if (fleft * fmid <= 0) {
        right = mid;
      } else {
        left = mid;
        fleft = fmid;
      }
    }
    return finish(close(bestR), bestX, bestR, "maxiter");
  }

  window.SheetStructuredGoalSeekSolver = { solve: solve, simpleModel: simpleModel };
})();
