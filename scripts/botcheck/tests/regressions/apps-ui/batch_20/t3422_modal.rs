//! Assertions for the #3422 GBModal port.

use super::common::{check, regex, repo_file, suite_file, translate};
use super::t3422_modal_model::*;

#[test]
fn issue_3422_locale_shared_keys() {
    let locales = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
    let required: [(&str, &[&str]); 5] = [
        ("ui-navigation.ftl", &["taskbar-close-all", "taskbar-close-all-label"]),
        (
            "ui-shell.ftl",
            &[
                "window-unsaved",
                "close-all-title",
                "close-all-unsaved-message",
                "close-all-accept",
                "close-all-cancel",
                "close-all-incomplete-title",
                "close-all-incomplete-message",
                "toast-repeated",
            ],
        ),
        ("desktop.ftl", &["modal-accept", "modal-cancel"]),
        ("sheet-reporting.ftl", &["sheet-named-range-prompt"]),
        ("docs-nav.ftl", &["docs-link-url-prompt"]),
    ];
    for locale in locales {
        for (file, keys) in required {
            let text = repo_file(&format!("botlib/locales/{locale}/{file}"));
            for key in keys {
                let pattern = format!("(?m)^{}\\s*=", key);
                check(
                    regex(&pattern).is_match(&text),
                    &format!("{locale} {file} {key}"),
                );
            }
        }
    }
}

#[test]
fn issue_3422_confirm_enter_restores_focus() {
    let mut engine = Engine::default();
    engine.focus("previous");
    let _dialog = engine.confirm("Delete this row?", true, true);
    let html = engine.inner_html();
    let cancel_at = html.find("data-gb-modal-cancel").unwrap_or(usize::MAX);
    let accept_at = html.find("data-gb-modal-accept").unwrap_or(0);
    check(cancel_at < accept_at, "cancel before accept");
    let root = role_for(&engine, "root");
    engine.press(&root, "Enter", false);
    let result = engine.callbacks.clone();
    check(engine.last_result == Some(ModalResult::Bool(true)), "confirm resolves true");
    check(engine.removals.len() == 1, "dialog removed once");
    check(result == vec![Callback::Yes], "onYes once");
    check(engine.focus_is("previous"), "focus restored");
    check(engine.native_confirm == 0, "no native confirm");
    check(!engine.is_open(), "dialog closed after accept");
}

#[test]
fn issue_3422_confirm_escape_and_cancel() {
    let mut engine = Engine::default();
    engine.focus("previous");
    engine.confirm("First?", false, false);
    let root = role_for(&engine, "root");
    engine.press(&root, "Escape", false);
    check(engine.focus_is("previous"), "focus returns after Escape");
    check(engine.removals.len() == 1, "first dialog settled");

    engine.confirm("Second?", false, false);
    let cancel_role = engine.cancel_role();
    engine.press(&cancel_role, "Enter", false);
    engine.cancel();
    check(engine.removals.len() == 2, "cancel button returns false");
    check(engine.focus_is("previous"), "focus returns after cancel");
}

#[test]
fn issue_3422_confirm_and_prompt_focus_trap() {
    let mut engine = Engine::default();
    engine.focus("previous");
    engine.confirm("Trap?", false, false);
    let accept_role = engine.accept_role();
    let cancel_role = engine.cancel_role();
    engine.press(&accept_role, "Tab", false);
    check(engine.focus_is("cancel"), "confirm Tab from accept wraps to cancel");
    engine.press(&cancel_role, "Tab", true);
    check(engine.focus_is("accept"), "confirm Shift+Tab from cancel wraps to accept");
    let root_role = role_for(&engine, "root");
    engine.press(&root_role, "Escape", false);

    engine.prompt("Name?", "range1", false);
    check(engine.focus_is("input"), "prompt focuses its input");
    let prompt_accept = engine.accept_role();
    let prompt_cancel = engine.cancel_role();
    engine.press(&prompt_accept, "Tab", false);
    check(engine.focus_is("cancel"), "prompt Tab from accept wraps to cancel");
    engine.press(&prompt_cancel, "Tab", true);
    check(engine.focus_is("accept"), "prompt Shift+Tab from cancel wraps to accept");
    engine.set_input("  typed value  ");
    let input_role = engine.input_role();
    engine.press(&input_role, "Enter", false);
    check(engine.removals.len() == 2, "prompt settled");
    check(
        engine.last_result == Some(ModalResult::Prompt(Some("typed value".to_string()))),
        "prompt Enter returns the trimmed string",
    );
    check(engine.callbacks.is_empty(), "prompt without callback records none");
    check(engine.last_busy == Some(true), "prompt was busy while settling");
}

#[test]
fn issue_3422_pending_state_disables_actions_once() {
    let mut engine = Engine::default();
    engine.confirm("Submit once?", true, true);
    let accept_role = engine.accept_role();
    let cancel_role = engine.cancel_role();
    let root_role = role_for(&engine, "root");
    engine.accept();
    engine.accept();
    engine.press(&accept_role, "Enter", false);
    engine.press(&cancel_role, "Enter", false);
    engine.press(&root_role, "Enter", false);
    check(engine.removals.len() == 1, "dialog removed once");
    check(engine.callbacks == vec![Callback::Yes], "callbacks fire exactly once");
    let snapshot = engine.removals[0].clone();
    check(snapshot.accept_disabled && snapshot.cancel_disabled, "both actions disabled while pending");
    check(snapshot.busy, "dialog reports aria-busy while pending");
    check(!engine.is_open(), "no dialog stays open");
}

#[test]
fn issue_3422_prompt_default_callback_and_blank() {
    let mut engine = Engine::default();
    engine.prompt("Name this range:", "range1", true);
    check(engine.inner_html().contains("value=\"range1\""), "default value rendered");
    engine.set_input("  typed value  ");
    engine.accept();
    check(
        engine.callbacks == vec![Callback::PromptOk(Some("typed value".to_string()))],
        "legacy onOk callback fired with trimmed value",
    );
    check(engine.native_prompt == 0, "no native prompt");

    engine.confirm("Cancel me:", false, false);
    let root = role_for(&engine, "root");
    engine.press(&root, "Escape", false);
    engine.prompt("Blank?", "", false);
    engine.set_input("   ");
    engine.accept();
    check(engine.removals.len() == 3, "blank prompt still settles null");
    check(engine.last_result == Some(ModalResult::Prompt(None)), "whitespace returns null");
    check(engine.native_prompt == 0, "whitespace never falls back to native prompt");
}

#[test]
fn issue_3422_alert_and_legacy_confirm() {
    let mut engine = Engine::default();
    engine.focus("previous");
    engine.alert("Heads up");
    check(!engine.has_cancel(), "alert has no cancel action");
    engine.accept();
    check(engine.last_result == Some(ModalResult::Undefined), "alert resolves undefined");
    check(engine.last_busy == Some(true), "alert is marked busy while settling");
    check(engine.focus_is("previous"), "focus returns from alert");

    let mut called = Engine::default();
    called.confirm("Remove this?", true, false);
    called.accept();
    check(called.callbacks == vec![Callback::Yes], "legacy callback and promise agree");
}

#[test]
fn issue_3422_modal_source_contract() {
    let source = suite_file("js/gb-modal.js");
    for needle in [
        "var GBModal = window.GBModal || (function () {",
        "function settle(dialog, result)",
        "aria-busy",
        "document.removeEventListener(\"keydown\", dialog.onKeydown, true)",
        "event.key === \"Escape\"",
        "event.key === \"Enter\"",
        "event.key !== \"Tab\"",
        "data-gb-modal-cancel",
        "data-gb-modal-accept",
        "data-gb-modal-input",
        "type=\"password\" autocomplete=\"current-password\"",
        "if (!dialog.sensitive) value = String",
        "if (dialog.sensitive && dialog.input) dialog.input.value = \"\"",
        "if (options?.password) return Promise.resolve(null)",
        "window.GBModal = GBModal;",
    ] {
        check(source.contains(needle), &format!("gb-modal.js lost contract: {needle}"));
    }
    check(translate("modal-accept", Some("OK"), &[]) == "OK", "modal translation fallback works");
}
