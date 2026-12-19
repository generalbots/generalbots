//! Offline regression contracts for Mail toolbar accessible names and state
//! synchronization (#4501).
//!
//! These checks read the shipped markup, controller, i18n element translator
//! and locale catalogs without starting a server or a browser.

use std::fs;
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("repository root")
}

fn read(path: &str) -> String {
    fs::read_to_string(root().join(path)).expect("Mail source file")
}

fn attr(tag: &str, name: &str) -> Option<String> {
    let prefix = format!("{name}=\"");
    let start = tag.match_indices(&prefix)
        .find(|(index, _)| tag[..*index].ends_with(char::is_whitespace))?.0 + prefix.len();
    let rest = &tag[start..];
    let end = rest.find('"')?;
    Some(rest[..end].to_string())
}

fn button_tag<'a>(source: &'a str, marker: &str) -> &'a str {
    let marker_at = source
        .find(marker)
        .unwrap_or_else(|| panic!("missing button marker: {marker}"));
    let open = source[..marker_at]
        .rfind("<button")
        .unwrap_or_else(|| panic!("marker is not inside a button: {marker}"));
    let close = source[marker_at..]
        .find("</button>")
        .map(|offset| marker_at + offset + "</button>".len())
        .expect("button closes");
    &source[open..close]
}

fn function_body<'a>(source: &'a str, header: &str) -> &'a str {
    let start = source
        .find(header)
        .unwrap_or_else(|| panic!("missing function: {header}"));
    let rest = &source[start..];
    let end = rest.find("\n  }\n").map(|offset| offset + 4).unwrap_or(rest.len());
    &rest[..end]
}

fn catalog_value(ftl: &str, key: &str) -> Option<String> {
    let prefix = format!("{key} = ");
    ftl.lines().find_map(|line| {
        line.strip_prefix(&prefix)
            .map(|value| value.trim().to_string())
    })
}

#[test]
fn toolbar_controls_have_static_accessible_names_before_catalogs_load() {
    let layout = read("botui/ui/suite/mail/mail-layout.js");
    let english = read("botlib/locales/en/email.ftl");

    let controls = [
        ("id=\"mail-density-toggle\"", "mail-density-toggle"),
        ("id=\"mail-reader-toggle\"", "mail-reading-pane-hide"),
        ("onclick=\"refreshMailList()\"", "mail-refresh"),
        (
            "id=\"mail-shortcuts-button\"",
            "mail-shortcuts-title",
        ),
    ];

    for (marker, key) in controls {
        let tag = button_tag(&layout, marker);
        let fallback = catalog_value(&english, key)
            .unwrap_or_else(|| panic!("missing English catalog key {key}"));
        assert_eq!(
            attr(tag, "data-i18n-aria-label").as_deref(),
            Some(key),
            "{marker} keeps its localized accessible label key"
        );
        assert_eq!(
            attr(tag, "aria-label").as_deref(),
            Some(fallback.as_str()),
            "{marker} names itself without waiting for the catalog"
        );
        assert!(
            !fallback.is_empty() && !fallback.chars().all(|ch| !ch.is_alphanumeric()),
            "{fallback} is a meaningful accessible name"
        );
    }

    let density = button_tag(&layout, "id=\"mail-density-toggle\"");
    assert_eq!(
        attr(density, "aria-pressed").as_deref(),
        Some("false"),
        "density exposes its pressed state"
    );
    assert!(
        !density.contains("aria-expanded"),
        "density must not advertise an unrelated expandable region"
    );

    let reader = button_tag(&layout, "id=\"mail-reader-toggle\"");
    assert_eq!(
        attr(reader, "aria-expanded").as_deref(),
        Some("true"),
        "reading pane starts expanded"
    );
    assert_eq!(
        attr(reader, "aria-controls").as_deref(),
        Some("mail-content"),
        "reading pane toggle controls the message pane"
    );
    assert!(
        layout.contains("id=\"mail-content\""),
        "the reading pane target exists"
    );

    let i18n = read("botui/ui/suite/js/i18n-elements.js");
    let aria_start = i18n
        .find("const ariaLabelKey")
        .expect("aria label translation block");
    let aria_end = i18n[aria_start..]
        .find("const labelKey")
        .map(|offset| aria_start + offset)
        .expect("aria label block ends");
    let aria_block = &i18n[aria_start..aria_end];
    assert!(
        aria_block.contains("if (value !== ariaLabelKey) element.setAttribute(\"aria-label\", value);"),
        "a failed catalog must leave the static accessible name intact"
    );
}

#[test]
fn toggles_keep_accessible_labels_synchronized_with_actions() {
    let ui = read("botui/ui/suite/mail/modules/12_mail_ui.js");

    let density = function_body(&ui, "function applyDensity(mode)");
    assert!(
        density.contains(
            "toggle.setAttribute(\"aria-pressed\", compact ? \"true\" : \"false\");"
        ),
        "density pressed state follows compact mode"
    );
    assert!(
        density.contains(
            "toggle.setAttribute(\"data-i18n-aria-label\", \"mail-density-toggle\");"
        ),
        "density keeps the consistent toggle name key"
    );
    assert!(
        density.contains(
            "toggle.setAttribute(\"aria-label\", t(\"mail-density-toggle\", \"Compact view\"));"
        ),
        "density applies the accessible label immediately with an English fallback"
    );
    assert!(
        !density.contains("aria-expanded"),
        "density never exposes an expandable state"
    );
    assert!(
        density.contains("data-i18n-title")
            && density.contains("\"mail-density-compact\"")
            && density.contains("\"mail-density-comfortable\""),
        "density tooltip still names the next density action"
    );

    let reader = function_body(&ui, "function applyReader(visible)");
    assert!(
        reader.contains(
            "var actionKey = visible ? \"mail-reading-pane-hide\" : \"mail-reading-pane-show\";"
        ),
        "reader action key follows the pane state"
    );
    assert!(
        reader.contains("toggle.setAttribute(\"data-i18n-title\", actionKey);"),
        "reader title key follows the pane state"
    );
    assert!(
        reader.contains("toggle.setAttribute(\"data-i18n-aria-label\", actionKey);"),
        "reader accessible label key follows the pane state"
    );
    assert!(
        reader.contains("toggle.setAttribute(\"aria-label\", actionLabel);"),
        "reader accessible label updates immediately with a fallback"
    );
    assert!(
        reader.contains("toggle.setAttribute(\"aria-expanded\", visible ? \"true\" : \"false\");"),
        "reader expanded state follows the pane state"
    );
}

#[test]
fn locale_catalogs_cover_all_toolbar_accessible_label_keys() {
    let keys = [
        "mail-density-comfortable",
        "mail-density-compact",
        "mail-density-toggle",
        "mail-reading-pane-hide",
        "mail-reading-pane-show",
        "mail-refresh",
        "mail-shortcuts-title",
    ];
    for locale in [
        "en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN",
    ] {
        let catalog = read(&format!("botlib/locales/{locale}/email.ftl"));
        for key in keys {
            let value = catalog_value(&catalog, key)
                .unwrap_or_else(|| panic!("missing {locale} translation for {key}"));
            assert!(!value.is_empty(), "empty {locale} translation for {key}");
        }
    }
}

#[test]
fn restoring_toolbar_preferences_keeps_storage_prefix_out_of_mailbox_id() {
    let ui = read("botui/ui/suite/mail/modules/12_mail_ui.js");
    assert!(ui.contains("state.account = select.value;"));
    assert!(ui.contains("window.localStorage.getItem(accountKey())"));
    assert!(ui.contains("window.localStorage.setItem(accountKey(),"));
    assert!(!ui.contains("state.account = accountKey()"),
        "restoring preferences must not prefix the next preference write or mailbox request");
}
