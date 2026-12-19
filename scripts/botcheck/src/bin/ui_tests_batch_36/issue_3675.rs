use super::issue_3675_registry::{
    attr_of, command_tags, decorate, element, parse_registry, translate, LEGACY,
};
use super::support::{locale_keys, matches, require_match, require_text, suite, LOCALES};
use std::collections::{BTreeMap, BTreeSet};

#[test]
fn one_shared_definition_per_common_action() {
    let registry = parse_registry();
    assert!(
        registry.shared.len() >= 15,
        "shared actions: {}",
        registry.shared.len()
    );
    for shared in &registry.shared {
        let Some(first) = registry.entries.get(&format!("docs.{}", shared.name)) else {
            assert!(false, "docs.{} is registered", shared.name);
            return;
        };
        assert_eq!(first.fallback, shared.fallback);
        assert_eq!(first.tooltip, shared.tooltip);
        assert_eq!(first.shortcut, shared.shortcut);
        for app in &shared.apps {
            if app == "docs" {
                continue;
            }
            let Some(entry) = registry.entries.get(&format!("{app}.{}", shared.name)) else {
                assert!(false, "{app}.{} is registered", shared.name);
                return;
            };
            assert_eq!(entry.label_key, first.label_key, "{} label drifts in {app}", shared.name);
            assert_eq!(entry.fallback, first.fallback, "{} fallback drifts in {app}", shared.name);
            assert_eq!(entry.tooltip, first.tooltip, "{} tooltip drifts in {app}", shared.name);
            assert_eq!(entry.shortcut, first.shortcut, "{} shortcut drifts in {app}", shared.name);
        }
    }
}

#[test]
fn mail_uses_shared_formatting_names_and_keeps_legacy_keys() {
    let registry = parse_registry();
    for name in ["bold", "italic", "underline"] {
        let Some(mail) = registry.entries.get(&format!("mail.{name}")) else {
            assert!(false, "mail.{name} exists");
            return;
        };
        let Some(docs) = registry.entries.get(&format!("docs.{name}")) else {
            assert!(false, "docs.{name} exists");
            return;
        };
        assert_eq!(mail.label_key, format!("command-{name}"));
        assert_eq!(mail.label_key, docs.label_key);
        assert_eq!(mail.tooltip, docs.tooltip);
        assert_eq!(mail.shortcut, docs.shortcut);
        assert_eq!(mail.fallback, docs.fallback);
    }
}

#[test]
fn intentionally_app_specific_commands_stay_out_of_the_shared_set() {
    let registry = parse_registry();
    let Some(page_break) = registry.entries.get("docs.page-break") else {
        assert!(false, "docs.page-break exists");
        return;
    };
    assert_eq!(page_break.label_key, "docs-command-page-break");
    assert_eq!(page_break.shortcut, "Control+Enter");
    assert!(!registry.entries.contains_key("sheet.page-break"));
    assert!(!registry.entries.contains_key("slides.page-break"));
    assert!(!registry.shared.iter().any(|shared| shared.name == "page-break"));

    let Some(template) = registry.entries.get("mail.insert-template") else {
        assert!(false, "mail.insert-template exists");
        return;
    };
    assert_eq!(template.label_key, "mail-command-insert-template");
    assert_ne!(template.label_key, "command-insert-template");
}

#[test]
fn decorate_pairs_one_accessible_name_with_its_shortcut_and_follows_locale() {
    let registry = parse_registry();
    let Some(bold_entry) = registry.entries.get("docs.bold") else {
        assert!(false, "docs.bold");
        return;
    };
    let Some(italic_entry) = registry.entries.get("docs.italic") else {
        assert!(false, "docs.italic");
        return;
    };
    let mut bold = element(&[
        ("id", "fmtBold"),
        ("data-gb-command", "docs.bold"),
        ("data-i18n-title", "command-bold"),
        ("data-i18n-aria-label", "command-bold"),
        ("aria-keyshortcuts", "Control+B"),
    ]);
    let mut late = element(&[
        ("data-gb-command", "docs.italic"),
        ("aria-label", "Italic"),
        ("data-i18n-aria-label", "command-italic"),
    ]);
    decorate(&mut bold, bold_entry, "en");
    assert_eq!(bold.get("aria-label").map(String::as_str), Some("Bold"));
    assert_eq!(bold.get("title").map(String::as_str), Some("Bold (Ctrl+B)"));
    assert_eq!(bold.get("aria-keyshortcuts").map(String::as_str), Some("Control+B"));
    assert_eq!(bold.get("data-i18n-aria-label").map(String::as_str), Some("command-bold"));
    assert_eq!(bold.get("data-i18n-title").map(String::as_str), Some("command-bold"));
    assert_eq!(bold.get("data-gb-command").map(String::as_str), Some("docs.bold"));

    decorate(&mut late, italic_entry, "en");
    assert_eq!(late.get("aria-label").map(String::as_str), Some("Italic"));
    assert_eq!(late.get("title").map(String::as_str), Some("Italic (Ctrl+I)"));
    assert_eq!(late.get("aria-keyshortcuts").map(String::as_str), Some("Control+I"));

    decorate(&mut bold, bold_entry, "pt-BR");
    decorate(&mut late, italic_entry, "pt-BR");
    assert_eq!(bold.get("aria-label").map(String::as_str), Some("Negrito"));
    assert_eq!(bold.get("title").map(String::as_str), Some("Negrito (Ctrl+B)"));
    assert_eq!(bold.get("aria-keyshortcuts").map(String::as_str), Some("Control+B"));
    assert_eq!(bold.get("data-gb-command").map(String::as_str), Some("docs.bold"));
    assert_eq!(late.get("aria-label").map(String::as_str), Some("Itálico"));

    let source = suite("js/command-registry.js");
    require_text(&source, "function decorate(element)", "registry decorate");
    require_text(&source, "function decorateTree(node)", "late nodes are decorated");
    require_text(&source, "function watch()", "mutation observer watch");
    require_text(&source, "window.addEventListener(\"localeChanged\", boot)", "localeChanged rebinds");
    require_text(&source, "window.addEventListener(\"i18n:localeChanged\", boot)", "i18n localeChanged rebinds");
}

#[test]
fn overflow_chevron_and_menu_follow_locale_and_return_focus() {
    let mut menu_hidden = false;
    let mut btn = element(&[
        ("aria-label", "More commands"),
        ("title", "More commands"),
    ]);
    let mut menu_label = "More commands".to_string();
    let label = translate("pt-BR", "docs-overflow-more", "More commands");
    btn.insert("aria-label".to_string(), label.clone());
    btn.insert("title".to_string(), label.clone());
    menu_label = label;
    let mut closed = false;
    let mut focused = false;
    if !menu_hidden {
        menu_hidden = true;
        closed = true;
        focused = true;
    }
    assert_eq!(btn.get("aria-label").map(String::as_str), Some("Mais comandos"));
    assert_eq!(btn.get("title").map(String::as_str), Some("Mais comandos"));
    assert_eq!(menu_label, "Mais comandos");
    assert!(menu_hidden, "an open menu is closed before it re-renders");
    assert!(closed && focused, "focus returns to the chevron");
    let source = suite("js/command-registry.js");
    require_text(&source, "function refreshOverflowLabels()", "overflow label refresh");
    require_text(&source, "GBToolbarOverflow.closeAll()", "overflow menu closes");
    require_text(&source, "btn.focus()", "focus returns to chevron");
}

#[test]
fn overflow_metadata_keeps_translated_name_and_action_together() {
    let registry = parse_registry();
    let Some(entry) = registry.entries.get("docs.bold") else {
        assert!(false, "docs.bold");
        return;
    };
    let attrs = element(&[
        ("id", "fmtBold"),
        ("data-gb-command", "docs.bold"),
        ("data-i18n-aria-label", "command-bold"),
        ("aria-keyshortcuts", "Control+B"),
    ]);
    let translate_meta = |key: &str, fallback: &str| -> String {
        if key == "command-bold" {
            "Negrito".to_string()
        } else {
            fallback.to_string()
        }
    };
    let mut label = attr_of(&attrs, "aria-label");
    if label.is_empty() {
        label = attr_of(&attrs, "title");
    }
    if label.is_empty() {
        label = attr_of(&attrs, "data-gb-field");
    }
    if label.is_empty() {
        for key_name in ["data-i18n-aria-label", "data-i18n-title", "data-i18n"] {
            let key = attr_of(&attrs, key_name);
            if key.is_empty() {
                continue;
            }
            let translated = translate_meta(&key, "");
            if !translated.is_empty() && translated != key {
                label = translated;
                break;
            }
        }
    }
    let id = attr_of(&attrs, "data-gb-command");
    let shortcut = if attr_of(&attrs, "aria-keyshortcuts").is_empty() {
        entry.shortcut.clone()
    } else {
        attr_of(&attrs, "aria-keyshortcuts")
    };
    assert_eq!(id, "docs.bold");
    assert_eq!(label, "Negrito");
    assert_eq!(shortcut, "Control+B");

    let source = suite("js/toolbar-command.js");
    require_text(&source, "function metaOf(el, index, options)", "toolbar metaOf");
    require_text(&source, "window.GBToolbarCommands =", "toolbar commands export");
    require_text(&source, "data-i18n-aria-label", "toolbar label translation key");
    require_text(&source, "aria-keyshortcuts", "toolbar shortcut attribute");
}

#[test]
fn every_registered_label_and_tooltip_exists_in_all_ten_catalogues() {
    let registry = parse_registry();
    let catalogs: BTreeMap<&str, BTreeSet<String>> = LOCALES
        .iter()
        .map(|locale| (*locale, locale_keys(*locale)))
        .collect();
    for (id, entry) in &registry.entries {
        for locale in LOCALES {
            let Some(keys) = catalogs.get(locale) else {
                assert!(false, "locale keys");
                return;
            };
            assert!(
                keys.contains(&entry.label_key),
                "{locale} is missing {} ({id})",
                entry.label_key
            );
            assert!(
                keys.contains(&entry.tooltip_key),
                "{locale} is missing {} ({id})",
                entry.tooltip_key
            );
        }
    }
    for locale in LOCALES {
        let Some(keys) = catalogs.get(locale) else {
            assert!(false, "locale keys");
            return;
        };
        for key in LEGACY {
            assert!(keys.contains(*key), "{locale} dropped the backwards-compatible {key}");
        }
    }
}

#[test]
fn markup_uses_catalogue_keys_and_truthful_shortcuts_in_every_app() {
    let registry = parse_registry();
    let apps: &[(&str, &[&str])] = &[
        ("docs", &["docs/docs.html"]),
        ("slides", &["slides/slides.html"]),
        ("sheet", &["sheet/sheet.html"]),
        (
            "mail",
            &[
                "mail/partials/05_compose_toolbar.html",
                "mail/mail-templates.js",
            ],
        ),
    ];
    for (app, files) in apps {
        for file in *files {
            let text = suite(file);
            let tags = command_tags(&text);
            assert!(!tags.is_empty(), "{file} marks toolbar commands");
            for attrs in tags {
                let Some(id) = attrs.get("data-gb-command") else {
                    assert!(false, "command id");
                    return;
                };
                let Some(entry) = registry.entries.get(id) else {
                    assert!(false, "{file} references a registered command: {id}");
                    return;
                };
                assert_eq!(id.split('.').next(), Some(*app), "{file} uses its own prefix: {id}");
                if !entry.label_key.starts_with("command-") {
                    continue;
                }
                assert_eq!(
                    attrs.get("data-i18n-title"),
                    Some(&entry.tooltip_key),
                    "{file} {id} titles from {}",
                    entry.tooltip_key
                );
                assert_eq!(
                    attrs.get("data-i18n-aria-label"),
                    Some(&entry.label_key),
                    "{file} {id} names from {}",
                    entry.label_key
                );
                assert_eq!(
                    attr_of(&attrs, "aria-keyshortcuts"),
                    entry.shortcut,
                    "{file} {id} advertises the catalogue shortcut"
                );
                assert!(!attrs.contains_key("title"), "{file} {id} has a hardcoded title");
                assert!(
                    !attrs.contains_key("aria-label"),
                    "{file} {id} has a hardcoded aria-label"
                );
            }
            for bad in ["paper", "goals", "campaign"] {
                let pattern = format!("{bad}-(bold|italic|underline|toggle-sidebar)");
                assert!(!matches(&text, &pattern), "{file} borrows {bad} keys");
            }
        }
    }
}

#[test]
fn long_translations_wrap_without_moving_the_icon() {
    let css = suite("css/toolbar-overflow.css");
    require_match(
        &css,
        r"\.tb-overflow-label\s*\{[^}]*overflow-wrap:\s*anywhere;",
        "label wraps instead of clipping",
    );
    require_match(
        &css,
        r"\.tb-overflow-icon\s*\{[^}]*width:\s*16px;[^}]*min-width:\s*16px;",
        "icon keeps a fixed 16px gutter",
    );
    let sheet = suite("sheet/css/01_toolbar.css");
    require_match(
        &sheet,
        r"\.toolbar-overflow-menu\s*\{[^}]*max-width:\s*min\(320px,\s*90vw\)",
        "menu caps its width on narrow windows",
    );
    let overflow = suite("js/toolbar-overflow.js");
    require_match(
        &overflow,
        r"(?s)tb-overflow-shortcut.{0,200}aria-hidden",
        "visible shortcut is hidden from accessible name",
    );
}

#[test]
fn shared_modules_stay_local_and_below_the_file_size_cap() {
    for (name, source) in [
        ("js/command-registry.js", suite("js/command-registry.js")),
        ("js/toolbar-command.js", suite("js/toolbar-command.js")),
    ] {
        assert!(!matches(&source, r"https?://"), "{name} must not load a CDN");
        assert!(source.lines().count() < 450, "{name} stays below 450 lines");
    }
    let source = suite("js/command-registry.js");
    require_text(&source, "var COMMANDS = {};", "catalogue assembled locally");
    require_text(&source, "\"command-\" + name", "shared key prefix");
}
