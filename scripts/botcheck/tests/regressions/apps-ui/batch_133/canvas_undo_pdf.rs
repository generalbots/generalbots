//! Rust port of botui/ui/suite/tests/webtest-uat-gaps/10_canvas_undo_pdf.js.

use super::canvas_model::CanvasApp;
use super::support::{require_text, suite};

#[test]
fn undo_pdf_sources_restore_snapshots_and_write_pdf() {
    let tools = suite("canvas/modules/03_canvas_tools.js");
    let export = suite("canvas/modules/04_canvas_export_api.js");

    require_text(
        &tools,
        "function restoreHistory(index) {",
        "history restore helper exists",
    );
    require_text(&tools, "C.historyIndex = index;", "restore moves history index");
    require_text(
        &tools,
        "C.elements = JSON.parse(C.history[index]);",
        "restore replaces the element list",
    );
    require_text(&tools, "C.undo = function undo() {", "undo is exposed");
    require_text(
        &tools,
        "if (C.historyIndex > 0) restoreHistory(C.historyIndex - 1);",
        "undo steps back one snapshot",
    );
    require_text(
        &tools,
        "C.duplicateSelected = function duplicateSelected() {",
        "duplicateSelected exists",
    );
    require_text(&tools, "translateElement(copy, 20, 20);", "duplicate offsets by 20");
    require_text(
        &tools,
        "C.setStrokeColor = function setStrokeColor(color) {",
        "stroke setter records history for selected elements",
    );
    require_text(&export, "C.composeSvg = function composeSvg(bg) {", "SVG composer exists");
    require_text(&export, "} else if (el.type === \"ellipse\") {", "composer renders ellipses");
    require_text(&export, "C.exportPdf = function exportPdf(name, bg) {", "PDF export exists");
    require_text(
        &export,
        "exporter.rasterise(C.composeSvg(bg), { scale: 1 })",
        "PDF rasterises the composed SVG at 1x",
    );
    require_text(&export, "C.writePdf = function writePdf(name, source) {", "PDF writer exists");
    require_text(&export, r#"push("%PDF-1.3\n");"#, "PDF header written");
    require_text(&export, "/MediaBox [0 0 ", "PDF page size from raster dimensions");
    require_text(
        &export,
        "const blob = new Blob(parts, { type: \"application/pdf\" });",
        "PDF blob type",
    );
    require_text(&export, "link.download = name + \".pdf\";", "PDF download name");
}

#[test]
fn undo_three_edits_and_export_post_undo_canvas_as_pdf() {
    let mut app = CanvasApp::new();

    app.set_fill_color("#00ff00");
    app.draw("ellipse", (10.0, 10.0), (50.0, 50.0));
    assert_eq!(
        app.history_len(),
        1,
        "baseline was not saved in history"
    );
    app.select_element_only(0);

    app.set_fill_color("#ff0000");
    app.duplicate_selected();
    app.set_stroke_color("#0000ff");
    assert_eq!(
        app.history_len(),
        4,
        "expected 4 history snapshots, got {}",
        app.history_len()
    );

    app.undo();
    assert_eq!(
        app.elements.len(),
        2,
        "first undo did not remove the restroke/duplicate snapshot"
    );
    assert_eq!(
        app.elements[0].stroke, "#000000",
        "first undo did not restore the black stroke"
    );

    app.undo();
    assert_eq!(app.elements.len(), 1, "second undo did not remove the duplicate");
    assert_eq!(
        app.elements[0].fill, "#ff0000",
        "second undo lost the red fill"
    );

    app.undo();
    assert_eq!(
        app.elements.len(),
        1,
        "third undo should leave the single baseline circle"
    );
    assert_eq!(
        app.elements[0].fill, "#00ff00",
        "third undo did not restore the green circle"
    );
    assert_eq!(app.history_index, 0, "undo did not return to the baseline snapshot");
    assert!(
        app.selected.is_none(),
        "undo left a stale selection"
    );

    app.export_pdf("undo-check", false);
    assert_eq!(
        app.raster_calls.len(),
        1,
        "PDF export did not rasterise the composed SVG"
    );
    let svg = match app.raster_calls.first() {
        Some(call) => call.svg.clone(),
        None => {
            assert!(false, "missing raster call");
            return;
        }
    };
    assert!(
        svg.contains("<ellipse"),
        "PDF source lost the drawn ellipse: {svg}"
    );
    assert!(
        svg.contains("#00ff00"),
        "PDF source is not the post-undo picture: {svg}"
    );
    assert!(
        !svg.contains("#ff0000"),
        "PDF source still has the undone red fill: {svg}"
    );

    let pdf = app.blobs.iter().find(|blob| blob.kind == "application/pdf");
    match pdf {
        Some(pdf) => {
            let content = pdf.parts.concat();
            assert!(
                content.starts_with("%PDF-1.3"),
                "blob is not a PDF: {}",
                &content[..content.len().min(20)]
            );
            assert!(
                content.contains("/MediaBox [0 0 120 80]"),
                "PDF page size does not match the canvas"
            );
        }
        None => assert!(false, "no PDF blob was produced"),
    }

    let link = match app.links.last() {
        Some(link) => link,
        None => {
            assert!(false, "PDF was not offered as a download");
            return;
        }
    };
    assert_eq!(
        link.download, "undo-check.pdf",
        "PDF was not offered under the expected name"
    );
}
