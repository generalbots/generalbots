use super::support::{catalog, first_capture, matches, suite, LOCALES};
use regex::Regex;
use std::collections::BTreeMap;

const HEADER_KEYS: [&str; 6] = [
    "minutes-action-schedule",
    "minutes-action-new",
    "minutes-action-attendance",
    "minutes-action-create-document",
    "minutes-action-signature",
    "action-refresh",
];

const HANDLERS: [&str; 6] = [
    "openMinModal('min-meeting-modal')",
    "openMinModal('min-action-modal')",
    "openMinModal('min-attendance-modal')",
    "openMinModal('min-doc-modal')",
    "openMinModal('min-sign-modal')",
    "/suite/minutes/fragments/upcoming",
];

fn value_of(source: &str, key: &str) -> String {
    let pattern = format!(r"(?m)^{key}\s*=\s*(.*)$");
    match first_capture(source, &pattern, 1) {
        Some(value) => value.trim().to_string(),
        None => String::new(),
    }
}

fn count_of(source: &str, key: &str) -> usize {
    let pattern = format!(r"(?m)^{key}\s*=");
    match Regex::new(&pattern) {
        Ok(re) => re.find_iter(source).count(),
        Err(_) => 0,
    }
}

fn block(css: &str, selector: &str) -> String {
    let pattern = format!(r"{}\s*\{{", regex::escape(selector));
    let re = match Regex::new(&pattern) {
        Ok(value) => value,
        Err(_) => return String::new(),
    };
    let matched = match re.find(css) {
        Some(value) => value,
        None => return String::new(),
    };
    let start = matched.start();
    match css[start..].find('}') {
        Some(offset) => css[start..=start + offset].to_string(),
        None => String::new(),
    }
}

fn glyphs(text: &str) -> usize {
    text.chars()
        .map(|ch| {
            let code = ch as u32;
            let cjk = (0x3040..=0x30ff).contains(&code)
                || (0x3400..=0x4dbf).contains(&code)
                || (0x4e00..=0x9fff).contains(&code)
                || (0xac00..=0xd7af).contains(&code);
            if cjk {
                12
            } else {
                7
            }
        })
        .sum()
}

fn wrap(rows: &[usize], available: usize) -> usize {
    let mut used = 0usize;
    let mut lines = 1usize;
    for (index, width) in rows.iter().enumerate() {
        if index == 0 {
            used = *width;
            continue;
        }
        if used + 8 + *width > available {
            lines += 1;
            used = *width;
            continue;
        }
        used += 8 + *width;
    }
    lines
}

#[test]
fn minutes_header_markup_catalogs_css_and_label_widths() {
    let html = suite("minutes/minutes.html");
    let css = suite("minutes/minutes.css");
    let header_start = match html.find(r#"<header class="min-header">"#) {
        Some(value) => value,
        None => 0,
    };
    let header_end = match html.find("</header>") {
        Some(value) => value + 9,
        None => 0,
    };
    let header = if header_end > header_start {
        &html[header_start..header_end]
    } else {
        ""
    };
    let button_re = match Regex::new(r"<button\b[^>]*>") {
        Ok(value) => value,
        Err(_) => return,
    };
    let buttons: Vec<String> = button_re
        .find_iter(header)
        .map(|item| item.as_str().to_string())
        .collect();
    assert!(!header.is_empty(), "minutes.html keeps the .min-header element");
    assert_eq!(buttons.len(), 6, "the header keeps exactly six tasks");
    for (index, marker) in HANDLERS.iter().enumerate() {
        let matches_marker = match buttons.get(index) {
            Some(tag) => tag.contains(marker),
            None => false,
        };
        assert!(matches_marker, "header task {} keeps {marker}", index + 1);
    }
    assert!(
        matches(header, r#"hx-target="#min-content""#)
            && matches(header, r#"hx-swap="innerHTML""#),
        "Refresh keeps its target and swap"
    );
    let first_button = match buttons.first() {
        Some(value) => value.as_str(),
        None => "",
    };
    assert!(
        matches(first_button, r#"class="[^"]*min-btn-primary"#),
        "the most frequent action stays the visible primary"
    );
    assert!(
        matches(header, r#"data-i18n="minutes-title""#),
        "the heading stays localised"
    );
    assert!(
        !matches(header, r#"style="[^"]*(inline-size|width)"#),
        "the header carries no fixed pixel width"
    );

    let pt_labels = r#">(?:Agendar|Nova Ação|Presença|Ata|Atualizar)<"#;
    for (index, tag) in buttons.iter().enumerate() {
        assert!(matches(tag, r#"type="button""#), "header task {} cannot submit a form", index + 1);
        let key = first_capture(tag, r#"data-i18n="([a-z0-9-]+)""#, 1);
        let key_ok = match &key {
            Some(value) => !value.is_empty(),
            None => false,
        };
        assert!(key_ok, "header task {} carries data-i18n", index + 1);
        let in_header_keys = match &key {
            Some(value) => HEADER_KEYS.contains(&value.as_str()),
            None => false,
        };
        assert!(
            in_header_keys,
            "header task {} uses a header key",
            index + 1
        );
        assert!(
            !matches(tag, pt_labels),
            "header task {} no longer ships a hardcoded PT label",
            index + 1
        );
    }

    let mut catalogs: BTreeMap<&str, String> = BTreeMap::new();
    for locale in LOCALES {
        catalogs.insert(locale, catalog(locale));
    }
    for locale in LOCALES {
        let source = match catalogs.get(locale) {
            Some(value) => value.as_str(),
            None => "",
        };
        for key in HEADER_KEYS {
            assert_eq!(count_of(source, key), 1, "{locale} defines {key} exactly once");
            assert!(!value_of(source, key).is_empty(), "{locale} translates {key}");
        }
    }
    let en = match catalogs.get("en") {
        Some(value) => value.as_str(),
        None => "",
    };
    let pt = match catalogs.get("pt-BR") {
        Some(value) => value.as_str(),
        None => "",
    };
    let fr = match catalogs.get("fr") {
        Some(value) => value.as_str(),
        None => "",
    };
    for key in HEADER_KEYS {
        assert_ne!(value_of(en, key), key, "en translates {key} instead of echoing it");
    }
    assert_eq!(
        value_of(pt, "minutes-action-schedule"),
        "Agendar reunião",
        "pt-BR keeps the tracked Agendar reunião label"
    );
    assert_eq!(
        value_of(pt, "minutes-action-attendance"),
        "Registrar presença",
        "pt-BR keeps a long attendance label for the wrap"
    );
    assert_eq!(
        value_of(fr, "minutes-action-attendance"),
        "Enregistrer les présences",
        "fr keeps the longest shipped header label"
    );

    let root = block(&css, ".min-container");
    assert!(matches(&root, r"min-inline-size:\s*0"), ".min-container can shrink below its content");
    assert!(
        matches(
            &root,
            r"(container-type:\s*inline-size|container:\s*min-app\s*\/\s*inline-size)"
        ),
        ".min-container is a size query container named min-app"
    );
    let header_rule = block(&css, ".min-header");
    assert!(matches(&header_rule, r"display:\s*flex"), ".min-header is a flex row");
    assert!(matches(&header_rule, r"flex-wrap:\s*wrap"), ".min-header wraps instead of overflowing");
    assert!(matches(&header_rule, r"min-inline-size:\s*0"), ".min-header may shrink");
    assert!(matches(&header_rule, r"gap:\s*var\(--id-space-"), "the header spaces with the design tokens");
    let title_rule = block(&css, ".min-header h1");
    assert!(
        matches(&title_rule, r"min-inline-size:\s*0")
            && matches(&title_rule, r"overflow-wrap:\s*anywhere"),
        "a long heading cannot push the actions out"
    );
    let actions_rule = block(&css, ".min-header-actions");
    assert!(matches(&actions_rule, r"flex-wrap:\s*wrap"), ".min-header-actions wraps the six buttons");
    assert!(
        matches(&actions_rule, r"min-inline-size:\s*0")
            && matches(&actions_rule, r"max-inline-size:\s*100%"),
        ".min-header-actions stays inside the header"
    );
    let button_rule = block(&css, ".min-header-actions .min-btn");
    assert!(matches(&button_rule, r"min-block-size:\s*44px"), "header buttons keep a 44px touch target");
    assert!(matches(&button_rule, r"min-inline-size:\s*44px"), "header buttons keep a 44px minimum width");
    assert!(
        matches(&button_rule, r"white-space:\s*normal")
            && matches(&button_rule, r"overflow-wrap:\s*anywhere"),
        "a translated header button may wrap its own label"
    );
    assert!(matches(&button_rule, r"max-inline-size:\s*100%"), "a header button never exceeds the pane");
    assert!(!matches(&css, r"white-space:\s*nowrap"), "no header label is forced onto one line");
    let focus_rule = block(&css, ".min-header-actions .min-btn:focus-visible");
    assert!(
        matches(&focus_rule, r"box-shadow:\s*var\(--id-focus\)"),
        "header buttons show the design-system focus ring"
    );
    let narrow_pattern = r"@container\s+min-app\s*\(max-width:\s*(\d+)px\)\s*\{([\s\S]*?)\n\}";
    let narrow_re = match Regex::new(narrow_pattern) {
        Ok(value) => value,
        Err(_) => return,
    };
    let narrow = narrow_re.captures(&css);
    assert!(narrow.is_some(), "a min-app container query owns the narrow header");
    if let Some(captures) = narrow {
        let limit_text = captures.get(1).map(|item| item.as_str()).unwrap_or("0");
        let limit = match limit_text.parse::<u32>() {
            Ok(value) => value,
            Err(_) => 0,
        };
        let body = captures.get(2).map(|item| item.as_str()).unwrap_or("");
        assert!(
            (550..=880).contains(&limit),
            "the narrow query covers a 550px app window"
        );
        assert!(
            matches(body, r"\.min-header-actions\s*\{[^}]*flex-basis:\s*100%"),
            "the narrow header gives the six actions their own row"
        );
        assert!(
            matches(body, r"\.min-header\s*\{[^}]*padding-inline:"),
            "the narrow header tightens its padding"
        );
    }
    let content_rule = block(&css, ".min-content");
    assert!(matches(&content_rule, r"overflow(-y)?:\s*auto"), "the meeting content keeps its own scroll");
    assert!(matches(&content_rule, r"min-block-size:"), "the content keeps a height when the header wraps");

    let phone = 390usize - 32;
    let window = 550usize - 32;
    let desktop = 1220usize - 48;
    let mut widest_width = 0usize;
    let mut widest_value = String::new();
    for locale in LOCALES {
        let source = match catalogs.get(locale) {
            Some(value) => value.as_str(),
            None => "",
        };
        let labels: Vec<(String, usize)> = HEADER_KEYS
            .iter()
            .map(|key| {
                let value = value_of(source, key);
                let width = glyphs(&value) + 34;
                (value, width)
            })
            .collect();
        for (value, _) in &labels {
            for word in value.split_whitespace() {
                let width = glyphs(word) + 34;
                if width > widest_width {
                    widest_width = width;
                    widest_value = word.to_string();
                }
                assert!(
                    width <= phone,
                    "{locale} / {word} fits a 390px phone: {width}px"
                );
            }
        }
        if locale == "en" || locale == "pt-BR" {
            let widths: Vec<usize> = labels.iter().map(|(_, width)| *width).collect();
            assert!(wrap(&widths, phone) <= 3, "{locale} six tasks fit a 390px phone in at most three rows");
            assert!(wrap(&widths, window) <= 2, "{locale} six tasks fit a 550px window in at most two rows");
            let total: usize = widths.iter().map(|width| width + 8).sum();
            assert!(total <= desktop, "{locale} six tasks stay on one row at 1220px");
        }
    }
    assert!(widest_width > 0, "the widest translated header label was measured");
    let _ = widest_value;

    for file in [
        "minutes/minutes.html",
        "minutes/minutes.css",
        "minutes/minutes.js",
        "minutes/minutes-inline.js",
        "tests/issue_4072_minutes_header_offline.js",
    ] {
        let source = suite(file);
        let lines = source.split('\n').count();
        assert!(lines < 450, "{file} stays under 450 lines ({lines})");
    }
}
