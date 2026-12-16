#!/usr/bin/env node
"use strict";

/*
 * #3767 — sorting numbers alongside numeric-looking text produced a
 * contradictory order: number 2 < number 10, number 10 < text "15" and
 * text "15" < number 2 could not all hold.
 *
 * This regression runs the shipped `11_sort.js` comparator in a Node vm (no
 * browser, no server, no cargo) and proves:
 *   1. one documented total order — typed numbers, numeric-looking text (by
 *      numeric value), non-numeric text (code-point order), then empty cells;
 *   2. transitivity and antisymmetry across number / numeric text / text /
 *      boolean / error / blank fixtures;
 *   3. all six permutations of the sample yield the same ascending order, and
 *      descending is the inverse key order;
 *   4. equal keys keep their original row order in both directions;
 *   5. the shipped Rust comparator implements the same policy.
 *
 * Run: node botui/ui/suite/tests/issue_3767_sheet_sort_mixed_offline.js
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "../../../..");
const JS_MODULE = "botui/ui/suite/sheet/js/modules-sheet-advanced/11_sort.js";
const RUST_COMPARATOR = "botserver/crates/botsheet/src/handlers/data_ops/sort_filter.rs";

let passed = 0;
let failed = 0;

function check(condition, message, detail) {
  if (condition) {
    passed += 1;
    console.log("PASS " + message);
    return;
  }
  failed += 1;
  console.error("FAIL " + message + (detail ? " — " + detail : ""));
}

function loadShippedComparator() {
  const source = fs.readFileSync(path.join(ROOT, JS_MODULE), "utf8");
  const sandbox = {
    window: {},
    console,
    setTimeout: function () {},
    document: { addEventListener: function () {} },
  };
  sandbox.globalThis = sandbox;
  vm.createContext(sandbox);
  vm.runInContext(source, sandbox, { filename: "11_sort.js" });
  const sort = sandbox.window.SheetSort;
  if (!sort || typeof sort.compareCells !== "function" || typeof sort.sortRows !== "function") {
    throw new Error("11_sort.js must expose SheetSort.compareCells and SheetSort.sortRows");
  }
  return sort;
}

const sort = loadShippedComparator();
const compare = sort.compareCells;

// Cell shapes are exactly the server's: CellValue serialises as {t, v}.
function number(n) { return { value: String(n), typed: { t: "number", v: n } }; }
function text(s) { return { value: s, typed: { t: "text", v: s } }; }
function bool(b) { return { value: b ? "TRUE" : "FALSE", typed: { t: "bool", v: b } }; }
function error(s) { return { value: s, typed: { t: "error", v: s } }; }
function empty() { return { value: "" }; }
function untyped(s) { return { value: s }; }

function sign(value) { return value < 0 ? -1 : value > 0 ? 1 : 0; }

function idsAfter(rows, sortIndex, ascending) {
  return sort.sortRows(rows, sortIndex, ascending).map(function (row) { return row[1]; });
}

/* 1. The minimal fixture: 2 (number), 10 (number), "15" (text). */
{
  const values = [number(2), number(10), text("15")];
  const expected = ["A", "B", "C"];
  const permutations = [[0, 1, 2], [0, 2, 1], [1, 0, 2], [1, 2, 0], [2, 0, 1], [2, 1, 0]];
  let ascendingOk = true;
  let descendingOk = true;
  permutations.forEach(function (order) {
    const rows = order.map(function (index) {
      return [values[index], expected[index]];
    });
    const asc = idsAfter(rows, 0, true);
    const desc = idsAfter(rows, 0, false);
    if (String(asc) !== String(expected)) ascendingOk = false;
    if (String(desc) !== String(["C", "B", "A"])) descendingOk = false;
  });
  check(ascendingOk, "all six permutations sort ascending as 2, 10, text 15");
  check(descendingOk, "all six permutations sort descending as text 15, 10, 2");
  check(sign(compare(number(2), number(10))) === -1, "number 2 < number 10");
  check(sign(compare(number(10), text("15"))) === -1, "number 10 < numeric text 15");
  check(sign(compare(text("15"), number(2))) === 1,
    "numeric text 15 > number 2 (the original contradiction is gone)");
}

/* 2. Antisymmetry and transitivity over every class. */
{
  const cells = [
    number(2), number(10), text("7"), text("15"), untyped("15"),
    text("apple"), bool(true), error("#DIV/0!"), empty(),
  ];
  let antisymmetric = true;
  cells.forEach(function (a) {
    cells.forEach(function (b) {
      if (sign(compare(a, b)) !== -sign(compare(b, a))) antisymmetric = false;
    });
  });
  check(antisymmetric, "comparison is antisymmetric across every fixture pair");

  const sorted = cells.slice().sort(compare);
  let transitive = true;
  for (let i = 0; i < sorted.length; i += 1) {
    for (let j = i + 1; j < sorted.length; j += 1) {
      if (compare(sorted[i], sorted[j]) > 0) transitive = false;
    }
  }
  check(transitive, "comparison is transitive (sorted order never contradicts itself)");
  check(String(sorted.map(function (c) { return c.value; })) ===
    String([2, 10, "7", "15", "15", "#DIV/0!", "TRUE", "apple", ""]),
    "documented order: numbers, numeric text by value, text by code point, blanks",
    String(sorted.map(function (c) { return c.value; })));
}

/* 3. Numeric-looking detection is independent of the comparison partner. */
{
  const values = [
    text("-0.5"), text("5."), text("+1.5e2"), text("0x10"), text("1,5"),
    text("inf"), number(2), number(10), empty(),
  ];
  const sorted = values.slice().sort(compare).map(function (c) { return c.value; });
  check(String(sorted) === String([2, 10, "-0.5", "5.", "+1.5e2", "0x10", "1,5", "inf", ""]),
    "sign/decimal/exponent are numeric text; hex, comma and inf are plain text",
    String(sorted));
}

/* 4. Equal keys keep their original row order in both directions. */
{
  const rows = [
    [number(5), "r1"],
    [number(2), "r2"],
    [number(5), "r3"],
    [text("5"), "r4"],
  ];
  const asc = idsAfter(rows, 0, true);
  const desc = idsAfter(rows, 0, false);
  check(String(asc) === String(["r2", "r1", "r3", "r4"]),
    "ascending keeps tied numbers r1 before r3", String(asc));
  check(String(desc) === String(["r4", "r1", "r3", "r2"]),
    "descending keeps the same tied order r1 before r3", String(desc));
  check(String(idsAfter(rows, 0, true)) === String(asc),
    "re-running ascending returns the identical order (no flip between passes)");
}

/* 5. The shipped Rust comparator implements the same policy. */
{
  const rust = fs.readFileSync(path.join(ROOT, RUST_COMPARATOR), "utf8");
  check(/enum SortClass\s*\{\s*Number,\s*NumericText,\s*Text,\s*Empty,/.test(rust),
    "Rust keeps the documented class order Number < NumericText < Text < Empty");
  check(rust.indexOf("else { key.reverse() }") >= 0,
    "Rust reverses only the key comparison for descending");
  check(rust.indexOf("key.then_with(|| a.0.cmp(&b.0))") >= 0,
    "Rust breaks ties on the original row position after the direction");

  const js = fs.readFileSync(path.join(ROOT, JS_MODULE), "utf8");
  check(js.indexOf("if (key !== 0) return ascending ? key : -key;") >= 0,
    "JS reverses only the key comparison for descending");
  check(js.indexOf("return a.index - b.index;") >= 0,
    "JS breaks ties on the original row index after the direction");
}

if (failed) {
  console.error("\n" + failed + " of " + (passed + failed) + " checks failed");
  process.exitCode = 1;
} else {
  console.log("\nAll " + passed + " checks passed");
}
