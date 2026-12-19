use super::support::{regex, suite};
use std::collections::BTreeMap;

pub const LEGACY: &[&str] = &[
    "mail-command-bold",
    "mail-command-italic",
    "mail-command-underline",
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub label_key: String,
    pub fallback: String,
    pub tooltip_key: String,
    pub tooltip: String,
    pub shortcut: String,
}

#[derive(Clone, Debug)]
pub struct Shared {
    pub name: String,
    pub fallback: String,
    pub tooltip: String,
    pub shortcut: String,
    pub apps: Vec<String>,
}

pub struct Registry {
    pub entries: BTreeMap<String, Entry>,
    pub shared: Vec<Shared>,
}

fn object_block<'a>(source: &'a str, name: &str) -> &'a str {
    let marker = format!("var {name} = {{");
    let start = match source.find(&marker) {
        Some(at) => at + marker.len(),
        None => {
            assert!(false, "missing {name} block");
            return "";
        }
    };
    let end = match source[start..].find("\n  };") {
        Some(offset) => start + offset,
        None => {
            assert!(false, "unterminated {name} block");
            return "";
        }
    };
    &source[start..end]
}

fn string_field(body: &str, name: &str) -> String {
    let pattern = format!(r#"{name}\s*:\s*"([^"]*)""#);
    regex(&pattern)
        .captures(body)
        .and_then(|capture| capture.get(1))
        .map(|value| value.as_str().to_string())
        .unwrap_or_default()
}

fn apps_field(body: &str) -> Vec<String> {
    let pattern = r"apps:\s*\[([^\]]*)\]";
    regex(pattern)
        .captures(body)
        .and_then(|capture| capture.get(1))
        .map(|value| {
            regex(r#""([^"]+)""#)
                .captures_iter(value.as_str())
                .filter_map(|capture| capture.get(1).map(|item| item.as_str().to_string()))
                .collect()
        })
        .unwrap_or_default()
}

fn parse_entries(block: &str) -> Vec<(String, String)> {
    let pattern = r#"(?m)^\s*(?:"([^"]+)"|([A-Za-z0-9_-]+))\s*:\s*\{([^}]*)\}"#;
    regex(pattern)
        .captures_iter(block)
        .filter_map(|capture| {
            let key = capture
                .get(1)
                .or_else(|| capture.get(2))?
                .as_str()
                .to_string();
            let body = capture.get(3)?.as_str().to_string();
            Some((key, body))
        })
        .collect()
}

pub fn parse_registry() -> Registry {
    let source = suite("js/command-registry.js");
    let mut entries = BTreeMap::new();
    let mut shared = Vec::new();
    for (name, body) in parse_entries(object_block(&source, "SHARED")) {
        let fallback = string_field(&body, "fallback");
        let tooltip = string_field(&body, "tooltip");
        let shortcut = string_field(&body, "shortcut");
        let apps = apps_field(&body);
        let key = format!("command-{name}");
        for app in &apps {
            entries.insert(
                format!("{app}.{name}"),
                Entry {
                    label_key: key.clone(),
                    fallback: fallback.clone(),
                    tooltip_key: key.clone(),
                    tooltip: tooltip.clone(),
                    shortcut: shortcut.clone(),
                },
            );
        }
        shared.push(Shared {
            name,
            fallback,
            tooltip,
            shortcut,
            apps,
        });
    }
    for (name, body) in parse_entries(object_block(&source, "DOCS_ONLY")) {
        entries.insert(
            format!("docs.{name}"),
            Entry {
                label_key: string_field(&body, "labelKey"),
                fallback: string_field(&body, "fallback"),
                tooltip_key: string_field(&body, "tooltipKey"),
                tooltip: string_field(&body, "tooltip"),
                shortcut: string_field(&body, "shortcut"),
            },
        );
    }
    for (id, body) in parse_entries(object_block(&source, "MAIL_ONLY")) {
        entries.insert(
            id,
            Entry {
                label_key: string_field(&body, "labelKey"),
                fallback: string_field(&body, "fallback"),
                tooltip_key: string_field(&body, "tooltipKey"),
                tooltip: string_field(&body, "tooltip"),
                shortcut: string_field(&body, "shortcut"),
            },
        );
    }
    Registry { entries, shared }
}

fn strings(locale: &str) -> &'static [(&'static str, &'static str)] {
    match locale {
        "en" => &[
            ("command-bold", "Bold"),
            ("command-italic", "Italic"),
            ("docs-overflow-more", "More commands"),
            ("docs-command-page-break", "Insert page break"),
        ],
        "pt-BR" => &[
            ("command-bold", "Negrito"),
            ("command-italic", "Itálico"),
            ("docs-overflow-more", "Mais comandos"),
            ("docs-command-page-break", "Inserir quebra de página"),
        ],
        _ => &[],
    }
}

pub fn translate(locale: &str, key: &str, fallback: &str) -> String {
    for (name, value) in strings(locale) {
        if *name == key {
            return (*value).to_string();
        }
    }
    fallback.to_string()
}

pub fn shortcut_text(shortcut: &str) -> String {
    shortcut
        .split_whitespace()
        .filter(|item| !item.is_empty())
        .map(|combo| combo.replace("Control", "Ctrl").replace("Meta", "Cmd"))
        .collect::<Vec<_>>()
        .join(" / ")
}

fn command_title(entry: &Entry, locale: &str) -> String {
    let title = translate(locale, &entry.tooltip_key, &entry.tooltip);
    let keys = shortcut_text(&entry.shortcut);
    if keys.is_empty() {
        title
    } else {
        format!("{title} ({keys})")
    }
}

pub fn decorate(attrs: &mut BTreeMap<String, String>, entry: &Entry, locale: &str) {
    attrs.insert("data-i18n-title".to_string(), entry.tooltip_key.clone());
    attrs.insert(
        "data-i18n-aria-label".to_string(),
        entry.label_key.clone(),
    );
    if !entry.shortcut.is_empty() {
        attrs.insert("aria-keyshortcuts".to_string(), entry.shortcut.clone());
    }
    let label = translate(locale, &entry.label_key, &entry.fallback);
    attrs.insert("aria-label".to_string(), label);
    attrs.insert("title".to_string(), command_title(entry, locale));
}

pub fn element(attrs: &[(&str, &str)]) -> BTreeMap<String, String> {
    attrs
        .iter()
        .map(|(name, value)| (name.to_string(), value.to_string()))
        .collect()
}

pub fn attrs_of(tag: &str) -> BTreeMap<String, String> {
    let pattern = r#"([a-z0-9-]+)="([^"]*)""#;
    regex(pattern)
        .captures_iter(tag)
        .filter_map(|capture| {
            Some((
                capture.get(1)?.as_str().to_string(),
                capture.get(2)?.as_str().to_string(),
            ))
        })
        .collect()
}

pub fn command_tags(text: &str) -> Vec<BTreeMap<String, String>> {
    regex(r"(?is)<button\b[^>]*>")
        .find_iter(text)
        .map(|found| attrs_of(found.as_str()))
        .filter(|attrs| attrs.contains_key("data-gb-command"))
        .collect()
}

pub fn attr_of(attrs: &BTreeMap<String, String>, name: &str) -> String {
    attrs
        .get(name)
        .map(|value| value.split_whitespace().collect::<Vec<_>>().join(" "))
        .unwrap_or_default()
}
