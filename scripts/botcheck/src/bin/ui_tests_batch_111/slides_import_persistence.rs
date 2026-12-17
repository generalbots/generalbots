use super::support::{
    forbid_match, forbid_text, line_count, locale_has_key, read, require_match, require_text,
    span, LOCALES_EIGHT,
};
use regex::Regex;

const IMPORT: &str = "botserver/crates/botslides/src/handlers/import.rs";
const PERSIST: &str = "botserver/crates/botslides/src/handlers/import_persist.rs";
const NOTICE: &str = "botserver/crates/botslides/src/import_notice.rs";
const TESTS: &str = "botserver/crates/botslides/src/handlers/import_persistence_tests.rs";
const RUNNER: &str = "botui/ui/suite/tests/webtest-office-fidelity.js";
const KEY: &str = "file-macros-removed";

fn compact(src: &str) -> String {
    match Regex::new(r"\s+") {
        Ok(rx) => rx.replace_all(src, "").to_string(),
        Err(error) => {
            assert!(false, "bad whitespace regex: {error}");
            src.to_string()
        }
    }
}

#[test]
fn slides_import_handler_funnels_success_through_storage_gate() {
    let src = read(IMPORT);
    assert!(
        src.len() > 9000,
        "non-vacuity: import.rs must be the real handler, got {}",
        src.len()
    );
    assert!(
        src.lines().count() <= 450,
        "import.rs must stay within 450 lines"
    );
    let persist = read(PERSIST);
    assert!(
        line_count(&persist) < 450,
        "import_persist.rs must stay under 450 lines"
    );
    let flat = compact(&format!("{src}\n{persist}"));

    assert!(
        persist.len() > 600,
        "persist_import must be substantial, got {}",
        persist.len()
    );
    require_text(
        &src,
        "use import_persist::persist_import;",
        "handler uses shared persistence gate",
    );
    for needle in [
        "save_presentation_to_drive(drive, user_id, presentation)",
        "save_presentation_pptx(drive, user_id, &presentation.id, bytes)",
        "with_notices(presentation, notices)",
        "map_err(|error|",
    ] {
        require_text(&persist, needle, "persistence gate");
    }
    require_text(
        &flat,
        "log_and_sanitize_json(&error",
        "storage failures use shared sanitizer",
    );
    forbid_text(&flat, "let_=", "no discarded result on persistence path");
    forbid_text(&flat, "is_ok()", "no swallowed storage error on persistence path");

    let handler = span(
        &src,
        "pub async fn handle_import_presentation",
        "#[cfg(test)]\n#[path = \"import_tests.rs\"]",
    );
    assert!(
        handler.len() > 8000,
        "handler body must be substantial, got {}",
        handler.len()
    );
    assert_eq!(
        super::support::count_matches(&handler, "persist_import_with_source("),
        1,
        "import success path returns through the shared persistence gate"
    );
    require_text(
        &handler,
        "persist_import_with_source(",
        "handler uses shared persistence gate",
    );
    require_text(&handler, "strip_executable_parts(&bytes)", "macros stripped before gate");
    require_text(&handler, "validate_upload(", "shared gate runs before parsing");
    forbid_text(&handler, "audit_hostile_upload(", "payload must not be scanned twice");
    require_text(
        &handler,
        "notices.push(crate::import_notice::macro_notice(",
        "stripped package builds machine-readable notice",
    );
}

#[test]
fn slides_import_notice_reuses_catalogue_key_in_every_locale() {
    let notice = read(NOTICE);
    assert!(
        notice.len() > 2000,
        "non-vacuity: import_notice.rs is the shared builder"
    );
    for needle in [
        "pub(crate) fn macro_notice(",
        "code: \"file-macros-removed\"",
        "message_key: \"file-macros-removed\"",
        "map.insert(\"security_notices\".to_string(), encoded);",
    ] {
        require_text(&notice, needle, "notice builder");
    }
    for locale in LOCALES_EIGHT.iter().copied() {
        assert!(
            locale_has_key(locale, KEY),
            "{locale} is missing key {KEY}"
        );
    }
}

#[test]
fn slides_import_persistence_tests_pin_storage_notices_and_errors() {
    let tests = read(TESTS);
    assert!(
        tests.len() > 3000,
        "non-vacuity: persistence tests must be substantial"
    );
    assert!(
        line_count(&tests) < 450,
        "test file must stay under 450 lines"
    );
    for needle in [
        "a_sanitized_vba_import_persists_the_deck_and_returns_the_notice",
        "\"file-macros-removed\"",
        "list_presentations_from_drive",
        "vbaproject.bin",
        "a_macro_free_import_is_unchanged_and_has_no_security_notice",
        "security_notices",
        "a_storage_failure_is_a_typed_sanitized_error",
        "INTERNAL_SERVER_ERROR",
    ] {
        require_text(&tests, needle, "persistence test pin");
    }

    let runner = read(RUNNER);
    require_text(
        &runner,
        "require(\"./webtest-office-fidelity/85_slides_import_persistence\")",
        "guard 85 required by runner",
    );
    for rel in [IMPORT, PERSIST, NOTICE, TESTS] {
        let src = read(rel);
        forbid_match(&src, r"(?i)\bhttps?://", &format!("{rel} external URL"));
        forbid_match(
            &src,
            r"(?i)\b(?:cdn|unpkg|jsdelivr|cdnjs)\b",
            &format!("{rel} external CDN"),
        );
    }
    require_match(&compact(&read(PERSIST)), r"save_presentation_to_drive", "persist marker");
}
