use super::support::{forbid_text, require_text, suite};

fn pivot_source(name: &str) -> String {
    suite(&format!("sheet/js/modules-sheet-advanced/{name}"))
}

#[test]
fn pivot_field_list_and_preview_source_contracts() {
    let fields = pivot_source("22a_pivot_fields.js");
    for needle in [
        "function parseRange", "function extractFields", "function reconcile",
        "id: \"col:\" + c", "field.displayName = field.name +",
        "(field.duplicate || field.blankHeader ? \" (\" + field.address + \")\" : \"\")",
        "blankHeader: !raw", "This field is no longer in the source range.",
        "function normalizeDefinition", "function inferRange", "tableBounds",
    ] {
        require_text(&fields, needle, &format!("pivot fields carries {needle}"));
    }
    let estimate = pivot_source("22a2_pivot_estimate.js");
    for needle in [
        "function estimate", "possibleCells", "WARN_MATRIX_CELLS", "level = \"warn\"",
        "limit === undefined || limit === null ? 5 : Math.max(0, Math.floor(limit) || 0)",
    ] {
        require_text(&estimate, needle, &format!("pivot estimate carries {needle}"));
    }
    let engine = pivot_source("22b_pivot_engine.js");
    for needle in [
        "function computeSync", "rowTotalValues", "colTotalValues", "grandValues",
        "idKey([\"c\", rk, ck, m])", "Object.keys(cells).forEach", "accResult",
    ] {
        require_text(&engine, needle, &format!("pivot engine carries {needle}"));
    }
    forbid_text(&engine, "fetch(", "preview engine issues no network request");
    forbid_text(&engine, "/api/", "preview engine never touches pivot endpoint");

    let shell = pivot_source("22c_pivot_shell.js");
    for needle in [
        "id=\"pivot-field-list\"", "data-pivot-field-list=\"1\"", "data-pivot-move-field",
        "data-pivot-zone=\"", "data-pivot-search=\"1\"", "data-pivot-fields-toggle=\"1\"",
        "data-pivot-filter-values=\"", "data-pivot-applied-filters=\"1\"",
        "data-pivot-value-row=\"", "data-pivot-value-agg=\"", "data-pivot-chip=\"",
        "data-pivot-invalidated=\"1\"", "data-pivot-estimate=\"1\"", "id=\"pivot-form\"",
        "id=\"pivot-result\"", "data-pivot-insert=\"1\"", "data-pivot-destination=\"1\"",
        "data-pivot-overwrite=\"1\"", "data-pivot-name=\"1\"", "id=\"pivot-saved\"",
        "id=\"pivot-status\"", "name=\"source_range\"", "[\"rows\", \"cols\", \"values\", \"filters\"]",
    ] {
        require_text(&shell, needle, &format!("pivot shell carries {needle}"));
    }
    let preview = pivot_source("22c2_pivot_preview.js");
    forbid_text(&preview, "fetch(", "preview renderer issues no network request");
    forbid_text(&preview, "/api/", "preview renderer never commits");
    require_text(&preview, "function renderPreview", "preview renderer exists");
    let dialog = pivot_source("22c_pivot_dialog.js");
    for needle in [
        "state.previewToken", "cancelPreview(modal)", "__pivotPreviewPromise",
        "function runPreview", "runPreview(modal)", "data-pivot-move-field",
        "data-pivot-filter-values", "data-pivot-value-agg", "data-pivot-fields-toggle",
        "dragstart", "\"drop\"", "runPreview(modal); return;",
    ] {
        require_text(&dialog, needle, &format!("pivot dialog carries {needle}"));
    }
}
