//! #4490 — Paper text color must write through the shared format/history path
//! to the owning editor, keep selection across the picker, expose accessible
//! current/mixed state and localize its label.

const TOOLBAR_HTML: &str = include_str!("../../../../../botui/ui/suite/paper/partials/02_toolbar.html");
const TOOLBAR_JS: &str = include_str!("../../../../../botui/ui/suite/paper/modules/02_paper_toolbar.js");
const COLOR_JS: &str = include_str!("../../../../../botui/ui/suite/paper/modules/02a_paper_text_color.js");
const PAPER_HTML: &str = include_str!("../../../../../botui/ui/suite/paper/paper.html");

#[test]
fn toolbar_color_input_is_localized_and_accessible() {
    let tag = TOOLBAR_HTML
        .split("<input")
        .filter_map(|part| part.split_once('>'))
        .find(|(attributes, _)| attributes.contains("id=\"text-color\""))
        .expect("text color input exists")
        .0;
    assert!(tag.contains("type=\"color\""), "uses the native colour control");
    assert!(tag.contains("data-i18n-title=\"paper-text-color\""), "localized title key");
    assert!(tag.contains("data-i18n-aria-label=\"paper-text-color\""), "localized accessible name key");
    assert!(tag.contains("aria-label=\"Text color\""), "English accessible-name fallback");
    assert!(tag.contains("aria-valuetext="), "selection value is exposed");
}

#[test]
fn paper_loads_color_binding_before_toolbar_ties_it_to_the_owner() {
    let color_script = PAPER_HTML.find("02a_paper_text_color.js")
        .expect("text color module is loaded");
    let toolbar_script = PAPER_HTML.find("02_paper_toolbar.js")
        .expect("toolbar module is loaded");
    assert!(color_script < toolbar_script, "text color helper is available before the toolbar boots");
    for needle in [
        "const scope = ownRoot || ownerRootFor(editor);",
        "const colorEditor =",
        "const colorControl = query(\"#text-color\");",
        "window.__gbPaperTextColor.bind(colorEditor, colorControl)",
    ] {
        assert!(TOOLBAR_JS.contains(needle), "toolbar missing {needle}");
    }
    assert!(!TOOLBAR_JS.contains("document.querySelectorAll(\"[data-cmd]\")"),
        "toolbar commands stay scoped to the owning app window");
}

#[test]
fn text_color_commits_through_format_path_and_preserves_selection() {
    for needle in [
        "textColor.addEventListener(\"change\", applyTextColor);",
        "window.gbFormat(\"styleWithCSS\", true);",
        "window.gbFormat(\"foreColor\", hex)",
        "function chooseCommitRange()",
        "function restoreRange(range)",
        "function rememberSelection()",
        "editor.addEventListener(\"blur\", rememberSelection);",
        "\"pointerdown\", \"mousedown\", \"touchstart\", \"focus\"",
        "editor.dispatchEvent(event)",
        "new window.Event(\"input\", { bubbles: true })",
    ] {
        assert!(COLOR_JS.contains(needle), "color binding missing {needle}");
    }
    assert!(!COLOR_JS.contains("textColor.addEventListener(\"input\""),
        "input preview events must not write content or history before commit");
    assert!(COLOR_JS.contains("if (!applied)"), "failed format command is reported");
}

#[test]
fn text_color_exposes_current_and_mixed_selection_state() {
    for needle in [
        "data-color-state",
        "aria-valuetext",
        "paper-text-color-mixed",
        "colors.length > 1",
        "setPickerState(\"\", true)",
        "document.addEventListener(\"selectionchange\"",
        "window.getComputedStyle",
    ] {
        assert!(COLOR_JS.contains(needle), "state exposure missing {needle}");
    }
}

#[test]
fn text_color_keys_exist_in_all_locale_catalogs() {
    for locale in ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"] {
        let (name, catalog): (&str, &str) = match locale {
            "en" => (locale, include_str!("../../../../../botlib/locales/en/ui-productivity.ftl")),
            "it" => (locale, include_str!("../../../../../botlib/locales/it/ui-productivity.ftl")),
            "ru" => (locale, include_str!("../../../../../botlib/locales/ru/ui-productivity.ftl")),
            "pt-BR" => (locale, include_str!("../../../../../botlib/locales/pt-BR/ui-productivity.ftl")),
            "es" => (locale, include_str!("../../../../../botlib/locales/es/ui-productivity.ftl")),
            "fr" => (locale, include_str!("../../../../../botlib/locales/fr/ui-productivity.ftl")),
            "de" => (locale, include_str!("../../../../../botlib/locales/de/ui-productivity.ftl")),
            "ja" => (locale, include_str!("../../../../../botlib/locales/ja/ui-productivity.ftl")),
            "ko" => (locale, include_str!("../../../../../botlib/locales/ko/ui-productivity.ftl")),
            "zh-CN" => (locale, include_str!("../../../../../botlib/locales/zh-CN/ui-productivity.ftl")),
            other => panic!("unexpected locale {other}"),
        };
        for key in ["paper-text-color", "paper-text-color-mixed"] {
            let prefix = format!("{key} = ");
            let line = catalog
                .lines()
                .find(|line| line.starts_with(&prefix))
                .unwrap_or_else(|| panic!("{name} missing {key}"));
            assert!(!line[prefix.len()..].trim().is_empty(), "{name} {key} is empty");
        }
    }
}

#[test]
fn one_commit_produces_one_format_call_and_cancel_is_a_no_op() {
    let commits = COLOR_JS.matches("textColor.addEventListener(\"change\", applyTextColor)").count();
    assert_eq!(commits, 1, "one change owner for the native picker");
    let format_calls = COLOR_JS.matches("window.gbFormat(\"foreColor\"").count();
    assert_eq!(format_calls, 1, "a commit calls foreColor exactly once");
    assert!(COLOR_JS.contains("if (!hex) {"), "invalid colour values are ignored");
    assert!(COLOR_JS.contains("if (!range || !restoreRange(range))"), "no write without a valid selection");
}
