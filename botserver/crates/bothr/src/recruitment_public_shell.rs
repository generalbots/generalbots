//! #4442 — shared shell, tokens and escaping for public vacancy pages.

use std::collections::HashMap;

use botcore::i18n::{t, Locale};

use crate::recruitment_store::VacancyRow;

const STYLE: &str = r#"
:root { color-scheme: light; }
* { box-sizing: border-box; }
body {
  margin: 0;
  background: var(--id-paper);
  color: var(--id-text);
  font-family: var(--id-font);
  font-size: var(--id-text-md);
  line-height: 1.55;
}
a { color: var(--id-accent-text); }
.careers-page {
  width: 100%;
  max-width: 720px;
  margin: 0 auto;
  padding: var(--id-space-4);
}
.careers-header { display: grid; gap: var(--id-space-2); margin-bottom: var(--id-space-4); }
h1 { margin: 0; color: var(--id-ink); font-size: var(--id-text-4xl); line-height: 1.15; overflow-wrap: anywhere; }
h2 { margin: 0 0 var(--id-space-2); color: var(--id-ink); font-size: var(--id-text-2xl); }
h3 { margin: 0 0 var(--id-space-2); color: var(--id-ink); font-size: var(--id-text-xl); }
p { margin: 0 0 var(--id-space-3); }
.careers-employer { color: var(--id-muted); font-size: var(--id-text-lg); }
.careers-meta {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(180px, 1fr));
  gap: var(--id-space-3);
  margin: 0 0 var(--id-space-4);
  padding: var(--id-space-3);
  border: var(--id-stroke) solid var(--id-line);
  border-radius: var(--id-radius-card);
  background: var(--id-surface-solid);
}
.careers-meta div { min-width: 0; }
.careers-meta dt { color: var(--id-muted); font-size: var(--id-text-sm); }
.careers-meta dd { margin: 0; color: var(--id-ink); overflow-wrap: anywhere; }
.careers-section { margin: 0 0 var(--id-space-5); }
.careers-text { white-space: pre-line; overflow-wrap: anywhere; }
.careers-card {
  padding: var(--id-space-4);
  border: var(--id-stroke) solid var(--id-line);
  border-radius: var(--id-radius-card);
  background: var(--id-surface-solid);
  box-shadow: var(--id-shadow-card);
}
.careers-form { display: grid; gap: var(--id-space-4); margin-top: var(--id-space-4); }
.careers-field { display: grid; gap: var(--id-space-1); min-width: 0; }
.careers-field label { color: var(--id-ink); font-size: var(--id-text-sm); font-weight: 600; }
.careers-field input,
.careers-field textarea {
  width: 100%;
  min-height: 44px;
  padding: var(--id-space-3);
  border: var(--id-stroke) solid var(--id-line);
  border-radius: var(--id-radius-control);
  background: var(--id-surface-solid);
  color: var(--id-ink);
  font: inherit;
  font-size: var(--id-text-lg);
}
.careers-field textarea { min-height: 132px; resize: vertical; }
.careers-field input:focus-visible,
.careers-field textarea:focus-visible,
.careers-btn:focus-visible,
a:focus-visible {
  box-shadow: var(--id-focus);
  outline: none;
}
.careers-field input[aria-invalid="true"],
.careers-field textarea[aria-invalid="true"] {
  border-color: var(--id-danger);
}
.careers-error { margin: 0; color: var(--id-danger-text); font-size: var(--id-text-sm); }
.careers-alert { color: var(--id-danger-text); }
.careers-success {
  margin: 0 0 var(--id-space-4);
  padding: var(--id-space-3);
  border: var(--id-stroke) solid var(--id-success-line);
  border-radius: var(--id-radius-control);
  background: var(--id-success-soft);
  color: var(--id-success-text);
}
.careers-privacy { color: var(--id-muted); font-size: var(--id-text-sm); }
.careers-actions { display: flex; gap: var(--id-space-3); }
.careers-btn {
  min-height: 48px;
  padding: var(--id-space-3) var(--id-space-5);
  border: 0;
  border-radius: var(--id-radius-control);
  background: var(--id-accent);
  color: var(--id-on-accent);
  font: inherit;
  font-weight: 600;
  cursor: pointer;
}
.careers-btn:hover { background: var(--id-accent-hover); }
.careers-list { list-style: none; margin: 0; padding: 0; display: grid; gap: var(--id-space-3); }
.careers-list li {
  padding: var(--id-space-4);
  border: var(--id-stroke) solid var(--id-line);
  border-radius: var(--id-radius-card);
  background: var(--id-surface-solid);
}
.careers-list a { font-weight: 600; }
.careers-list-meta { display: block; color: var(--id-muted); font-size: var(--id-text-sm); }
.careers-back { margin-top: var(--id-space-5); }
.careers-hp {
  position: absolute;
  left: -10000px;
  width: 1px;
  height: 1px;
  overflow: hidden;
}
@media (max-width: 480px) {
  .careers-page { padding: var(--id-space-3); }
  h1 { font-size: var(--id-text-3xl); }
  .careers-card { padding: var(--id-space-3); }
  .careers-actions .careers-btn { width: 100%; }
}
"#;

pub(crate) struct FormState {
    pub values: HashMap<String, String>,
    pub errors: HashMap<String, String>,
    pub request_key: String,
}

impl FormState {
    pub(crate) fn fresh(request_key: String) -> Self {
        Self {
            values: HashMap::new(),
            errors: HashMap::new(),
            request_key,
        }
    }

    pub(crate) fn with_input(
        values: HashMap<String, String>,
        errors: HashMap<String, String>,
        request_key: String,
    ) -> Self {
        Self {
            values,
            errors,
            request_key,
        }
    }

    pub(crate) fn value(&self, name: &str) -> &str {
        self.values
            .get(name)
            .map(String::as_str)
            .unwrap_or("")
    }

    pub(crate) fn error(&self, name: &str) -> Option<&str> {
        self.errors.get(name).map(String::as_str)
    }
}

pub(crate) fn locale_for(raw: &str) -> Locale {
    Locale::new(raw.trim()).unwrap_or_default()
}

pub(crate) fn text(locale: &Locale, key: &str, fallback: &str) -> String {
    let value = t(locale, key);
    if value == key || value.is_empty() {
        fallback.to_string()
    } else {
        value
    }
}

pub(crate) fn tr(locale: &Locale, key: &str, fallback: &str) -> String {
    text(locale, key, fallback)
}

pub(crate) fn escape_html(raw: &str) -> String {
    let mut escaped = String::with_capacity(raw.len());
    for character in raw.chars() {
        match character {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&#x27;"),
            other => escaped.push(other),
        }
    }
    escaped
}

pub(crate) fn escape_xml(raw: &str) -> String {
    escape_html(raw)
}

pub(crate) fn summary_text(raw: &str, max_chars: usize) -> String {
    let collapsed = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    collapsed.chars().take(max_chars).collect()
}

pub(crate) fn employment_label(locale: &Locale, raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "full-time" => tr(locale, "hr-careers-employment-full-time", "Full time"),
        "part-time" => tr(locale, "hr-careers-employment-part-time", "Part time"),
        "contractor" => tr(locale, "hr-careers-employment-contractor", "Contractor"),
        "intern" => tr(locale, "hr-careers-employment-intern", "Intern"),
        "temporary" => tr(locale, "hr-careers-employment-temporary", "Temporary"),
        other => other.to_string(),
    }
}

pub(crate) fn work_mode_label(locale: &Locale, raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "remote" => tr(locale, "hr-careers-work-mode-remote", "Remote"),
        "hybrid" => tr(locale, "hr-careers-work-mode-hybrid", "Hybrid"),
        _ => tr(locale, "hr-careers-work-mode-onsite", "On-site"),
    }
}

pub(crate) fn employment_schema_type(raw: &str) -> &'static str {
    match raw.trim().to_ascii_lowercase().as_str() {
        "part-time" => "PART_TIME",
        "contractor" => "CONTRACTOR",
        "intern" => "INTERN",
        "temporary" => "TEMPORARY",
        _ => "FULL_TIME",
    }
}

pub(crate) fn location_display(locale: &Locale, vacancy: &VacancyRow) -> String {
    let location = vacancy.location.trim();
    if !location.is_empty() {
        return location.to_string();
    }
    if vacancy.work_mode.eq_ignore_ascii_case("remote") {
        tr(locale, "hr-careers-location-remote", "Remote")
    } else {
        String::new()
    }
}

pub(crate) fn head(
    locale: &Locale,
    title: &str,
    description: &str,
    canonical: Option<&str>,
    noindex: bool,
) -> String {
    let lang = escape_html(&locale.to_string());
    let title = escape_html(title);
    let description = escape_html(description);
    let canonical_tag = canonical
        .map(|url| format!(r#"<link rel="canonical" href="{}">"#, escape_html(url)))
        .unwrap_or_default();
    let canonical_meta = canonical
        .map(|url| format!(r#"<meta property="og:url" content="{}">"#, escape_html(url)))
        .unwrap_or_default();
    let robots = if noindex {
        r#"<meta name="robots" content="noindex, nofollow">"#
    } else {
        ""
    };
    let og_locale = escape_html(&locale.to_string_with_separator('_'));
    format!(
        r#"<!DOCTYPE html>
<html lang="{lang}">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{title}</title>
<meta name="description" content="{description}">
{robots}
{canonical_tag}
<meta property="og:type" content="website">
<meta property="og:title" content="{title}">
<meta property="og:description" content="{description}">
{canonical_meta}
<meta property="og:locale" content="{og_locale}">
<meta name="twitter:card" content="summary">
<meta name="twitter:title" content="{title}">
<meta name="twitter:description" content="{description}">
<link rel="stylesheet" href="/suite/identity/tokens.css">
<link rel="stylesheet" href="/suite/identity/fonts.css">
<style>{style}</style>
</head>"#,
        style = STYLE
    )
}
