#!/usr/bin/env node
"use strict";

/*
 * #3807 — the quick Print dialog sent its percentage straight to the PDF
 * writer. The writer expects a fraction, so the old `value > 10` guess turned
 * 10% into factor 10 (clamped to 200%) and 11–50% into 0.11–0.5 (clamped to
 * 50%). The dialog also hard-coded a landscape caption and a selected
 * landscape option while the writer rendered whatever the request said.
 *
 * This offline regression renders the shipped print form (the preview builder
 * in `ui_fragments/toolbar.rs`, with its EN/PT catalog), then:
 *   - feeds the real request values 10/50/100/200 through the shipped scale
 *     adapter model and the real writer clamp;
 *   - drives the shipped orientation `onchange` handler and checks that the
 *     caption follows portrait/landscape instead of staying on one value.
 *
 * No server, browser, database or cargo.
 *
 * Run: node botui/ui/suite/tests/issue_3807_sheet_print_scale_offline.js
 */

var assert = require("assert");
var fs = require("fs");
var path = require("path");

var ROOT = path.resolve(__dirname, "../../../..");
var HANDLERS = path.join(ROOT, "botserver/crates/botsheet/src/handlers");

function read(rel) {
  return fs.readFileSync(path.join(ROOT, rel), "utf8");
}

var toolbar = read("botserver/crates/botsheet/src/ui_fragments/toolbar.rs");
var i18n = read("botserver/crates/botsheet/src/ui_fragments/i18n.rs");
var adapter = read("botserver/crates/botsheet/src/handlers/print_scale.rs");
var writer = read("botserver/crates/botsheet/src/pdf/writer.rs");

/* ---- shipped preview builder: form + catalog ------------------------- */

var form = /<form[^>]*id="print-form"[\s\S]*?<\/form>/.exec(toolbar);
assert(form, "the quick-print preview builder must exist");
form = form[0];

function catalog(key) {
  var pattern = new RegExp(
    '\\(\\s*"' + key.replace(/\./g, "\\.") + '"\\s*,\\s*"([^"]*)"\\s*,?\\s*\\)',
    "g"
  );
  var values = [];
  var match;
  while ((match = pattern.exec(i18n)) !== null) values.push(match[1]);
  return values;
}

var title = catalog("form.print.title")[0];
var portraitCaption = catalog("form.print.caption.portrait");
var landscapeCaption = catalog("form.print.caption.landscape");
var portraitLabel = catalog("form.print.portrait")[0];
var landscapeLabel = catalog("form.print.landscape")[0];
var orientationLabel = catalog("form.print.orientation")[0];
var scaleLabel = catalog("form.print.scale")[0];
var submitLabel = catalog("form.print.submit")[0];

assert.strictEqual(portraitCaption.length, 2, "portrait caption needs EN and PT");
assert.strictEqual(landscapeCaption.length, 2, "landscape caption needs EN and PT");
assert.notStrictEqual(portraitCaption[0], portraitCaption[1], "PT portrait caption must differ from EN");
assert.notStrictEqual(landscapeCaption[0], landscapeCaption[1], "PT landscape caption must differ from EN");
assert.notStrictEqual(portraitCaption[0], landscapeCaption[0], "the two orientations need distinct captions");
assert(/portrait/.test(portraitCaption[0]), "EN portrait caption must name its orientation");
assert(/landscape/.test(landscapeCaption[0]), "EN landscape caption must name its orientation");

/* The old static promise is gone: the writer never hard-coded 2cm margins. */
assert.strictEqual(catalog("form.print.description").length, 0,
  "the static orientation caption must be removed from the catalog");
assert(toolbar.indexOf("form.print.description") === -1,
  "the builder must not render the static caption");

/* Render the builder the way Rust's format! does: {{ -> {, then values. */
var rendered = form
  .replace(/\{\{/g, "{")
  .replace(/\}\}/g, "}")
  .split("{id}").join("sheet-1")
  .split("{title}").join(title)
  .split("{portrait_caption}").join(portraitCaption[0])
  .split("{landscape_caption}").join(landscapeCaption[0])
  .split("{orientation}").join(orientationLabel)
  .split("{portrait}").join(portraitLabel)
  .split("{landscape}").join(landscapeLabel)
  .split("{scale}").join(scaleLabel)
  .split("{submit}").join(submitLabel);

assert(!/\{[a-z_]+\}/.test(rendered), "every builder placeholder must be resolved");

function attr(tag, name) {
  var match = new RegExp('\\b' + name + '="([^"]*)"').exec(tag);
  return match ? match[1] : null;
}

var selectTag = /<select\b[^>]*name="orientation"[^>]*>/.exec(rendered);
assert(selectTag, "the form must post an orientation select");
selectTag = selectTag[0];
var handler = attr(selectTag, "onchange");
assert(handler, "changing Orientation must update the caption");

/* The writer defaults to portrait, so the form must too. */
var portraitOption = /<option value="portrait"([^>]*)>/.exec(rendered);
var landscapeOption = /<option value="landscape"([^>]*)>/.exec(rendered);
assert(portraitOption, "portrait option must exist");
assert(landscapeOption, "landscape option must exist");
assert(/\bselected\b/.test(portraitOption[1]), "portrait must be the selected default");
assert(!/\bselected\b/.test(landscapeOption[1]),
  "landscape must not be selected by default (the caption would lie)");

var captionTag = /<p id="print-orientation-caption"[^>]*>([^<]*)<\/p>/.exec(rendered);
assert(captionTag, "the preview must carry a caption element");
assert(/\brole="status"/.test(captionTag[0]) && /aria-live="polite"/.test(captionTag[0]),
  "the caption is a status region");
assert.strictEqual(captionTag[1], portraitCaption[0],
  "the initial caption must describe the default portrait output");

/* Run the shipped handler exactly as the browser would. */
function captionRig(source, initial) {
  var attrs = {
    "data-caption-portrait": attr(selectTag, "data-caption-portrait"),
    "data-caption-landscape": attr(selectTag, "data-caption-landscape"),
  };
  var caption = { textContent: initial };
  var document = {
    getElementById: function (id) {
      return id === "print-orientation-caption" ? caption : null;
    },
  };
  var select = {
    value: "portrait",
    getAttribute: function (name) {
      return Object.prototype.hasOwnProperty.call(attrs, name) ? attrs[name] : null;
    },
  };
  var run = new Function("event", "document", source);
  return {
    caption: caption,
    orientation: function (value) {
      select.value = value;
      run.call(select, {}, document);
      return caption.textContent;
    },
  };
}

var rig = captionRig(handler, captionTag[1]);
assert.strictEqual(rig.orientation("landscape"), landscapeCaption[0],
  "choosing Landscape must show the landscape caption");
assert.strictEqual(rig.orientation("portrait"), portraitCaption[0],
  "choosing Portrait must show the portrait caption");
assert.strictEqual(rig.orientation("landscape"), landscapeCaption[0],
  "the caption must keep following the selection");

/* ---- scale: shipped adapter -> real writer clamp --------------------- */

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

assert(/name="scale"/.test(form), "the form posts the scale field");
assert(/min="10"/.test(form) && /max="200"/.test(form),
  "the form range matches the supported 10–200 percent");
assert(/value="100"/.test(form), "the default is 100%");
assert(/step="1"/.test(form) && /required/.test(form),
  "the percentage field validates whole values");

/* The handler may live in export_import.rs or in the split print module. */
function printHandlerSource() {
  var names = fs.readdirSync(HANDLERS).filter(function (name) {
    return /\.rs$/.test(name);
  });
  var sources = names.map(function (name) {
    return fs.readFileSync(path.join(HANDLERS, name), "utf8");
  });
  var defining = sources.filter(function (source) {
    return /fn handle_print_preview\b/.test(source);
  });
  assert.strictEqual(defining.length, 1, "exactly one print-preview handler must exist");
  return defining[0];
}

var handlerSource = printHandlerSource();
assert(/print_scale::from_request\(\s*req\.scale\.as_deref\(\)\s*\)\?/.test(handlerSource),
  "the print-preview handler must use the scale adapter");
assert(handlerSource.indexOf("value > 10.0") === -1,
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
 * writer clamp -> effective percentage). The source assertions above keep
 * this model aligned with the Rust implementation.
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

[10, 50, 100, 200].forEach(function (percent) {
  var payload = String(percent);          // exactly what the form posts
  var factor = requestFactor(payload);    // exactly what the PDF writer receives
  assert.strictEqual(factor, percent / 100, percent + "% must reach the writer as a fraction");
  assert.notStrictEqual(factor, percent, percent + "% must never reach the writer as a raw percentage");
  assert.strictEqual(writerFactor(factor) * 100, percent,
    "preview " + percent + "% must render as " + percent + "% (writer got " + factor + ")");
});

assert.strictEqual(requestFactor("10"), 0.1, "10% must reach the writer as 0.1, not 2.0");
assert.notStrictEqual(requestFactor("10"), 2.0, "10% must never be scaled up to 200%");
assert.strictEqual(requestFactor("10%") * 100, 10, "a percent suffix is accepted");
assert.strictEqual(requestFactor("0.5") * 100, 50, "legacy 0.5 still means 50%");
assert.strictEqual(requestFactor("0.1") * 100, 10, "legacy 0.1 still means 10%");
assert.strictEqual(requestFactor(null) * 100, 100, "missing scale keeps 100%");
assert.strictEqual(requestFactor("9"), null, "9% is below the supported range");
assert.strictEqual(requestFactor("201"), null, "201% is above the supported range");
assert.strictEqual(requestFactor("abc"), null, "non-numeric scales are refused");

console.log("PASS issue_3807_sheet_print_scale_offline: 10/50/100/200 keep their preview percentage and the caption follows portrait/landscape");
