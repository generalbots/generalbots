#!/usr/bin/env node
"use strict";

/*
 * #4186 — offline rendering fidelity contracts for Slides A/B fixtures:
 * explicit font-family local fallbacks, authored paragraph/table ink, unbroken
 * numeric tokens/page numbers, chart title/axes/gridlines/legend, table header
 * fill/banding/borders and grapheme-safe export wrapping.
 * Run: node botui/ui/suite/tests/issue_4186_slides_render_fidelity_offline.js
 */

const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");

const identity = read("botserver/crates/botslides/src/identity/mod.rs");
const sidebars = read("botserver/crates/botslides/src/ui_fragments/sidebars.rs");
const importSource = read("botserver/crates/botslides/src/pptx/import.rs");
const uiExport = read("botserver/crates/botslides/src/ui/export.rs");
const pdfDraw = read("botserver/crates/botslides/src/ui/export_pdf_draw.rs");
const pdfTable = read("botserver/crates/botslides/src/ui/export_pdf_table.rs");
const pptxTable = read("botserver/crates/botslides/src/pptx/table.rs");
const tableCss = read("botui/ui/suite/slides/slides-table-media.css");
const chartCss = read("botui/ui/suite/slides/slides-charts.css");
const chartStyleJs = read("botui/ui/suite/slides/modules/76_charts_style.js");
const sharedRenderJs = read("botui/ui/suite/slides/slides-shared-render.js");

// Fixture B (verify_wave2) source facts that the import/render path must honour.
const fixtureBTableXml =
  '<a:tblPr firstRow="1" bandRow="1"><a:tableStyleId>{5C22544A-7EE6-4342-B048-85BDC9FD1C3A}</a:tableStyleId></a:tblPr>';
const fixtureBChartXml =
  '<c:chart><c:autoTitleDeleted val="0"/><c:plotArea><c:barChart><c:ser>' +
  '<c:tx><c:strRef><c:strCache><c:pt idx="0"><c:v>Sales</c:v></c:pt></c:strCache></c:strRef></c:tx>' +
  '<c:cat><c:strRef><c:strCache><c:pt idx="0"><c:v>Jan</c:v></c:pt><c:pt idx="1"><c:v>Feb</c:v></c:pt></c:strCache></c:strRef></c:cat>' +
  '<c:val><c:numRef><c:numCache><c:pt idx="0"><c:v>1</c:v></c:pt><c:pt idx="1"><c:v>4</c:v></c:pt></c:numCache></c:numRef></c:val>' +
  "</c:ser></c:barChart></c:plotArea></c:chart>";
assert.ok(fixtureBTableXml.includes('firstRow="1"') && fixtureBTableXml.includes('bandRow="1"'));
assert.ok(fixtureBChartXml.includes('autoTitleDeleted val="0"') && fixtureBChartXml.includes("<c:v>Sales</c:v>"));

// 1. Explicit font-family local fallback stack (Arial -> Liberation Sans, etc.).
assert.ok(identity.includes("pub fn css_font_stack("), "identity exposes css_font_stack");
for (const expected of [
  'Arial, \\"Liberation Sans\\", \\"Helvetica Neue\\", Helvetica, sans-serif',
  'Calibri, Carlito, \\"Segoe UI\\", Arial, \\"Liberation Sans\\", sans-serif',
  '\\"Times New Roman\\", \\"Liberation Serif\\", Times, serif',
  'Consolas, \\"Liberation Mono\\", Menlo, monospace',
]) {
  assert.ok(identity.includes(expected), "font fallback stack present: " + expected);
}
assert.ok(sidebars.includes("css_font_stack(e.style.font_family.as_deref())"));
assert.ok(sidebars.includes("css_font_stack(Some(family))"));
assert.ok(uiExport.includes("crate::identity::css_font_stack(Some(value))"));
assert.ok(uiExport.includes("font-family=\"{}\""), "SVG text keeps a font stack");
assert.ok(!uiExport.includes("crate::identity::ppt_font(element.style.font_family.as_deref())") ||
  uiExport.includes("css_font_family(") === true);

// 2. Authored paragraph/table ink must beat the desktop `p`/`th`/`td` skin rule,
//    and numeric tokens/page numbers must stay unbroken.
assert.ok(tableCss.includes(".sl-canvas .sl-element .sl-paragraph"));
assert.ok(tableCss.includes(".sl-canvas .sl-element .sl-run"));
assert.ok(tableCss.includes(".sl-canvas .sl-element th"));
assert.ok(tableCss.includes(".sl-canvas .sl-element td"));
assert.ok(tableCss.includes("color: inherit;"), "paragraph/table ink inherits element colour");
assert.ok(tableCss.includes(".sl-canvas .sl-element .sl-nowrap { white-space: nowrap; }"));
assert.ok(tableCss.includes("word-break: normal;") && tableCss.includes("hyphens: none;"));
assert.ok(sidebars.includes("class=\"sl-nowrap\""));
assert.ok(sidebars.includes("fn render_text_tokens("));
assert.ok(sidebars.includes("word-break:normal;line-break:auto;hyphens:none;white-space:pre-wrap;"));
assert.ok(sidebars.includes("run.text.split('\\n')") && sidebars.includes("out.push_str(\"<br>\");"),
  "explicit line breaks are preserved as <br>");

// 3. Chart title/axes/gridlines/legend from the chart model.
assert.ok(sidebars.includes("fn chart_ticks(") && sidebars.includes("fn chart_axis_column("));
assert.ok(sidebars.includes("gbch-y-tick") && sidebars.includes("gbch-gridline"));
assert.ok(sidebars.includes("gbch-legend-item") && sidebars.includes("data-legend-series"));
assert.ok(sidebars.includes("gbch-title") && sidebars.includes("data-chart-type"));
assert.ok(sidebars.includes("chart_gridline_html"));
assert.ok(!sidebars.includes("if data.datasets.len() > 1 {\n        html.push_str(\n            r#\"<div class=\"gbch-legend\""));
for (const selector of [".gbch-title", ".gbch-y-axis", ".gbch-gridline", ".gbch-legend"]) {
  assert.ok(chartCss.includes(".sl-canvas " + selector), "chart CSS styles " + selector);
}

// Chart JS style helper returns the same local fallback stacks for authored fonts.
const chartSandbox = {
  console,
  window: null,
  GBSlidesCharts: { style: {} },
  GBIdentityTokens: { font: function () { return "Calibri"; }, px: function (_v, f) { return f; }, color: function () { return ""; } },
};
chartSandbox.window = chartSandbox;
vm.createContext(chartSandbox);
vm.runInContext(chartStyleJs, chartSandbox, { filename: "76_charts_style.js" });
const chartStyle = chartSandbox.GBSlidesCharts.style;
assert.equal(chartStyle.fontStack("Arial"), 'Arial, "Liberation Sans", "Helvetica Neue", Helvetica, sans-serif');
assert.equal(chartStyle.fontStack("Calibri"), 'Calibri, Carlito, "Segoe UI", Arial, "Liberation Sans", sans-serif');
assert.equal(chartStyle.font(null, "title"), chartStyle.fontStack("Calibri"));

// 4. Import fills the table model style from fixture B's table style flags.
assert.ok(importSource.includes("struct TableStyleSpec"));
assert.ok(importSource.includes("firstRow") && importSource.includes("bandRow"));
assert.ok(importSource.includes("<a:tableStyleId") && importSource.includes("tableStyleId"));
assert.ok(importSource.includes("spec.header_fill = Some(accent.clone())"));
assert.ok(importSource.includes("spec.header_color = Some(light.clone())"));
assert.ok(importSource.includes("blend_hex(&accent, &light, 0.20)"), "banded row fill derives from accent");
assert.ok(importSource.includes("blend_hex(&accent, &light, 0.55)"), "authored border derives from accent");
assert.ok(importSource.includes("style.font_weight = Some(\"bold\".to_string())"));
assert.ok(importSource.includes("<a:tcPr") && importSource.includes("<a:solidFill"), "per-cell overrides parsed");
assert.ok(importSource.includes("parse_table_element(frame_xml, theme)"));

// Shared read-only renderer keeps explicit font stacks, table cell ink/fill,
// numeric-token wrapping and chart title/axes/gridlines/legend contracts.
assert.ok(sharedRenderJs.includes("function fontStack(") && sharedRenderJs.includes("fontStack(style.font_family)"));
assert.ok(sharedRenderJs.includes("appendTokenizedText") && sharedRenderJs.includes("slides-shared-nowrap"));
assert.ok(sharedRenderJs.includes("cellStyle.fill") && sharedRenderJs.includes("cellStyle.stroke"));
assert.ok(sharedRenderJs.includes("slides-shared-chart-title") &&
  sharedRenderJs.includes("slides-shared-chart-y-tick") &&
  sharedRenderJs.includes("slides-shared-chart-gridline") &&
  sharedRenderJs.includes("slides-shared-chart-legend"));

// 5. Import derives the chart title from autoTitleDeleted=0 + series name.
assert.ok(importSource.includes("fn chart_auto_title_enabled("));
assert.ok(importSource.includes("<c:autoTitleDeleted"));
assert.ok(importSource.includes("chart_auto_title_enabled(&chart_xml)"));
assert.ok(importSource.includes("datasets.iter().find(|dataset| !dataset.label.trim().is_empty())"));

// 6. Table renderers read model/style fill, ink and border (canvas, HTML, PDF, PPTX).
assert.ok(sidebars.includes("fn table_cell_inline_style("));
assert.ok(sidebars.includes("style.fill.as_deref()"));
assert.ok(sidebars.includes("style.stroke.as_deref()"));
assert.ok(sidebars.includes("background:{resolved};") && sidebars.includes("color:{resolved};"));
assert.ok(uiExport.includes("style.stroke.as_deref()") && uiExport.includes("border_width"));
assert.ok(pdfTable.includes("style.stroke.as_deref()") && pdfTable.includes("stroke_width"));
assert.ok(pptxTable.includes("fn cell_borders(") && pptxTable.includes("style.stroke.as_ref()"));

// 7. Export wrapping keeps grapheme clusters and numeric tokens intact.
assert.ok(pdfDraw.includes("fn grapheme_clusters("));
assert.ok(pdfDraw.includes("is_combining_mark") && pdfDraw.includes("is_variation_selector"));
assert.ok(pdfDraw.includes("is_emoji_modifier") && pdfDraw.includes("is_regional_indicator"));
assert.ok(pdfDraw.includes("fn is_numeric_token("));
assert.ok(pdfDraw.includes("if line.is_empty() && token_width > max_width && !is_numeric_token(&token)"));

// 8. CSS fixture contract: no hardcoded ad-hoc token bypass in the new rules.
assert.ok(!tableCss.slice(tableCss.indexOf("/* #4186")).includes("!important;"));
assert.ok(chartCss.includes("var(--id-ink, #0f172a)"));
assert.ok(chartCss.includes("var(--id-line, #e2e8f0)"));

console.log("issue_4186_slides_render_fidelity_offline: PASS");
