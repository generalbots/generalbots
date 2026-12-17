use super::support::{
    forbid_match, forbid_text, line_count, locale_has_key, read, require_match, require_text,
    span, LOCALES_EIGHT,
};

const MENU: &str = "botui/ui/suite/docs/modules/02b_export.js";
const HELPERS: &str = "botui/ui/suite/docs/docs-export-helpers.js";
const RUNNER: &str = "botui/ui/suite/tests/webtest-office-fidelity.js";
const KEYS: &[&str] = &["status-in-progress", "action-cancel"];

#[test]
fn export_progress_status_region_is_polite_and_delayed() {
    let menu = read(MENU);
    let region = span(&menu, "function statusRegion()", "function clearStatus()");
    assert!(
        region.len() > 140,
        "non-vacuity: status region body must be substantial, got {}",
        region.len()
    );
    for needle in [
        "setAttribute(\"role\", \"status\")",
        "setAttribute(\"aria-live\", \"polite\")",
        "setAttribute(\"aria-atomic\", \"true\")",
    ] {
        require_text(&region, needle, "status region accessibility");
    }
    for needle in [
        "PROGRESS_DELAY_MS = 200",
        "setTimeout(showProgress, PROGRESS_DELAY_MS)",
        "docsT(\"status-in-progress\", \"In Progress\")",
        "docsT(\"action-cancel\", \"Cancel\")",
    ] {
        require_text(&menu, needle, "progress delay and keys");
    }
    let show = span(&menu, "function showProgress()", "function clearProgress()");
    require_text(&show, "querySelector(\".docs-export-progress-text\")", "progress text child");
    require_text(&show, "progressControls();", "Cancel control installed with progress");
}

#[test]
fn export_cancel_aborts_and_every_settle_restores_idle() {
    let menu = read(MENU);
    let clear = span(&menu, "function clearProgress()", "function cancelExport()");
    for needle in [
        "clearTimeout(progressTimer)",
        "progressTimer = null",
        "exportController = null",
        "clearStatus();",
    ] {
        require_text(&clear, needle, "clearProgress");
    }
    let cancel = span(&menu, "function cancelExport()", "function close()");
    require_text(&cancel, "controller.abort();", "Cancel aborts request");
    require_text(&cancel, "clearProgress();", "Cancel restores idle");

    let export_fn = span(&menu, "function exportAs(format)", "function open(anchor)");
    for needle in [
        "cancelExport();",
        "signal: controller ? controller.signal : null",
        "onStart: function ()",
        "onSettle: function (outcome)",
        "clearProgress();",
        "outcome !== \"cancelled\"",
    ] {
        require_text(&export_fn, needle, "exportAs lifecycle");
    }
}

#[test]
fn export_helpers_forward_signal_and_never_fall_back_after_abort() {
    let helpers = read(HELPERS);
    let func = span(
        &helpers,
        "function GBDocsExport(format, id, opts) {",
        "window.GBDocsExport = GBDocsExport;",
    );
    assert!(
        func.len() > 1500,
        "non-vacuity: exporter body must be substantial, got {}",
        func.len()
    );
    for needle in [
        "var options = opts || {};",
        "fetchOptions.signal = options.signal",
        "options.onStart",
        "settle(\"success\")",
        "options.signal && options.signal.aborted",
        "settle(\"cancelled\")",
        "settle(\"fallback\")",
    ] {
        require_text(&func, needle, "GBDocsExport contract");
    }
    let at_abort = func.find("options.signal && options.signal.aborted");
    let at_fallback = func.find("var article = document.querySelector");
    let order_ok = match (at_abort, at_fallback) {
        (Some(abort), Some(fallback)) => fallback > abort,
        _ => false,
    };
    assert!(order_ok, "abort gate must run before local-save fallback");
}

#[test]
fn export_keys_locales_and_module_budget() {
    for key in KEYS.iter().copied() {
        for locale in LOCALES_EIGHT.iter().copied() {
            assert!(
                locale_has_key(locale, key),
                "{locale} is missing key {key}"
            );
        }
    }
    for rel in [MENU, HELPERS] {
        let src = read(rel);
        if rel == MENU {
            assert!(
                line_count(&src) < 450,
                "{rel} must stay under 450 lines"
            );
        }
        assert!(src.len() > 500, "{rel} must remain a shipped module");
        forbid_match(&src, r"(?i)\bhttps?://", &format!("{rel} external URL"));
        forbid_match(
            &src,
            r"(?i)\b(?:cdn|unpkg|jsdelivr|cdnjs)\b",
            &format!("{rel} external CDN"),
        );
    }
    let runner = read(RUNNER);
    require_text(
        &runner,
        "require(\"./webtest-office-fidelity/84_export_progress_cancel\")",
        "guard 84 required by runner",
    );
    require_match(
        &read(MENU),
        r#"docsT\(\"action-cancel\""#,
        "cancel key through docsT",
    );
    forbid_text(&read(MENU), "http://", "menu has no external URL");
}
