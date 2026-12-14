#!/usr/bin/env node
"use strict";

/*
 * #3807 — the quick Print dialog sent its percentage straight to the PDF
 * writer. The writer expects a fraction, so the old `value > 10` guess turned
 * 10% into factor 10 (clamped to 200%) and 11–50% into 0.11–0.5 (clamped to
 * 50%). The preview label said one thing while the PDF rendered another.
 *
 * This offline regression reads the shipped print form, the scale adapter and
 * the writer clamp, then walks the same request values for 10/50/100/200:
 *   - the form still calls the field a percentage and offers 10–200;
 *   - the adapter converts once (percent / 100) and keeps legacy fractions;
 *   - the writer floor is now 10%, so 10% is not rounded up to 50%;
 *   - the preview label and the writer payload describe the same percentage.
 *
 * No server, browser, database or cargo.
 *
 * Run: node botui/ui/suite/tests/issue_3807_sheet_print_scale_offline.js
 */

var assert = require("assert");
var fs = require("fs");
var path = require("path");

var ROOT = path.resolve(__dirname, "../../../..");

function read(rel) {
  return fs.readFileSync(path.join(ROOT, rel), "utf8");
}

var toolbar = read("botserver/crates/botsheet/src/ui_fragments/toolbar.rs");
var i18n = read("botserver/crates/botsheet/src/ui_fragments/i18n.rs");
var handler = read("botserver/crates/botsheet/src/handlers/export_import.rs");
var adapter = read("botserver/crates/botsheet/src/handlers/print_scale.rs");
var writer = read("botserver/crates/botsheet/src/pdf/writer.rs");

function number(pattern, source, label) {
  var match = pattern.exec(source);
  assert(match, "could not read " + label);
  return Number(match[1]);
}

var minPercent = number(/\bMIN_PERCENT\s*:\s*f32\s*=\s*([0-9.]+)/, adapter, "MIN_PERCENT");
var maxPercent = number(/\bMAX_PERCENT\s*:\s*f32\s*=\s*([0-9.]+)/, adapter, "MAX_PERCENT");
var writerClamp = /options\.scale\.clamp\(\s*([0-9.]+)\s*,\s*([0-9.]+)\s*\)/.exec(writer);
assert(writerClamp, "the writer must clamp the scale factor");
var writerMin = Number(writerClamp[1]);
var writerMax = Number(writerClamp[2]);

assert.strictEqual(minPercent, 10, "the dialog floor is 10%");
assert.strictEqual(maxPercent, 200, "the dialog ceiling is 200%");
assert.strictEqual(writerMin, 0.1, "the writer must honor a 10% factor");
assert.strictEqual(writerMax, 2.0, "the writer must honor a 200% factor");

/* The form is the preview's label and the request's source at the same time. */
assert(/"form\.print\.scale",\s*"Scale \(%\)"/.test(i18n),
  "the label must name the unit: Scale (%)");
var form = /<form[^>]*id="print-form"[\s\S]*?<\/form>/.exec(toolbar);
assert(form, "the quick-print form must exist");
assert(/name="scale"/.test(form[0]), "the form posts the scale field");
assert(/min="10"/.test(form[0]) && /max="200"/.test(form[0]),
  "the form range matches the supported 10–200 percent");
assert(/value="100"/.test(form[0]), "the default is 100%");
assert(/step="1"/.test(form[0]) && /required/.test(form[0]),
  "the percentage field validates whole values");

/* The handler must go through the percentage adapter, never the old guess. */
assert(/super::print_scale::from_request\(req\.scale\.as_deref\(\)\)\?/.test(handler),
  "the print-preview handler must use the scale adapter");
assert(handler.indexOf("value > 10.0") === -1,
  "the old percent/fraction guess must be gone");
assert(/percent\s*\/\s*100\.0/.test(adapter),
  "the adapter divides the percentage once");
assert(/MIN_PERCENT\.\.=MAX_PERCENT\)\.contains/.test(adapter),
  "the adapter validates the supported percentage range");
assert(/0\.1\.\.=1\.0\)\.contains/.test(adapter),
  "the adapter keeps the legacy fractional contract");
assert(/invalid_scale/.test(adapter),
  "an unsupported percentage is a typed refusal");

/*
 * Model of the shipped request path (form percentage -> adapter factor ->
 * writer clamp -> effective percentage). The source assertions above keep this
 * model aligned with the Rust implementation.
 */
function requestFactor(raw) {
  if (raw == null || String(raw).trim() === "") return 1;
  var value = Number(String(raw).trim().replace(/%$/, "").trim());
  if (!Number.isFinite(value)) return null;
  if (value >= minPercent && value <= maxPercent) return value / 100;
  if (value >= 0.1 && value <= 1) return value; // legacy fraction
  return null;
}

function writerFactor(factor) {
  if (factor == null || !Number.isFinite(factor)) return 1;
  return Math.min(Math.max(factor, writerMin), writerMax);
}

function percentLabel(payload) {
  return String(payload).trim().replace(/%$/, "") + "%";
}

var cases = [10, 50, 100, 200];
cases.forEach(function (percent) {
  var payload = String(percent);          // exactly what the form posts
  var factor = requestFactor(payload);    // exactly what the PDF writer receives
  var effective = writerFactor(factor) * 100;
  var label = percentLabel(payload);      // exactly what the preview says

  assert.strictEqual(payload, String(percent), "request keeps " + percent + " as a percentage");
  assert.strictEqual(Number(label.replace("%", "")), percent, "preview label for " + percent);
  assert.strictEqual(effective, percent,
    "preview " + label + " must render as " + percent + "% (writer got " + factor + ")");
});

assert.strictEqual(requestFactor("10%") * 100, 10, "a percent suffix is accepted");
assert.strictEqual(requestFactor("0.5") * 100, 50, "legacy 0.5 still means 50%");
assert.strictEqual(requestFactor("0.1") * 100, 10, "legacy 0.1 still means 10%");
assert.strictEqual(requestFactor(null) * 100, 100, "missing scale keeps 100%");
assert.strictEqual(requestFactor("9"), null, "9% is below the supported range");
assert.strictEqual(requestFactor("201"), null, "201% is above the supported range");
assert.strictEqual(requestFactor("abc"), null, "non-numeric scales are refused");

console.log("PASS issue_3807_sheet_print_scale_offline: 10/50/100/200 keep their preview percentage");
