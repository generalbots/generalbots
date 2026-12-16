"use strict";

/*
 * #3700 — deterministic, generated large-file fixtures for the Office gate.
 *
 * The gate must measure the files it talks about, not a source string that
 * happens to mention a size. Every fixture below is built from fixed inputs,
 * carries a SHA-256 over its canonical content, and reports expanded and
 * compressed bytes plus structural counts. Nothing here reads a repository
 * file, so a passing gate links to bytes the code actually handled.
 */

var crypto = require("crypto");
var zlib = require("zlib");

var officeHost = require("../webtest-office-fidelity/01_host");
var zip = require("../webtest-office-fidelity/02_zip");

var XLSX_ROWS = 5000;
var XLSX_COLS = 50;
var XLSX_VALUE_LENGTH_50MB = 194; // 5000 x 50 x 194 + keys = 50,144,500 bytes
var XLSX_VALUE_LENGTH_50MIB = 204; // 5000 x 50 x 204 + keys = 52,644,500 bytes

var DOCX_PAGES = 400;
var DOCX_LINES_PER_PAGE = 9;
var DOCX_BLOCKS = DOCX_PAGES * (DOCX_LINES_PER_PAGE + 1) + (DOCX_PAGES - 1);
var DOCX_PAGE_BREAKS = DOCX_PAGES - 1;
var DOCX_PAGE_HEIGHT = 1123;

var PPTX_SLIDES = 100;
var PPTX_CONTROL_SLIDES = 50;

function sha256(buffer) {
  return crypto.createHash("sha256").update(buffer).digest("hex");
}

function gzipBytes(buffer) {
  return zlib.gzipSync(buffer).length;
}

function rssBytes() {
  return process.memoryUsage().rss;
}

// ---------------------------------------------------------------------------
// XLSX — 250,000 populated cells; two targets: decimal 50 MB and binary 50 MiB.
// ---------------------------------------------------------------------------

function buildXlsx(valueLength, id) {
  var data = Object.create(null);
  var chunks = new Array(XLSX_ROWS * XLSX_COLS);
  var sourceBytes = 0;
  var at = 0;
  for (var row = 0; row < XLSX_ROWS; row += 1) {
    for (var col = 0; col < XLSX_COLS; col += 1) {
      var key = row + "," + col;
      var text = ("v" + row + "-" + col).padEnd(valueLength, "x");
      data[key] = { value: text };
      chunks[at] = key + ":" + text;
      at += 1;
      sourceBytes += key.length + text.length;
    }
  }
  var canonical = chunks.join("\n");
  var fixture = {
    id: id,
    kind: "xlsx",
    label: id === "xlsx-50mb" ? "50,000,000-byte XLSX" : "50 MiB XLSX",
    book: {
      id: id,
      name: id + ".xlsx",
      worksheets: [{ name: "Sheet1", data: data }],
    },
    counts: { sheets: 1, rows: XLSX_ROWS, cols: XLSX_COLS, cells: at },
    expandedBytes: canonical.length,
    sourceBytes: sourceBytes,
    compressedBytes: gzipBytes(Buffer.from(canonical)),
    sha256: sha256(canonical),
  };
  return fixture;
}

function xlsxManifests() {
  return [
    buildXlsx(XLSX_VALUE_LENGTH_50MB, "xlsx-50mb"),
    buildXlsx(XLSX_VALUE_LENGTH_50MIB, "xlsx-50mib"),
  ];
}

// ---------------------------------------------------------------------------
// DOCX — a real stored OOXML package with 400 pages and 399 page breaks.
// ---------------------------------------------------------------------------

function xmlEscape(text) {
  return String(text)
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;");
}

function docxDocumentXml() {
  var parts = [];
  for (var page = 0; page < DOCX_PAGES; page += 1) {
    parts.push('<w:p><w:pPr><w:pStyle w:val="Heading1"/></w:pPr><w:r><w:t xml:space="preserve">' +
      xmlEscape("Page " + (page + 1) + " heading") + "</w:t></w:r></w:p>");
    for (var line = 0; line < DOCX_LINES_PER_PAGE; line += 1) {
      parts.push('<w:p><w:pPr><w:pStyle w:val="Normal"/></w:pPr><w:r><w:t xml:space="preserve">' +
        xmlEscape("page " + (page + 1) + " paragraph " + (line + 1) +
          " report quarter figure appendix summary baseline") + "</w:t></w:r></w:p>");
    }
    if (page < DOCX_PAGES - 1) {
      parts.push('<w:p><w:r><w:br w:type="page"/></w:r></w:p>');
    }
  }
  return '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>' +
    '<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">' +
    "<w:body>" + parts.join("") + "</w:body></w:document>";
}

function buildDocxPackage() {
  var host = officeHost.create();
  var documentXml = docxDocumentXml();
  var files = {
    "[Content_Types].xml": '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>' +
      '<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">' +
      '<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>' +
      '<Default Extension="xml" ContentType="application/xml"/>' +
      '<Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/>' +
      "</Types>",
    "_rels/.rels": '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>' +
      '<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">' +
      '<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/>' +
      "</Relationships>",
    "word/document.xml": documentXml,
  };
  var bytes = Buffer.from(host.XLSX.makeZipStored(files));
  return { bytes: bytes, archive: zip.readStoredZip(bytes) };
}

function docxManifest() {
  var pkg = buildDocxPackage();
  return {
    id: "docx-400-pages",
    kind: "docx",
    label: "400-page DOCX",
    counts: {
      pages: DOCX_PAGES,
      blocks: DOCX_BLOCKS,
      paragraphs: DOCX_PAGES * (DOCX_LINES_PER_PAGE + 1),
      pageBreaks: DOCX_PAGE_BREAKS,
    },
    renderer: { pinned: true, pageHeightPx: DOCX_PAGE_HEIGHT, font: "Pinned Sans", sizePt: 11 },
    expandedBytes: pkg.archive.names.reduce(function (sum, name) {
      return sum + pkg.archive.files[name].length;
    }, 0),
    compressedBytes: pkg.bytes.length,
    sha256: sha256(pkg.bytes),
    archiveEntries: pkg.archive.entries,
  };
}

// ---------------------------------------------------------------------------
// PPTX — 100 slides with text plus alternating native tables and charts.
// ---------------------------------------------------------------------------

function pptxSlides(count) {
  var slides = [];
  for (var index = 0; index < count; index += 1) {
    var slide = {
      title: "Slide " + (index + 1) + " results",
      body: "mixed media deck summary baseline",
    };
    if (index % 2 === 0) {
      slide.elements = [{
        element_type: "table",
        x: 0, y: 1500000, width: 800, height: 160,
        table_data: { cells: [["KPI", "Q1", "Q2"], ["Revenue", "12", "15"], ["Cost", "4", "5"]] },
      }];
    } else {
      slide.elements = [{
        element_type: "chart",
        x: 0, y: 1500000, width: 800, height: 480, title: "Trend " + (index + 1),
        chart_data: {
          chart_type: "line",
          labels: ["Q1", "Q2", "Q3"],
          datasets: [{ label: "Series", data: [1, 2, 3] }],
        },
      }];
    }
    slides.push(slide);
  }
  return slides;
}

function buildPptx(count) {
  var host = officeHost.create();
  var blob = host.Docs.exportPPTX(pptxSlides(count), { filename: "gate-" + count + ".pptx" });
  var bytes = Buffer.from(officeHost.blobBytes(blob));
  var archive = zip.readStoredZip(bytes, { maxEntries: 1024, maxTotalBytes: 64 * 1024 * 1024 });
  var slides = archive.names.filter(function (name) { return /^ppt\/slides\/slide\d+\.xml$/.test(name); });
  var charts = archive.names.filter(function (name) { return /^ppt\/charts\/chart\d+\.xml$/.test(name); });
  var tables = 0;
  slides.forEach(function (name) {
    tables += zip.countTag(zip.readXml(archive.files, name), "tbl");
  });
  return {
    id: count === PPTX_SLIDES ? "pptx-100-slides" : "pptx-50-slides-control",
    kind: "pptx",
    label: count === PPTX_SLIDES ? "100-slide PPTX" : "50-slide control",
    slides: count,
    bytes: bytes,
    counts: { slides: slides.length, charts: charts.length, tables: tables },
    expandedBytes: archive.names.reduce(function (sum, name) {
      return sum + archive.files[name].length;
    }, 0),
    compressedBytes: bytes.length,
    sha256: sha256(bytes),
    archiveEntries: archive.entries,
  };
}

module.exports = {
  XLSX_ROWS: XLSX_ROWS,
  XLSX_COLS: XLSX_COLS,
  XLSX_VALUE_LENGTH_50MB: XLSX_VALUE_LENGTH_50MB,
  XLSX_VALUE_LENGTH_50MIB: XLSX_VALUE_LENGTH_50MIB,
  DOCX_PAGES: DOCX_PAGES,
  DOCX_BLOCKS: DOCX_BLOCKS,
  DOCX_PAGE_BREAKS: DOCX_PAGE_BREAKS,
  DOCX_PAGE_HEIGHT: DOCX_PAGE_HEIGHT,
  PPTX_SLIDES: PPTX_SLIDES,
  PPTX_CONTROL_SLIDES: PPTX_CONTROL_SLIDES,
  sha256: sha256,
  rssBytes: rssBytes,
  buildXlsx: buildXlsx,
  xlsxManifests: xlsxManifests,
  buildDocxPackage: buildDocxPackage,
  docxManifest: docxManifest,
  pptxSlides: pptxSlides,
  buildPptx: buildPptx,
};
