use super::*;

// ─────────────────────────────────────────────────────────────────────────────
// 1. import_limits_safe_failure.test.js
// ─────────────────────────────────────────────────────────────────────────────

#[test]
pub(crate) fn import_limits_safe_failure_contract() {
    let policy = read_repo("botserver/crates/botsecurity-core/src/upload_policy.rs");
    let gate = read_repo("botserver/crates/botdrive/src/document_import.rs");
    let preview = read_repo("botui/ui/suite/drive/modules/08_preview.js");
    let gb_open = read_repo("botui/ui/suite/js/gb-open.js");
    let mut c = Checker::new();

    for upload_class in [
        "DocumentImport",
        "SpreadsheetImport",
        "PresentationImport",
        "ProjectImport",
    ] {
        c.contains(
            &policy,
            &format!("UploadClass::{upload_class}"),
            &format!("upload policy declares {upload_class}"),
        );
    }
    c.contains(
        &policy,
        "pub fn limits_for(class: UploadClass)",
        "the policy is selected by endpoint class",
    );
    c.contains(
        &policy,
        "pub fn max_bytes(class: UploadClass) -> usize",
        "one helper exposes the byte cap",
    );
    c.check(
        policy.contains("static DOC_IMPORT_LIMITS")
            && policy.contains("static SHEET_IMPORT_LIMITS")
            && policy.contains("static SLIDES_IMPORT_LIMITS")
            && policy.contains("static PROJECT_IMPORT_LIMITS"),
        "every office importer has a distinct cap and allowlist",
    );

    c.contains(
        &gate,
        "pub enum DocumentImportKind",
        "the gate is typed by the import kind",
    );
    c.contains(
        &gate,
        "pub fn max_bytes(self) -> u64",
        "the kind resolves its own byte cap",
    );
    c.contains(
        &gate,
        "pub const DEFAULT_MAX_MILLIS: u64 = 120_000;",
        "a wall-clock budget bounds the conversion",
    );
    c.contains(
        &gate,
        "pub const DRIVE_READ_TIMEOUT_SECS: u64 = 30;",
        "a Drive read has its own timeout",
    );
    c.contains(
        &gate,
        "pub enum ImportLimitError",
        "refusals are typed",
    );
    for variant in [
        "TooLarge",
        "TooManyRows",
        "TooManyPages",
        "TimedOut",
        "ReadTimedOut",
        "SizeUnknown",
    ] {
        c.contains(
            &gate,
            variant,
            &format!("ImportLimitError has {variant}"),
        );
    }
    c.contains(
        &gate,
        "pub fn message(self) -> String",
        "the user gets a safe, actionable message",
    );
    c.contains(
        &gate,
        "pub fn json_body(self) -> serde_json::Value",
        "the refusal has a stable machine body",
    );
    let body = between(&gate, "pub fn json_body(self)", "impl std::fmt::Display");
    c.check(
        !regex_matches(r"(?i)confidential|filename|tenant", body),
        "the refusal body does not echo content or tenant",
    );
    c.check(
        gate.contains("pub fn check_bytes(&self, bytes: u64)")
            && gate.contains("pub fn check_time(&self)"),
        "byte and time checks are separate and callable before persistence",
    );
    c.contains(
        &gate,
        "pub async fn read_object_bounded(",
        "Drive imports read through a bounded helper",
    );
    let bounded = between(
        &gate,
        "pub async fn read_object_bounded(",
        "/// Best-effort removal",
    );
    check_ordered(
        &mut c,
        bounded,
        &[
            "drive.get_object_metadata(bucket, key)",
            "if metadata.size > max_bytes",
            "drive.get_object(bucket, key)",
        ],
        "read_object_bounded",
    );
    c.contains(
        &gate,
        "pub async fn cleanup_partial_write(",
        "a failed import can clean the object it wrote",
    );
    c.contains(
        &gate,
        "drive.delete_object(bucket, key)",
        "cleanup deletes the partial object",
    );

    let docs = read_repo("botserver/crates/botdocs/src/handlers_api/import.rs");
    let docs_gate = between(
        &docs,
        "let guard = ImportGuard::new(DocumentImportKind::Docs);",
        "let title = filename",
    );
    check_ordered(
        &mut c,
        docs_gate,
        &[
            "guard.check_bytes(bytes.len() as u64)",
            "admit(WorkClass::DocsImport",
            "upload_policy::validate_upload(",
            "let content = match format.as_str() {",
            "guard.check_time()",
        ],
        "Docs import",
    );
    c.check(
        match (
            docs.find("save_document(&state, &user_id, &doc)"),
            docs.find("guard.check_time()"),
        ) {
            (Some(save), Some(time)) => save > time,
            _ => false,
        },
        "Docs saves only after the time budget passes",
    );
    c.contains(
        &docs,
        "persist_original_docx(",
        "the original Office package is kept for recovery",
    );
    c.check(
        docs.contains("if let Err(e) = save_document")
            && docs.contains("macro_strip::strip_executable_parts"),
        "a failed save is reported and executable parts are stripped first",
    );

    let sheet = read_repo("botserver/crates/botsheet/src/handlers/export_import.rs");
    let sheet_gate = between(&sheet, "// #3576 — one size/count/time gate", "let title =");
    c.contains(
        sheet_gate,
        "guard.check_bytes",
        "Sheets checks the bytes before parsing",
    );
    c.contains(
        sheet_gate,
        "guard.check_time()",
        "Sheets checks time before persisting",
    );
    c.contains(
        &sheet,
        "ImportGuard::new(DocumentImportKind::Sheets)",
        "Sheets uses the shared size/count/time guard",
    );
    c.contains(
        &sheet,
        "a failed save must not leave a half-written workbook",
        "Sheets documents the no-partial-save rule",
    );

    let slides = read_repo("botserver/crates/botslides/src/handlers/import.rs");
    let slides_persist = read_repo("botserver/crates/botslides/src/handlers/import_persist.rs");
    let slides_gate = between(&slides, "// #3576 — shared size/count/time gate", "let now =");
    c.contains(
        slides_gate,
        "guard.check_bytes",
        "Slides checks the bytes before parsing",
    );
    c.contains(
        &slides,
        "guard.check_time()",
        "Slides checks time before publishing the deck",
    );
    c.check(
        slides.contains("cleanup_partial_write")
            || slides.contains("delete_object")
            || slides_persist.contains("cleanup_partial_write")
            || slides_persist.contains("delete_object"),
        "Slides removes a package it wrote when a later step fails",
    );

    let project_limits = read_repo("botserver/crates/botproject/src/import/limits.rs");
    c.contains(
        &project_limits,
        "pub fn enforce_import_limits",
        "Projects bound tasks/resources/assignments before storing",
    );
    c.contains(
        &project_limits,
        "pub fn preflight_ms_project_xml",
        "Projects refuse an oversized task list before XML materialisation",
    );
    c.contains(
        &project_limits,
        "pub const MAX_IMPORT_TASKS",
        "Projects have an explicit object cap",
    );

    let gate_tests = read_repo("botserver/crates/botdrive/src/document_import_tests.rs");
    for test in [
        "fn every_kind_uses_the_endpoint_cap()",
        "fn the_time_cap_can_only_tighten_the_default()",
        "fn the_clock_refuses_only_after_the_limit()",
        "fn refusals_are_content_free_and_keep_the_http_contract()",
        "fn the_guard_budget_never_exceeds_the_kind_cap()",
    ] {
        c.contains(&gate_tests, test, &format!("gate test exists: {test}"));
    }
    let project_tests = read_repo("botserver/crates/botproject/src/import/limits_tests.rs");
    for test in [
        "fn every_collection_has_a_ceiling()",
        "fn xml_preflight_counts_task_elements_without_allocating_a_tree()",
    ] {
        c.contains(
            &project_tests,
            test,
            &format!("project test exists: {test}"),
        );
    }
    let sheet_binary =
        read_repo("botserver/crates/botsheet/src/storage/import_binary/limits.rs");
    c.contains(
        &sheet_binary,
        "ImportBudget",
        "Sheets binary import uses the shared row/page budget",
    );

    c.contains(
        &preview,
        "function showDrivePdfPreview(body, blob)",
        "PDF preview exists",
    );
    c.contains(
        &preview,
        "var url = drivePreviewMediaUrl(blob);",
        "the PDF preview is built from a local object URL",
    );
    c.check(
        preview.contains("window.GBOpen.external(url)")
            && preview.contains("w.opener = null")
            && gb_open.contains("\"noopener,noreferrer\""),
        "opening the PDF elsewhere keeps no opener and no referrer",
    );
    c.contains(
        &preview,
        "previewShellObjectUrl = URL.createObjectURL(blob)",
        "media previews use an in-memory blob",
    );
    c.contains(
        &preview,
        "URL.revokeObjectURL(previewShellObjectUrl)",
        "the blob URL is revoked when the preview closes",
    );
    c.check(
        !preview.contains("fetch(") && !preview.contains("XMLHttpRequest"),
        "the preview module performs no network request",
    );
    c.check(
        !regex_matches(
            r#"<object|<embed|createElement\("object"\)|createElement\("embed"\)"#,
            &preview,
        ),
        "the preview never instantiates active embedded content",
    );
    c.check(
        preview.contains("renderDrivePreviewError") && preview.contains("Download"),
        "a decode failure gives a safe error and a Download recovery path",
    );
    c.contains(
        &read_repo("botui/ui/suite/docs/shared-viewer.js"),
        "docsSanitizeHtml",
        "the Docs shared reader sanitizes the generated HTML",
    );
    c.contains(
        &read_repo("botui/ui/suite/slides/slides-shared.js"),
        "textContent",
        "the Slides shared reader writes text nodes, not markup",
    );

    c.finish();
}

