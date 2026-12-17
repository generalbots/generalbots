use super::support::{forbid_match, forbid_text, read, require_match, require_text};

const BASE: &str = "botui/ui/suite/sheet/js/modules-sheet-advanced/";
const SOURCES: &[&str] = &[
    "59_ingest_core.js",
    "59a_ingest_sim.js",
    "59b_ingest_cells.js",
    "60_ingest_preview.js",
    "61_ingest_map.js",
    "62_ingest_review.js",
    "63_ingest_batch.js",
    "64_ingest_policy.js",
    "65_ingest_boot.js",
];

fn source(name: &str) -> String {
    read(&format!("{BASE}{name}"))
}

#[test]
fn static_nine_modules_contain_no_network_parser_or_ocr_engine() {
    for name in SOURCES {
        let text = source(name);
        for (pattern, label) in [
            (r"\bfetch\s*\(", "calls fetch"),
            (r"XMLHttpRequest", "uses XMLHttpRequest"),
            (r"new\s+WebSocket", "opens a WebSocket"),
            (r"FileReader", "reads file bytes"),
            (r"Tesseract|pdfjs|PDFJS", "bundles an OCR/PDF parser"),
        ] {
            forbid_match(&text, pattern, &format!("{name} {label}"));
        }
    }
}

#[test]
fn static_local_only_and_deferred_boundaries_are_declared() {
    // The JavaScript suite originally pinned header comments in all nine
    // modules. Those comments are no longer shipped, so the port pins the
    // current local-only notices, mutation boundaries and no-network guards.
    let core = source(SOURCES[0]);
    require_text(
        &core,
        "Local only - simulated parse preview in this browser; not saved to the workbook, no OCR, no file upload or deletion.",
        "core declares the local-only browser preview boundary",
    );
    require_match(
        &core,
        r#"note\.setAttribute\("data-i18n", "sheet-ingest-local-note"\);"#,
        "local note stays localised",
    );

    let sim = source(SOURCES[1]);
    require_text(&sim, "function simulateParse(name) {", "simulation entry point");
    require_text(
        &sim,
        "function statementParse(name) {",
        "fixture builder does not read document bytes",
    );
    forbid_text(&sim, "readAs", "simulation must not read document bytes");

    let cells = source(SOURCES[2]);
    forbid_text(&cells, "document.", "cell helpers stay pure of DOM reads");
    forbid_text(&cells, "localStorage", "cell helpers have no persistence side effects");
    require_text(&cells, "function colName(index) {", "cell helpers stay pure logic");

    let preview = source(SOURCES[3]);
    require_text(
        &preview,
        "Simulated parse result. No PDF, image or CSV is actually read.",
        "preview declares simulated result only",
    );
    require_text(&preview, "sheet-ingest-preview-note", "preview note key");

    let map = source(SOURCES[4]);
    require_text(
        &map,
        "C.mutate(function (target) { target.mappings[fileId] = chosen; });",
        "mapping writes only to local state",
    );
    require_text(
        &map,
        "\"Column mapping saved to the local preview.\"",
        "mapping status stays local",
    );

    let review = source(SOURCES[5]);
    require_text(
        &review,
        "Corrections are recorded, never silently applied.",
        "review documents recorded corrections",
    );
    require_text(&review, "sheet-ingest-review-note", "review note key");

    let batch = source(SOURCES[6]);
    require_text(
        &batch,
        "Per-file status; a failed file never aborts the batch.",
        "batch documents isolated failure",
    );
    require_text(
        &batch,
        "\"{ $name }: parse failed (simulated)\"",
        "batch failures are simulated",
    );

    let policy = source(SOURCES[7]);
    require_match(
        &policy,
        r"No originals are uploaded, processed in a tenant[\s\S]*deleted by this preview\.",
        "policy declares no upload, tenant processing or deletion",
    );

    let boot = source(SOURCES[8]);
    require_text(&boot, "function wireButton() {", "boot wires the toolbar locally");
    require_text(
        &boot,
        "window.addEventListener(\"gb-sheet-locale\", relocalize);",
        "boot only listens for local relocalisation",
    );
    require_text(
        &boot,
        "if (document.readyState === \"loading\") {",
        "boot runs offline on DOM ready",
    );
}
