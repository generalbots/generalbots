//! Pure template preview module (#3480), reimplemented from
//! `templates-editor-preview.js`.

use regex::Regex;

pub struct RenderResult {
    pub html: String,
    pub missing: Vec<String>,
}

pub fn sample(name: &str) -> Option<String> {
    match name {
        "contact.name" => Some("John Doe".to_string()),
        "contact.email" => Some("john@example.com".to_string()),
        "company" => Some("Acme Corp".to_string()),
        "bot.name" => Some("Support Bot".to_string()),
        "user.name" => Some("Admin User".to_string()),
        "date" => Some("2026-12-16".to_string()),
        _ => None,
    }
}

pub fn escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

pub fn tokens(text: Option<&str>) -> Vec<String> {
    let source = text.unwrap_or("");
    let pattern = Regex::new(r"\{\{\s*([\w.]+)\s*\}\}").expect("valid token regex");
    let mut names: Vec<String> = Vec::new();
    for captures in pattern.captures_iter(source) {
        if let Some(name) = captures.get(1) {
            let value = name.as_str().to_string();
            if !names.iter().any(|existing| existing == &value) {
                names.push(value);
            }
        }
    }
    names
}

pub fn render(text: &str, known_variables: Option<&[&str]>) -> RenderResult {
    let catalog = known_variables;
    let escaped = escape(text);
    let pattern = Regex::new(r"\{\{\s*([\w.]+)\s*\}\}").expect("valid token regex");
    let mut missing: Vec<String> = Vec::new();
    let mut html = String::new();
    let mut last = 0;
    for captures in pattern.captures_iter(&escaped) {
        let Some(full) = captures.get(0) else {
            continue;
        };
        let Some(name_match) = captures.get(1) else {
            continue;
        };
        html.push_str(&escaped[last..full.start()]);
        let name = name_match.as_str();
        let allowed = catalog
            .map(|items| items.iter().any(|item| *item == name))
            .unwrap_or(true);
        match sample(name) {
            Some(value) if allowed => html.push_str(&escape(&value)),
            _ => {
                if !missing.iter().any(|item| item == name) {
                    missing.push(name.to_string());
                }
                html.push_str(&format!(
                    "<mark class=\"tpl-missing\" data-token=\"{}\">{}</mark>",
                    escape(name),
                    escape(full.as_str())
                ));
            }
        }
        last = full.end();
    }
    html.push_str(&escaped[last..]);
    let html = html.replace('\n', "<br>");
    RenderResult { html, missing }
}
