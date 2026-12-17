//! Rust port of botui/ui/suite/tests/webtest-sheet-ocr/30_pipeline_baseline.js.
//! Characterization of the shipped local ingest simulation, its fixture data
//! model, and the server OCR/PDF/barcode boundaries.

use super::ingest_model::{
    cell_at, is_low_cell, reviewable_cells, Cell, Parse, Policy, Preview, Region, State, THRESHOLD,
};
use super::ingest_preview::build_preview;
use super::support::{
    forbid_match, forbid_text, read, require_match, require_text, suite,
};

const CORE: &str = "sheet/js/modules-sheet-advanced/59_ingest_core.js";
const SIM: &str = "sheet/js/modules-sheet-advanced/59a_ingest_sim.js";
const CELLS: &str = "sheet/js/modules-sheet-advanced/59b_ingest_cells.js";
const REVIEW: &str = "sheet/js/modules-sheet-advanced/62_ingest_review.js";
const BATCH: &str = "sheet/js/modules-sheet-advanced/63_ingest_batch.js";
const PREVIEW: &str = "sheet/js/modules-sheet-advanced/60_ingest_preview.js";
const POLICY: &str = "sheet/js/modules-sheet-advanced/64_ingest_policy.js";
const OCR_RS: &str = "botserver/src/core/bot/pipeline/turn_hooks/text_recognition.rs";
const ATTACH_RS: &str = "botserver/src/core/bot/pipeline/turn_hooks/attachments.rs";
const PDF_RS: &str = "botserver/crates/botdocs/src/import_pdf.rs";
const BARCODE_RS: &str = "botserver/crates/botbasic_data/src/keywords/products.rs";

fn ingest_sources() -> String {
    let mut out = String::new();
    for rel in [CORE, SIM, CELLS, REVIEW, BATCH, PREVIEW, POLICY] {
        out.push_str(&suite(rel));
        out.push('\n');
    }
    out
}

#[test]
fn parse_creation_needs_no_document_bytes_and_yields_fixture() {
    let sim = suite(SIM);
    require_text(&sim, "function simulateParse(name) {", "fixture parse selector");
    require_text(
        &sim,
        "return /invoice/i.test(String(name || \"\")) ? invoiceParse(name) : statementParse(name);",
        "filename selects fixture only",
    );
    require_text(&sim, "function ensureParse(target, fileId) {", "ensureParse helper");
    require_text(
        &sim,
        "var file = target.files.filter(function (item) { return item.id === fileId; })[0];",
        "known file lookup",
    );
    require_text(
        &sim,
        "target.parses[fileId] = simulateParse(file ? file.name : fileId);",
        "unknown filename still yields fixture",
    );
    let mut state = State::empty();
    state.ensure_parse("unknown-bytes.bin");
    let parse = match state.parses.get("unknown-bytes.bin") {
        Some(item) => item,
        None => {
            assert!(false, "parse fixture must be created for unknown bytes");
            return;
        }
    };
    assert_eq!(parse.pages, 3);
    assert_eq!(parse.rows[0][0].value, "Date");
    assert_eq!(
        Parse::keys(),
        vec!["name", "kind", "pages", "columns", "rows", "structures"]
    );
}

#[test]
fn review_queue_contains_only_three_fixture_cells_below_threshold() {
    let review = suite(REVIEW);
    require_text(
        &review,
        "if (C.isLow(cellValue) || C.isUnreadable(cellValue)) {",
        "review queue predicate",
    );
    let state = State::seeded();
    let parse = state.parses.get("stmt");
    let cells = reviewable_cells(parse);
    let low: Vec<(usize, usize)> = cells
        .iter()
        .filter(|(row, col)| is_low_cell(cell_at(parse, *row, *col)))
        .cloned()
        .collect();
    assert_eq!(cells.len(), 3);
    assert_eq!(low.len(), 3);
    let labels: Vec<String> = low
        .iter()
        .map(|(row, col)| super::ingest_model::cell_label(parse, *row, *col))
        .collect();
    assert_eq!(labels, vec!["C3".to_string(), "C5".to_string(), "E9".to_string()]);
    assert!(cells.iter().all(|(row, col)| {
        match cell_at(parse, *row, *col) {
            Some(item) => item.confidence < THRESHOLD,
            None => false,
        }
    }));
}

#[test]
fn table_structures_are_a_three_item_literal_and_preview_shape_is_fixed() {
    let sim = suite(SIM);
    require_text(
        &sim,
        "{ kind: \"subtotal\", row: 6, page: 2, col: 0, colSpan: 1 },",
        "subtotal fixture structure",
    );
    require_text(
        &sim,
        "{ kind: \"merged\", row: 6, page: 2, col: 1, colSpan: 2 },",
        "merged fixture structure",
    );
    require_text(
        &sim,
        "{ kind: \"repeated-header\", row: 7, page: 3, col: 0, colSpan: 5 },",
        "repeated header fixture structure",
    );
    let state = State::seeded();
    let parse = state.parses.get("stmt");
    let parse = match parse {
        Some(item) => item,
        None => {
            assert!(false, "seeded parse missing");
            return;
        }
    };
    assert_eq!(parse.structures.len(), 3);
    let kinds: Vec<&str> = parse.structures.iter().map(|item| item.kind).collect();
    assert_eq!(kinds, vec!["subtotal", "merged", "repeated-header"]);
    let preview = build_preview(&state, "stmt");
    assert_eq!(
        Preview::keys(),
        vec!["fileId", "rows", "createdAt"]
    );
    assert_eq!(preview.file_id, "stmt");
}

#[test]
fn confidence_page_and_region_are_fixture_metadata() {
    let sim = suite(SIM);
    require_text(
        &sim,
        "function cell(value, confidence, page, region, unreadable) {",
        "fixture cell constructor",
    );
    let state = State::seeded();
    let parse = state.parses.get("stmt");
    let cell = match cell_at(parse, 2, 2) {
        Some(item) => item,
        None => {
            assert!(false, "fixture cell C3 missing");
            return;
        }
    };
    assert_eq!(
        Cell::keys(),
        vec!["value", "confidence", "page", "region", "unreadable"]
    );
    assert_eq!(cell.confidence, 0.62);
    assert_eq!(cell.page, 1);
    assert_eq!(cell.region.x, 410);
    assert_eq!(cell.region.y, 110);
    assert_eq!(cell.region.w, 90);
    assert_eq!(cell.region.h, 18);
    assert_eq!(Region::keys(), vec!["x", "y", "w", "h"]);
}

#[test]
fn batch_state_is_four_hardcoded_files_with_simulated_statuses() {
    let core = suite(CORE);
    require_text(&core, "function emptyState() {", "empty state fixture");
    require_text(&core, "localOnly: true,", "local-only marker");
    require_text(
        &core,
        "{ id: \"stmt\", name: \"march-statement.pdf\", status: \"queued\", error: \"\" },",
        "statement batch file",
    );
    require_text(
        &core,
        "{ id: \"inv\", name: \"invoice-batch.pdf\", status: \"queued\", error: \"\" },",
        "invoice batch file",
    );
    require_text(
        &core,
        "{ id: \"photo\", name: \"receipt-photo.png\", status: \"queued\", error: \"\" },",
        "photo batch file",
    );
    require_text(
        &core,
        "{ id: \"bad\", name: \"corrupt-scan.pdf\", status: \"queued\", error: \"\" },",
        "corrupt batch file",
    );
    require_text(&core, "function defaultPolicy() {", "default policy fixture");
    require_text(&core, "retainDays: 30,", "retain days default");
    require_text(&core, "ocrStored: true,", "ocr stored default");
    require_text(&core, "lastRemoved: null,", "last removed default");
    let state = State::empty();
    let names: Vec<&str> = state.files.iter().map(|file| file.name.as_str()).collect();
    assert_eq!(
        names,
        vec![
            "march-statement.pdf",
            "invoice-batch.pdf",
            "receipt-photo.png",
            "corrupt-scan.pdf"
        ]
    );
    assert!(state.files.iter().all(|file| file.status == "queued"));
    assert_eq!(
        Policy::keys(),
        vec!["retainDays", "ocrStored", "ocrText", "lastRemoved"]
    );
}

#[test]
fn no_per_page_language_field_exists_in_ingest_data_model() {
    let sim = suite(SIM);
    forbid_match(&sim, r"(?i)\blanguage\b|\blocale\b", "sim fixture model");
    assert!(!Parse::keys().contains(&"language"));
    for key in Cell::keys() {
        assert_ne!(key, "language");
        assert_ne!(key, "locale");
    }
    let state = State::seeded();
    let parse = match state.parses.get("stmt") {
        Some(item) => item,
        None => {
            assert!(false, "seeded parse missing");
            return;
        }
    };
    assert_eq!(parse.rows.len(), 10);
    assert!(parse.rows.iter().all(|row| row.iter().all(|cell| {
        !cell.value.to_lowercase().contains("language")
            && !cell.value.to_lowercase().contains("locale")
    })));
}

#[test]
fn ingest_surface_imports_no_ocr_pdf_file_or_network_primitive() {
    for rel in [CORE, SIM, CELLS, REVIEW, BATCH, PREVIEW, POLICY] {
        let src = suite(rel);
        forbid_match(
            &src,
            r"(?i)tesseract|pdfjs|pdf_extract|OcrEngine",
            &format!("{rel} OCR/PDF engine reference"),
        );
        forbid_match(
            &src,
            r"FileReader|Blob|ImageData|getImageData|createImageBitmap|<canvas",
            &format!("{rel} image byte primitive"),
        );
        forbid_match(
            &src,
            r"\bfetch\s*\(|XMLHttpRequest|new\s+WebSocket|Worker\(",
            &format!("{rel} network primitive"),
        );
    }
}

#[test]
fn shipped_ui_explicitly_declares_simulation_and_local_only_limits() {
    // Drift: several older module-header comments were removed. The current
    // source still declares local-only simulation in the core/localOnly flag,
    // the policy note and the simulated batch-failure copy.
    let core = suite(CORE);
    require_text(
        &core,
        "Local only - simulated parse preview in this browser; not saved to the workbook, no OCR, no file upload or deletion.",
        "local-only simulation notice",
    );
    require_text(&core, "localOnly: true,", "localOnly state flag");
    let policy = suite(POLICY);
    require_text(
        &policy,
        "No originals are uploaded, processed in a tenant or deleted by this preview.",
        "policy local-only note",
    );
    let batch = suite(BATCH);
    require_text(&batch, "parse failed (simulated)", "simulated batch failure copy");
    let sim = suite(SIM);
    require_text(&sim, "function simulateParse(name) {", "in-browser simulation only");
}

#[test]
fn no_image_cleanup_duplicate_or_table_detection_primitive_is_not_present() {
    let src = ingest_sources();
    forbid_match(
        &src,
        r"(?i)deskew|dewarp|grayscale|contrast|rotateImage|auto.?crop|duplicate.?detect",
        "image cleanup or duplicate detection",
    );
    forbid_match(
        &src,
        r"(?i)table.?detect|detect.?table|extract.?table|header.?infer",
        "table detection or inference",
    );
}

#[test]
fn batch_processing_is_local_simulated_without_retry_or_fetch() {
    let batch = suite(BATCH);
    require_text(
        &batch,
        "var STATUSES = [\"queued\", \"parsing\", \"review\", \"ready\", \"failed\"];",
        "batch statuses",
    );
    require_text(&batch, "function startBatch(ctx) {", "start batch helper");
    require_text(&batch, "if (/corrupt|bad/i.test(file.name)) {", "deterministic failure rule");
    require_text(&batch, "file.status = \"failed\";", "simulated failed status");
    require_text(&batch, "function completeBatch(ctx) {", "complete batch helper");
    require_text(
        &batch,
        "window.SheetIngestSim.ensureParse(target, file.id);",
        "complete batch uses local fixture parser",
    );
    forbid_text(&batch, "retry", "batch has no retry");
    forbid_match(&batch, r"(?i)retry|backoff|setTimeout|Worker\(|\bfetch\s*\(", "batch I/O or retry");
}

#[test]
fn real_ocr_engine_is_windows_only_and_wired_to_attachments_not_sheets() {
    let ocr = read(OCR_RS);
    let attachments = read(ATTACH_RS);
    require_match(&ocr, r"Windows\.Media\.Ocr", "Windows OCR engine");
    require_match(&ocr, r"#\[cfg\(windows\)\]", "windows implementation gate");
    require_match(&ocr, r"#\[cfg\(not\(windows\)\)\]", "non-windows fallback gate");
    require_match(&ocr, r"Ok\(String::new\(\)\)", "empty non-windows fallback");
    require_match(&attachments, r"text_recognition::recognize", "attachments call OCR");
    let sources = ingest_sources();
    forbid_match(
        &sources,
        r"text_recognition|Windows\.Media\.Ocr|OcrEngine",
        "sheet ingest sources never call OCR",
    );
}

#[test]
fn docs_pdf_import_and_scan_barcode_are_different_features() {
    let pdf = read(PDF_RS);
    let barcode = read(BARCODE_RS);
    require_match(&pdf, r"pdf_extract::extract_text_from_mem", "PDF text extraction");
    forbid_match(&pdf, r"OcrEngine|Tesseract|deskew", "no OCR in PDF import");
    require_match(&barcode, r"SCAN BARCODE", "scan barcode keyword");
    require_match(&barcode, r"api/barcode/scan", "barcode scan endpoint");
}
