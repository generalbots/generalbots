"use strict";
// Issue #3714: localized entry, grouped values and the iterative model.
// These are positive conformance checks for the three behaviours that the
// previous harness only characterized as known bugs.

var h = require("./00_harness");
var e = h.engine;
var E = e.evaluator;
var P = e.parser;
var assert = h.assert;
var approx = h.approx;
var errCode = h.errCode;
var assertError = h.assertError;

var ITERATIVE = {
  iterative: { enabled: true, maxIterations: 100, tolerance: 1e-9 },
};

h.test("localized decimal-comma entry keeps decimal and argument roles apart", function () {
  var ast = P.parseInput("=ROUND(1,5;2)", { locale: "pt-BR" });
  assert(ast && ast.t === "call" && ast.args.length === 2,
    "pt-BR local form did not parse as two arguments");
  approx(E.evaluateInput("=ROUND(1,5;2)", { locale: "pt-BR" }), 1.5, 0,
    "localized decimal-comma entry");
  approx(E.evaluate("=ROUND(1,5;2)", { locale: "pt-BR" }), 1.5, 0,
    "evaluate() lost the localized decimal");
});

h.test("invariant comma-separated arguments are preserved", function () {
  var ast = P.parse("=ROUND(1,5,2)");
  assert(ast && ast.t === "call" && ast.args.length === 3,
    "invariant comma-separated arguments were re-interpreted");
  assert(E.evaluate("=ROUND(1,5,2)") === 1, "invariant ROUND result changed");
  assert(E.evaluate("=ROUND(1,5,2)", { locale: "pt-BR" }) === 1,
    "locale changed the stored invariant formula");
});

h.test("ambiguous localized input is rejected and suggests the local form", function () {
  var normalized = P.normalizeInput("=ROUND(1,5,2)", { locale: "pt-BR" });
  assert(normalized.status === "ambiguous", "ambiguous comma was silently guessed");
  assert(normalized.correction === "=ROUND(1,5;2)",
    "correction was not the documented local form: " + String(normalized.correction));
  var value = E.evaluateInput("=ROUND(1,5,2)", { locale: "pt-BR" });
  assertError(value, "#VALUE!", "ambiguous input was evaluated");
  assert(value.ambiguous === true && value.correction === "=ROUND(1,5;2)",
    "ambiguous error dropped its correction");
});

h.test("formatted grouped values round-trip through locale-aware input", function () {
  var en = E.format(1234.5, {
    settings: { separators: { decimal: ".", group: "," }, precisionAsDisplayed: false },
  });
  var pt = E.format(1234.5, {
    settings: { separators: { decimal: ",", group: "." }, precisionAsDisplayed: false },
  });
  assert(en === "1,234.5" && pt === "1.234,5", "formatted grouping changed");
  var enAst = P.parseInput(en, { locale: "en" });
  assert(enAst && enAst.t === "num" && enAst.v === 1234.5, "en grouped value did not parse");
  var ptAst = P.parseInput(pt, { locale: "pt-BR" });
  assert(ptAst && ptAst.t === "num" && ptAst.v === 1234.5, "pt-BR grouped value did not parse");
  assert(E.evaluateInput(en, { locale: "en" }) === 1234.5, "en grouped value did not evaluate");
  assert(E.evaluateInput(pt, { locale: "pt-BR" }) === 1234.5, "pt-BR grouped value did not evaluate");
  assert(E.evaluateInput("=1,234.5", { locale: "en" }) === 1234.5,
    "a grouped numeric formula did not evaluate");
});

h.test("raw numeric values stay separate from their presentation", function () {
  var raw = 1234.5678;
  var text = E.format(raw, {
    settings: { separators: { decimal: ".", group: "," }, precisionAsDisplayed: false },
  });
  assert(text === "1,234.5678", "grouped presentation changed");
  assert(typeof E.evaluateInput(text, { locale: "en" }) === "number",
    "presentation was returned instead of a raw number");
  approx(E.evaluateInput("1.234,5678", { locale: "pt-BR" }), raw, 0,
    "localized raw precision was lost");
  var normalized = P.normalizeInput("1,234.5", { locale: "en" });
  assert(normalized.literal === "1,234.5", "input literal was not preserved");
});

h.test("inconsistent grouping is rejected with an actionable correction", function () {
  var normalized = P.normalizeInput("1234,567.8", { locale: "en" });
  assert(normalized.status === "invalid", "bad grouping was accepted");
  assert(/three digits/i.test(normalized.detail), "grouping error was not actionable");
  assert(normalized.correction === "1,234,567.8",
    "grouping correction changed: " + String(normalized.correction));
  var value = E.evaluateInput("1234,567.8", { locale: "en" });
  assertError(value, "#VALUE!", "bad grouping evaluated");
  assert(/three digits/i.test(value.detail), "evaluation error was not actionable");
  var mismatch = P.normalizeInput("1,234.5", { locale: "pt-BR" });
  assert(mismatch.status === "invalid" && mismatch.correction === "1.234,5",
    "locale mismatch did not suggest the selected locale's form");
});

h.test("iterative model uses an explicit valid initial value", function () {
  var result = E.evaluateCircular({ A1: "=(A1+2/A1)/2" }, {
    settings: ITERATIVE, initial: { A1: 1 },
  });
  assert(!result.error, "valid seed still raised " + String(errCode(result.error)));
  assert(result.converged === true && result.iterations > 1 && result.iterations <= 100,
    "explicit seed did not converge");
  approx(result.values.A1, Math.SQRT2, 1e-7, "Babylonian square root");
});

h.test("iterative model resumes from a saved prior value", function () {
  var result = E.evaluateCircular({ A1: "=(A1+2/A1)/2" }, {
    settings: ITERATIVE, previous: { A1: Math.SQRT2 },
  });
  assert(!result.error && result.converged === true && result.iterations === 1,
    "saved prior value was not used");
  approx(result.values.A1, Math.SQRT2, 1e-12, "saved prior value");
});

h.test("iterative model reports valid divergence without inventing convergence", function () {
  var result = E.evaluateCircular({ A1: "=A1*2+1" }, {
    settings: { iterative: { enabled: true, maxIterations: 5, tolerance: 1e-9 } },
    initial: { A1: 1 },
  });
  assert(!result.error, "divergence was reported as an error");
  assert(result.converged === false && result.iterations === 5,
    "divergence was suppressed or declared converged");
  assert(result.values.A1 === 63, "divergent recurrence changed: " + String(result.values.A1));
});

h.test("iterative model still reports true division by zero", function () {
  var noSeed = E.evaluateCircular({ A1: "=(A1+2/A1)/2" }, { settings: ITERATIVE });
  assertError(noSeed.error, "#DIV/0!", "zero default seed stopped being division by zero");
  assert(noSeed.converged === false, "zero seed was silently replaced");
  var zeroSeed = E.evaluateCircular({ A1: "=(A1+2/A1)/2" }, {
    settings: ITERATIVE, initial: { A1: 0 },
  });
  assertError(zeroSeed.error, "#DIV/0!", "explicit zero seed stopped being division by zero");
  var constantZero = E.evaluateCircular({ A1: "=1/0" }, {
    settings: ITERATIVE, initial: { A1: 1 },
  });
  assertError(constantZero.error, "#DIV/0!", "a real division error was suppressed");
});
