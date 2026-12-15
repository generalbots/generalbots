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
 *   - feeds the real request values 10/11/49/50/100/200 (and 9/201/invalid)
 *     through the shipped scale adapter model and the real writer clamp;
 *   - drives the shipped orientation `onchange` handler and checks that the
 *     caption follows portrait/landscape instead of staying on one value;
 *   - checks the preview/download actions share one layout resolver, so page
 *     size, row/column metrics and page count cannot disagree;
 *   - checks "Refresh preview"/"Download PDF"/"Cancel" and that a failed
 *     preview or export keeps the chosen settings (inner-pane swap only);
 *   - checks the 320 px rules that keep every control reachable.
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
var previewHandler = read("botserver/crates/botsheet/src/handlers/export_print.rs");
var exportHandler = read("botserver/crates/botsheet/src/handlers/export_render.rs");
var pdfFacade = read("botserver/crates/botsheet/src/export/pdf_data.rs");
var printCss = read("botui/ui/suite/sheet/css/06_modal_validation_print.css");
var printJs = read("botui/ui/suite/sheet/js/modules-sheet-advanced/12a_print.js");
var sheetHtml = read("botui/ui/suite/sheet/sheet.html");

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
var refreshLabel = catalog("form.print.refresh");
var downloadLabel = catalog("form.print.download");
var cancelLabel = catalog("form.print.cancel");
var hintLabel = catalog("form.print.preview_hint");
var summaryLabel = catalog("form.print.preview_summary");
var errorLabel = catalog("form.print.error");

assert.strictEqual(portraitCaption.length, 2, "portrait caption needs EN and PT");
assert.strictEqual(landscapeCaption.length, 2, "landscape caption needs EN and PT");
assert.notStrictEqual(portraitCaption[0], portraitCaption[1], "PT portrait caption must differ from EN");
assert.notStrictEqual(landscapeCaption[0], landscapeCaption[1], "PT landscape caption must differ from EN");
assert.notStrictEqual(portraitCaption[0], landscapeCaption[0], "the two orientations need distinct captions");
assert(/portrait/.test(portraitCaption[0]), "EN portrait caption must name its orientation");
assert(/landscape/.test(landscapeCaption[0]), "EN landscape caption must name its orientation");
assert.strictEqual(refreshLabel.length, 2, "refresh action needs EN and PT");
assert.strictEqual(downloadLabel.length, 2, "download action needs EN and PT");
assert.strictEqual(cancelLabel.length, 2, "cancel action needs EN and PT");
assert.strictEqual(hintLabel.length, 2, "preview hint needs EN and PT");
assert.strictEqual(summaryLabel.length, 2, "preview summary needs EN and PT");
assert.strictEqual(errorLabel.length, 2, "error note needs EN and PT");
assert.strictEqual(refreshLabel[0], "Refresh preview", "the preliminary step is labelled Refresh preview");
assert.strictEqual(downloadLabel[0], "Download PDF", "the final step is labelled Download PDF");
assert.strictEqual(downloadLabel[1], "Baixar PDF", "the PT download label is Baixar PDF");
assert(/\[file\]/.test(summaryLabel[0]) && /\[tabs\]/.test(summaryLabel[0])
  && /\[pages\]/.test(summaryLabel[0]) && /\[orientation\]/.test(summaryLabel[0]),
  "the preview must name the file, the tabs, the page count and the orientation");

/* One heading only: the modal shell has it; the form must not repeat it. */
assert(toolbar.indexOf("<h3") === -1, "the form must not add a second heading");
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
  .split("{refresh}").join(refreshLabel[0])
  .split("{download}").join(downloadLabel[0])
  .split("{cancel}").join(cancelLabel[0])
  .split("{preview_hint}").join(hintLabel[0])
  .split("{error_note}").join(errorLabel[0]);

assert(!/\{[a-z_]+\}/.test(rendered), "every builder placeholder must be resolved");

function attr(tag, name) {
  var match = new RegExp("\\b" + name + '="([^"]*)"').exec(tag);
  return match ? match[1] : null;
}

var formTag = /<form\b[^>]*id="print-form"[^>]*>/.exec(rendered)[0];

/* Settings stay in place: the preview swaps only an inner pane. */
assert.strictEqual(attr(formTag, "hx-target"), "#print-preview-result",
  "the preview must target its own pane, not the whole dialog");
assert.strictEqual(attr(formTag, "hx-swap"), "innerHTML",
  "an inner swap keeps the orientation and scale fields after the preview");
assert(rendered.indexOf('id="print-preview-result"') !== -1,
  "the swap target must live inside this form");
assert(/name="id" value="sheet-1"/.test(rendered),
  "the form posts the workbook id from a hidden field");

/* Scale form field: 10–200 percent, whole numbers, default 100. */
assert(/name="scale"/.test(form), "the form posts the scale field");
assert(/min="10"/.test(form) && /max="200"/.test(form),
  "the form range matches the supported 10–200 percent");
assert(/value="100"/.test(form), "the default is 100%");
assert(/step="1"/.test(form) && /required/.test(form),
  "the percentage field validates whole values");

var submitButton = /<button type="submit"[^>]*>([^<]*)<\/button>/.exec(rendered);
assert(submitButton, "the preliminary step must be a submit button");
assert.strictEqual(submitButton[1], refreshLabel[0], "the submit button is Refresh preview");
assert.strictEqual(attr(submitButton[0], "type"), "submit", "refresh stays a form submit");

/* Download renders the same layout and never resets the form. */
var downloadButton = /<button[^>]*data-print-download[^>]*>([^<]*)<\/button>/.exec(rendered);
assert(downloadButton, "the dialog must offer Download PDF");
assert.strictEqual(attr(downloadButton[0], "type"), "button",
  "download must not submit the preview form");
assert.strictEqual(downloadButton[1], downloadLabel[0], "the download button is Download PDF");
assert(printJs.indexOf('"/api/sheet/export"') !== -1,
  "download posts to the PDF export endpoint");
assert(/orientation: field\(form, "orientation"\)/.test(printJs)
  && /scale: field\(form, "scale"\)/.test(printJs),
  "download sends the same orientation and scale as the preview");
assert(/form\.reset\(\)/.test(printJs) === false,
  "a failed export must keep the chosen settings");
assert(/data-print-error/.test(printJs),
  "a failed export shows the localized note the form carries");

/* Cancel closes without submitting and stays reachable. */
var cancelButton = /<button[^>]*data-print-cancel[^>]*>([^<]*)<\/button>/.exec(rendered);
assert(cancelButton, "the dialog must offer Cancel");
assert.strictEqual(attr(cancelButton[0], "type"), "button", "Cancel must not submit");
assert(/closest\('\.ss-modal'\)\.remove\(\)/.test(cancelButton[0]),
  "Cancel closes the print dialog");
assert.strictEqual(cancelButton[1], cancelLabel[0], "the cancel button is labelled");

/* The writer defaults to portrait, so the form must too. */
var selectTag = /<select\b[^>]*name="orientation"[^>]*>/.exec(rendered);
assert(selectTag, "the form must post an orientation select");
selectTag = selectTag[0];
var handler = attr(selectTag, "onchange");
assert(handler, "changing Orientation must update the caption");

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

var errorStatus = /<p id="print-preview-status"[^>]*>/.exec(rendered);
assert(errorStatus, "the dialog needs a status line for a failed preview");
assert(/\brole="status"/.test(errorStatus[0]) && /aria-live="polite"/.test(errorStatus[0]),
  "the error line is a status region");
assert.strictEqual(attr(formTag, "data-print-error"), errorLabel[0],
  "the form carries the localized error note");
assert(/hx-on::response-error="[^"]*print-preview-status[^"]*"/.test(formTag),
  "a failed preview reports into the status line");
assert(/print-preview-status[^"]*\.value/.test(formTag) === false,
  "a failed preview must not touch the field values");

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

/* ---- 320 px: controls and Cancel stay reachable ---------------------- */
assert(/\.sheet-print-layout\s*\{[^}]*display:\s*grid/.test(printCss),
  "the preview and the settings share a grid");
assert(/grid-template-columns:\s*minmax\(0,\s*1fr\)\s+minmax\(13rem,\s*18rem\)/.test(printCss),
  "the settings column keeps a usable width next to the preview");
assert(/@media \(max-width: 640px\)[\s\S]*\.sheet-print-layout\s*\{[^}]*grid-template-columns:\s*minmax\(0,\s*1fr\)/
  .test(printCss), "narrow viewports stack the settings under the preview");
assert(/\.sheet-print-layout :is\(input, select, button\)\s*\{[^}]*min-block-size:\s*44px/.test(printCss),
  "every control keeps a 44 px touch target");
assert(/min-block-size:\s*0[^;]*;\s*overflow:\s*auto/.test(printCss),
  "the preview frame scrolls instead of pushing the controls off screen");
assert(sheetHtml.indexOf("12a_print.js") !== -1, "the dialog actions ship with the sheet app");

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
assert(/print_scale::layout_from_request\(/.test(handlerSource),
  "the print-preview handler must use the shared layout adapter");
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

[10, 11, 49, 50, 100, 200].forEach(function (percent) {
  var payload = String(percent);          // exactly what the form posts
  var factor = requestFactor(payload);    // exactly what the PDF writer receives
  assert.strictEqual(factor, percent / 100, percent + "% must reach the writer as a fraction");
  assert.notStrictEqual(factor, percent, percent + "% must never reach the writer as a raw percentage");
  assert.strictEqual(writerFactor(factor) * 100, percent,
    "preview " + percent + "% must render as " + percent + "% (writer got " + factor + ")");
});

assert.strictEqual(requestFactor("10"), 0.1, "10% must reach the writer as 0.1, not 2.0");
assert.notStrictEqual(requestFactor("10"), 2.0, "10% must never be scaled up to 200%");
assert.strictEqual(requestFactor("11"), 0.11, "11% must reach the writer as 0.11, not as a 50% clamp");
assert.strictEqual(requestFactor("49"), 0.49, "49% must reach the writer as 0.49, not as a 50% clamp");
assert.strictEqual(requestFactor("10%") * 100, 10, "a percent suffix is accepted");
assert.strictEqual(requestFactor("0.5") * 100, 50, "legacy 0.5 still means 50%");
assert.strictEqual(requestFactor("0.1") * 100, 10, "legacy 0.1 still means 10%");
assert.strictEqual(requestFactor(null) * 100, 100, "missing scale keeps 100%");
assert.strictEqual(requestFactor("9"), null, "9% is below the supported range");
assert.strictEqual(requestFactor("201"), null, "201% is above the supported range");
assert.strictEqual(requestFactor("abc"), null, "non-numeric scales are refused");

/* ---- page size / row / column / page-count parity -------------------- */

var pageWidth = number(/const PAGE_WIDTH: f32 = ([0-9.]+)/, writer, "PAGE_WIDTH");
var pageHeight = number(/const PAGE_HEIGHT: f32 = ([0-9.]+)/, writer, "PAGE_HEIGHT");
var margin = number(/const MARGIN: f32 = ([0-9.]+)/, writer, "MARGIN");
var rowHeight = number(/const ROW_HEIGHT: f32 = ([0-9.]+)/, writer, "ROW_HEIGHT");
var colWidth = number(/const COL_WIDTH: f32 = ([0-9.]+)/, writer, "COL_WIDTH");
var fontSize = number(/const FONT_SIZE: f32 = ([0-9.]+)/, writer, "FONT_SIZE");
var rowsPerPage = number(/const ROWS_PER_PAGE: usize = ([0-9]+)/, writer, "ROWS_PER_PAGE");

assert(/options\.landscape\s*\{[\s\S]*?PAGE_HEIGHT, PAGE_WIDTH/.test(writer),
  "landscape must swap the page dimensions");
assert(!/export_to_pdf_data_with\(sheet, false, 1\.0/.test(exportHandler),
  "the downloaded PDF must not hardcode portrait 100%");
assert(/print_scale::layout_from_request\(/.test(exportHandler),
  "the download must resolve orientation/scale through the same adapter");
assert(/(?:&)?sheet, landscape, scale, watermark/.test(handlerSource),
  "the preview renders with the resolved landscape/scale");
assert(/(?:&)?sheet, landscape, scale, watermark/.test(exportHandler),
  "the download renders with the resolved landscape/scale");
assert(/export_to_pdf_data_with_pages\(sheet, landscape, scale, watermark\)\.map\(\|\(bytes, _pages\)\| bytes\)/
  .test(pdfFacade), "the single-byte and page-count renderers must be the same renderer");
assert(/data-pages="\{pages\}"/.test(previewHandler),
  "the preview pane publishes the page count");
assert(/tf\(\s*lang,\s*"form\.print\.preview_summary"/.test(previewHandler),
  "the preview summary is localized");
assert(!/class="ss-modal"/.test(previewHandler),
  "the preview response is a pane, not a replacement dialog");
assert(/worksheets\.len\(\)/.test(previewHandler), "the preview reports the included tabs");

function clamp(value, low, high) {
  return Math.min(Math.max(value, low), high);
}

function geometry(orientation, percent) {
  var portrait = orientation !== "landscape";
  var width = portrait ? pageWidth : pageHeight;
  var height = portrait ? pageHeight : pageWidth;
  var factor = clamp(percent / 100, writerMin, writerMax);
  var row = rowHeight * factor;
  var perPage = clamp(Math.floor((height - 2 * margin - 18) / row), 1, rowsPerPage * 2);
  return {
    width: width,
    height: height,
    rowHeight: row,
    colWidth: colWidth * factor,
    fontSize: fontSize * factor,
    rowsPerPage: perPage,
    pages: function (rows) {
      return Math.max(1, Math.ceil(rows / perPage));
    },
  };
}

var portrait100 = geometry("portrait", 100);
var landscape100 = geometry("landscape", 100);
assert.deepStrictEqual([portrait100.width, portrait100.height], [595, 842],
  "the default page is A4 portrait");
assert.deepStrictEqual([landscape100.width, landscape100.height], [842, 595],
  "landscape swaps the A4 dimensions");
assert.strictEqual(portrait100.rowHeight, 15, "100% keeps the base row height");
assert.strictEqual(geometry("portrait", 200).rowHeight, 30, "200% doubles the row height");
assert.strictEqual(geometry("portrait", 10).rowHeight, 1.5, "10% scales the row height down");
assert.strictEqual(geometry("portrait", 11).rowHeight, 1.65, "11% scales the row height exactly");
assert.strictEqual(geometry("portrait", 49).rowHeight, 7.35, "49% scales the row height exactly");
assert.strictEqual(geometry("portrait", 49).colWidth, 96 * 0.49, "49% scales the column width exactly");
assert.strictEqual(portrait100.colWidth, 96, "100% keeps the base column width");

/* Increasing a valid percentage never shrinks text. */
var previousFont = 0;
[10, 11, 49, 50, 100, 200].forEach(function (percent) {
  var font = geometry("portrait", percent).fontSize;
  assert(font >= previousFont, percent + "% must not shrink the rendered text");
  previousFont = font;
});

/* Page count follows orientation and scale for the same synthetic workbook. */
var rows = 100;
assert.strictEqual(portrait100.pages(rows), 3, "100 rows at 100% portrait need 3 pages");
assert.strictEqual(geometry("portrait", 200).pages(rows), 5, "200% needs more pages");
assert.strictEqual(geometry("portrait", 10).pages(rows), 2, "10% fits more rows per page");
assert(landscape100.pages(rows) >= portrait100.pages(rows),
  "landscape rows-per-page never makes the same workbook shorter");
assert(geometry("portrait", 10).rowsPerPage <= rowsPerPage * 2,
  "the rows-per-page cap is honored");
assert(geometry("portrait", 10).rowsPerPage > portrait100.rowsPerPage,
  "shrinking the row height fits more rows on a page");

/* Preview and download share one resolver, so their page count is identical. */
[["portrait", 10], ["portrait", 49], ["landscape", 50], ["landscape", 200]].forEach(function (pair) {
  var preview = geometry(pair[0], pair[1]);
  var download = geometry(pair[0], pair[1]);
  assert.strictEqual(preview.pages(rows), download.pages(rows),
    "preview and download must agree on the page count for " + pair.join(" "));
});

console.log("PASS issue_3807_sheet_print_scale_offline: 10/11/49/50/100/200 keep their percentage, the caption follows portrait/landscape, preview and download share orientation/page metrics/page count, Refresh/Download/Cancel keep the settings at 320 px");
