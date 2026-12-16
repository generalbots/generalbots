//! Offline contract gate for the PT-BR-first security bulletin pages (#2716).
//!
//! Port of scripts/check_security_pages.py. Checks, without a browser or a
//! network:
//!
//! * all lang/*.json catalogues parse, are flat string maps with identical keys;
//! * every data-i18n* key used by the pages exists in every catalogue, and the
//!   inline PT-BR fallback text matches the authoritative catalogue exactly;
//! * no bare user-visible HTML text and no `[key]` placeholders;
//! * one <h1> per page, sequential headings, skip link, <details>/<summary>,
//!   descriptive links, a keyboard-reachable reporting contact and an explicit
//!   authoritative-locale marker;
//! * focus/contrast CSS ratios (4.5:1 text, 3:1 non-text) recomputed from the
//!   stylesheet's custom properties.
//!
//! Usage: check-security-pages [--self-test]

use regex::Regex;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const AUTHORITATIVE: &str = "pt-BR";
const SECOND_LOCALE: &str = "en";
const REQUIRED_LOCALES: [&str; 10] = [
    "pt-BR", "en", "es", "fr", "de", "it", "ru", "ja", "ko", "zh-CN",
];
const I18N_ATTRS: [&str; 4] = [
    "data-i18n",
    "data-i18n-aria-label",
    "data-i18n-title",
    "data-i18n-placeholder",
];
const GENERIC_LINKS: [&str; 15] = [
    "click here", "here", "more", "link", "read more", "saiba mais", "aqui",
    "clique aqui", "más", "plus", "hier", "weiter", "ここ", "여기", "点击这里",
];
const CONTACT: &str = "security@generalbots.org";
const VOID_TAGS: [&str; 14] = [
    "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta",
    "param", "source", "track", "wbr",
];
const TEXT_PAIRS: [(&str, &str); 9] = [
    ("--gb-text", "--gb-bg"),
    ("--gb-muted", "--gb-bg"),
    ("--gb-link", "--gb-bg"),
    ("--gb-link-hover", "--gb-bg"),
    ("--gb-text", "--gb-surface"),
    ("--gb-muted", "--gb-surface"),
    ("--gb-link", "--gb-surface"),
    ("--gb-accent-text", "--gb-accent-bg"),
    ("--gb-border", "--gb-bg"),
];
const NONTEXT_PAIRS: [(&str, &str); 4] = [
    ("--gb-focus", "--gb-bg"),
    ("--gb-focus", "--gb-surface"),
    ("--gb-link", "--gb-bg"),
    ("--gb-border", "--gb-bg"),
];
const USAGE: &str = "usage: check-security-pages [-h] [--self-test]";

type Attrs = BTreeMap<String, Option<String>>;

fn relative(root: &Path, path: &Path) -> String {
    match path.strip_prefix(root) {
        Ok(stripped) => stripped.to_string_lossy().replace('\\', "/"),
        Err(_) => path.to_string_lossy().into_owned(),
    }
}

fn py_repr(value: &str) -> String {
    let quote = if value.contains('\'') && !value.contains('"') {
        '"'
    } else {
        '\''
    };
    let mut out = String::new();
    out.push(quote);
    for ch in value.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c == quote => {
                out.push('\\');
                out.push(c);
            }
            c if c.is_control() => {
                out.push_str(&format!("\\x{:02x}", c as u32));
            }
            c => out.push(c),
        }
    }
    out.push(quote);
    out
}

fn py_repr_opt(value: &Option<String>) -> String {
    match value {
        Some(text) => py_repr(text),
        None => "None".to_string(),
    }
}

fn py_list(items: &[String]) -> String {
    let rendered: Vec<String> = items.iter().map(|item| py_repr(item)).collect();
    format!("[{}]", rendered.join(", "))
}

fn normalize_ws(value: &str) -> String {
    value.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn is_valid_key(key: &str) -> bool {
    !key.is_empty()
        && key.split('-').all(|part| {
            !part.is_empty()
                && part
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        })
}

fn is_placeholder(value: &str) -> bool {
    let trimmed = value.trim();
    match trimmed.strip_prefix('[').and_then(|rest| rest.strip_suffix(']')) {
        Some(inner) => {
            !inner.is_empty()
                && inner
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
        }
        None => false,
    }
}

fn named_entity(name: &str) -> Option<&'static str> {
    Some(match name {
        "amp" => "&",
        "lt" => "<",
        "gt" => ">",
        "quot" => "\"",
        "apos" => "'",
        "nbsp" => "\u{a0}",
        "shy" => "\u{ad}",
        "ensp" => "\u{2002}",
        "emsp" => "\u{2003}",
        "thinsp" => "\u{2009}",
        "zwnj" => "\u{200c}",
        "zwj" => "\u{200d}",
        "copy" => "\u{a9}",
        "reg" => "\u{ae}",
        "trade" => "\u{2122}",
        "hellip" => "\u{2026}",
        "mdash" => "\u{2014}",
        "ndash" => "\u{2013}",
        "lsquo" => "\u{2018}",
        "rsquo" => "\u{2019}",
        "ldquo" => "\u{201c}",
        "rdquo" => "\u{201d}",
        "laquo" => "\u{ab}",
        "raquo" => "\u{bb}",
        "middot" => "\u{b7}",
        "bull" => "\u{2022}",
        "times" => "\u{d7}",
        "divide" => "\u{f7}",
        "deg" => "\u{b0}",
        "euro" => "\u{20ac}",
        "pound" => "\u{a3}",
        "yen" => "\u{a5}",
        "cent" => "\u{a2}",
        "sect" => "\u{a7}",
        "para" => "\u{b6}",
        "rarr" => "\u{2192}",
        "larr" => "\u{2190}",
        "uarr" => "\u{2191}",
        "darr" => "\u{2193}",
        "harr" => "\u{2194}",
        "not" => "\u{ac}",
        "plusmn" => "\u{b1}",
        "sup2" => "\u{b2}",
        "sup3" => "\u{b3}",
        "frac12" => "\u{bd}",
        _ => return None,
    })
}

fn numeric_char(code: u32) -> char {
    match char::from_u32(code) {
        Some(ch) if code != 0 && !(0x80..=0x9f).contains(&code) => ch,
        _ => '\u{fffd}',
    }
}

fn try_entity(input: &str, start: usize) -> Option<(String, usize)> {
    let bytes = input.as_bytes();
    if bytes.get(start) != Some(&b'#') {
        return None;
    }
    let mut pos = start + 1;
    let hex = matches!(bytes.get(pos), Some(&b'x') | Some(&b'X'));
    if hex {
        pos += 1;
    }
    let digits_start = pos;
    while pos < bytes.len() {
        let ok = if hex {
            bytes[pos].is_ascii_hexdigit()
        } else {
            bytes[pos].is_ascii_digit()
        };
        if !ok {
            break;
        }
        pos += 1;
    }
    if pos == digits_start {
        return None;
    }
    let digits = &input[digits_start..pos];
    let base = if hex { 16 } else { 10 };
    if matches!(bytes.get(pos), Some(&b';')) {
        pos += 1;
    }
    match u32::from_str_radix(digits, base) {
        Ok(code) => Some((numeric_char(code).to_string(), pos)),
        Err(_) => None,
    }
}

fn html_unescape(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] != b'&' {
            match input[i..].chars().next() {
                Some(ch) => {
                    out.push(ch);
                    i += ch.len_utf8();
                }
                None => break,
            }
            continue;
        }
        if let Some((decoded, next)) = try_entity(input, i + 1) {
            out.push_str(&decoded);
            i = next;
            continue;
        }
        let mut pos = i + 1;
        while pos < bytes.len() && bytes[pos].is_ascii_alphanumeric() {
            pos += 1;
        }
        let name = &input[i + 1..pos];
        let had_semi = matches!(bytes.get(pos), Some(&b';'));
        let legacy = matches!(name, "amp" | "lt" | "gt" | "quot" | "nbsp");
        if let Some(replacement) = named_entity(name) {
            if had_semi || legacy {
                out.push_str(replacement);
                i = if had_semi { pos + 1 } else { pos };
                continue;
            }
        }
        out.push('&');
        i += 1;
    }
    out
}

fn is_space(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\n' | b'\r' | 0x0c)
}

fn find_ci(haystack: &str, from: usize, needle_lower: &str) -> Option<usize> {
    let hb = haystack.as_bytes();
    let nb = needle_lower.as_bytes();
    if nb.is_empty() || from + nb.len() > hb.len() {
        return None;
    }
    let mut i = from;
    while i + nb.len() <= hb.len() {
        let mut matched = true;
        for j in 0..nb.len() {
            if hb[i + j].to_ascii_lowercase() != nb[j] {
                matched = false;
                break;
            }
        }
        if matched {
            return Some(i);
        }
        i += 1;
    }
    None
}

fn inline_attribute_value(attrs: &Attrs, attribute: &str) -> String {
    let target = match attribute {
        "data-i18n-aria-label" => "aria-label",
        "data-i18n-title" => "title",
        "data-i18n-placeholder" => "placeholder",
        _ => return String::new(),
    };
    attrs
        .get(target)
        .and_then(|value| value.as_ref())
        .cloned()
        .unwrap_or_default()
}

enum Markup {
    Start(String, Attrs, bool, usize),
    End(String, usize),
    Skip(usize),
}

fn parse_end_tag(input: &str, start: usize) -> Option<(String, usize)> {
    let bytes = input.as_bytes();
    let mut pos = start + 2;
    if pos >= bytes.len() {
        return None;
    }
    let name_start = pos;
    while pos < bytes.len()
        && !is_space(bytes[pos])
        && bytes[pos] != b'/'
        && bytes[pos] != b'>'
    {
        pos += 1;
    }
    if pos == name_start {
        return None;
    }
    let tag = input[name_start..pos].to_ascii_lowercase();
    let next = match input[pos..].find('>') {
        Some(offset) => pos + offset + 1,
        None => input.len(),
    };
    Some((tag, next))
}

fn parse_markup(input: &str, start: usize) -> Option<Markup> {
    let bytes = input.as_bytes();
    if input[start..].starts_with("<!--") {
        let next = match input[start + 4..].find("-->") {
            Some(offset) => start + 4 + offset + 3,
            None => input.len(),
        };
        return Some(Markup::Skip(next));
    }
    if input[start..].starts_with("<!") || input[start..].starts_with("<?") {
        let next = match input[start..].find('>') {
            Some(offset) => start + offset + 1,
            None => input.len(),
        };
        return Some(Markup::Skip(next));
    }
    if start + 1 >= bytes.len() {
        return None;
    }
    if bytes[start + 1] == b'/' {
        if start + 2 < bytes.len() && bytes[start + 2].is_ascii_alphabetic() {
            let (tag, pos) = parse_end_tag(input, start)?;
            return Some(Markup::End(tag, pos));
        }
        return None;
    }
    if !bytes[start + 1].is_ascii_alphabetic() {
        return None;
    }
    let mut pos = start + 1;
    let name_start = pos;
    while pos < bytes.len()
        && !is_space(bytes[pos])
        && bytes[pos] != b'/'
        && bytes[pos] != b'>'
    {
        pos += 1;
    }
    let tag = input[name_start..pos].to_ascii_lowercase();
    let mut attrs: Attrs = BTreeMap::new();
    let mut self_closing = false;
    let mut found_end = false;
    loop {
        while pos < bytes.len() && is_space(bytes[pos]) {
            pos += 1;
        }
        if pos >= bytes.len() {
            break;
        }
        if bytes[pos] == b'>' {
            pos += 1;
            found_end = true;
            break;
        }
        if bytes[pos] == b'/' {
            if matches!(bytes.get(pos + 1), Some(&b'>')) {
                self_closing = true;
                pos += 2;
                found_end = true;
                break;
            }
            pos += 1;
            continue;
        }
        let attr_start = pos;
        while pos < bytes.len()
            && !is_space(bytes[pos])
            && bytes[pos] != b'='
            && bytes[pos] != b'/'
            && bytes[pos] != b'>'
        {
            pos += 1;
        }
        if pos == attr_start {
            pos += 1;
            continue;
        }
        let name = input[attr_start..pos].to_ascii_lowercase();
        while pos < bytes.len() && is_space(bytes[pos]) {
            pos += 1;
        }
        let value = if matches!(bytes.get(pos), Some(&b'=')) {
            pos += 1;
            while pos < bytes.len() && is_space(bytes[pos]) {
                pos += 1;
            }
            if pos < bytes.len() && (bytes[pos] == b'"' || bytes[pos] == b'\'') {
                let quote = bytes[pos];
                pos += 1;
                let value_start = pos;
                while pos < bytes.len() && bytes[pos] != quote {
                    pos += 1;
                }
                let raw = &input[value_start..pos];
                if pos < bytes.len() {
                    pos += 1;
                }
                Some(html_unescape(raw))
            } else {
                let value_start = pos;
                while pos < bytes.len() && !is_space(bytes[pos]) && bytes[pos] != b'>' {
                    pos += 1;
                }
                Some(html_unescape(&input[value_start..pos]))
            }
        } else {
            None
        };
        attrs.insert(name, value);
    }
    if !found_end {
        return None;
    }
    Some(Markup::Start(tag, attrs, self_closing, pos))
}

#[derive(Clone)]
struct LinkFrame {
    href: Option<String>,
    text: String,
    i18n: bool,
}

struct PageParser {
    errors: Vec<String>,
    stack: Vec<(String, Attrs)>,
    headings: Vec<u8>,
    ids: BTreeSet<String>,
    keys: BTreeSet<String>,
    inline_text: BTreeMap<String, String>,
    inline_attrs: BTreeMap<(String, String), String>,
    first_focusable: Option<(String, Attrs)>,
    main_id: bool,
    main_focusable: bool,
    skip_href: Option<String>,
    switcher_locales: BTreeSet<String>,
    details: usize,
    summaries: usize,
    links: Vec<(Option<String>, String, bool)>,
    link_stack: Vec<LinkFrame>,
    html_lang: Option<String>,
    authoritative: bool,
    contact_found: bool,
    ignored_depth: usize,
    raw_end: Option<String>,
}

impl PageParser {
    fn new() -> Self {
        Self {
            errors: Vec::new(),
            stack: Vec::new(),
            headings: Vec::new(),
            ids: BTreeSet::new(),
            keys: BTreeSet::new(),
            inline_text: BTreeMap::new(),
            inline_attrs: BTreeMap::new(),
            first_focusable: None,
            main_id: false,
            main_focusable: false,
            skip_href: None,
            switcher_locales: BTreeSet::new(),
            details: 0,
            summaries: 0,
            links: Vec::new(),
            link_stack: Vec::new(),
            html_lang: None,
            authoritative: false,
            contact_found: false,
            ignored_depth: 0,
            raw_end: None,
        }
    }

    fn current_key(&self) -> Option<String> {
        for (_, attrs) in self.stack.iter().rev() {
            match attrs.get("data-i18n") {
                Some(Some(text)) => return Some(text.clone()),
                Some(None) => return None,
                None => {}
            }
        }
        None
    }

    fn parse(&mut self, input: &str) {
        let bytes = input.as_bytes();
        let mut i = 0usize;
        let mut text_start = 0usize;
        while i < bytes.len() {
            if let Some(raw) = self.raw_end.clone() {
                let needle = format!("</{raw}");
                if let Some(idx) = find_ci(input, i, &needle) {
                    if text_start < idx {
                        self.handle_data(&html_unescape(&input[text_start..idx]));
                    }
                    let (tag, next) = match parse_end_tag(input, idx) {
                        Some(found) => found,
                        None => (raw.clone(), input.len()),
                    };
                    self.handle_endtag(&tag);
                    self.raw_end = None;
                    i = next;
                    text_start = next;
                    continue;
                }
                if text_start < bytes.len() {
                    self.handle_data(&html_unescape(&input[text_start..]));
                }
                break;
            }
            if bytes[i] == b'<' {
                if let Some(markup) = parse_markup(input, i) {
                    if text_start < i {
                        self.handle_data(&html_unescape(&input[text_start..i]));
                    }
                    match markup {
                        Markup::Start(tag, attrs, self_closing, next) => {
                            self.handle_starttag(&tag, attrs);
                            if self_closing {
                                self.handle_endtag(&tag);
                            } else if tag == "script" || tag == "style" {
                                self.raw_end = Some(tag);
                            }
                            i = next;
                        }
                        Markup::End(tag, next) => {
                            self.handle_endtag(&tag);
                            i = next;
                        }
                        Markup::Skip(next) => {
                            i = next;
                        }
                    }
                    text_start = i;
                    continue;
                }
            }
            i += 1;
        }
        if text_start < bytes.len() {
            self.handle_data(&html_unescape(&input[text_start..]));
        }
    }

    fn handle_starttag(&mut self, tag: &str, attrs: Attrs) {
        if !VOID_TAGS.contains(&tag) {
            self.stack.push((tag.to_string(), attrs.clone()));
        }
        if tag == "script" || tag == "style" {
            self.ignored_depth += 1;
        }
        if tag == "html" {
            self.html_lang = attrs.get("lang").cloned().flatten();
        }
        if tag.len() == 2 && tag.as_bytes()[0] == b'h' && (b'1'..=b'6').contains(&tag.as_bytes()[1]) {
            self.headings.push(tag.as_bytes()[1] - b'0');
        }
        if let Some(Some(identifier)) = attrs.get("id") {
            if !identifier.is_empty() {
                if self.ids.contains(identifier) {
                    self.errors
                        .push(format!("duplicate id {}", py_repr(identifier)));
                }
                self.ids.insert(identifier.clone());
            }
        }
        if matches!(attrs.get("data-authoritative-locale"), Some(Some(value)) if value.as_str() == AUTHORITATIVE)
        {
            self.authoritative = true;
        }
        if let Some(Some(locale)) = attrs.get("data-locale") {
            if !locale.is_empty() {
                self.switcher_locales.insert(locale.clone());
                if tag != "a" {
                    self.errors.push(format!(
                        "data-locale {} must be on a language switcher link",
                        py_repr(locale)
                    ));
                }
                let expected_query = format!("lang={locale}");
                let href_matches = attrs
                    .get("href")
                    .and_then(|value| value.as_deref())
                    .map(|href| href.contains(expected_query.as_str()))
                    .unwrap_or(false);
                if !href_matches {
                    self.errors.push(format!(
                        "language switcher link for {locale} must point to ?lang={locale}"
                    ));
                }
                if attrs.get("hreflang").and_then(|value| value.as_deref())
                    != Some(locale.as_str())
                {
                    self.errors.push(format!(
                        "language switcher link for {locale} must declare hreflang={locale}"
                    ));
                }
                if attrs.get("lang").and_then(|value| value.as_deref()) != Some(locale.as_str()) {
                    self.errors.push(format!(
                        "language switcher link for {locale} must declare lang={locale}"
                    ));
                }
            }
        }
        if tag == "main"
            && matches!(attrs.get("id"), Some(Some(identifier)) if identifier.as_str() == "main")
        {
            self.main_id = true;
            self.main_focusable = attrs.contains_key("tabindex");
        }
        if tag == "details" {
            self.details += 1;
        }
        if tag == "summary" {
            self.summaries += 1;
        }
        if tag == "img" && !attrs.contains_key("alt") {
            self.errors.push("image without alt attribute".to_string());
        }
        for attribute in I18N_ATTRS {
            if let Some(Some(key)) = attrs.get(attribute) {
                if !is_valid_key(key) {
                    self.errors
                        .push(format!("invalid i18n key {} in {attribute}", py_repr(key)));
                } else {
                    self.keys.insert(key.clone());
                    if attribute == "data-i18n" {
                        for link in &mut self.link_stack {
                            link.i18n = true;
                        }
                    }
                }
                if attribute != "data-i18n" {
                    self.inline_attrs.insert(
                        (key.clone(), attribute.to_string()),
                        inline_attribute_value(&attrs, attribute),
                    );
                }
            }
        }
        if matches!(
            tag,
            "a" | "button" | "summary" | "input" | "select" | "textarea"
        ) && self.first_focusable.is_none()
        {
            self.first_focusable = Some((tag.to_string(), attrs.clone()));
        }
        if tag == "a" {
            let href = attrs.get("href").cloned().flatten();
            let unsafe_href = match &href {
                None => true,
                Some(value) => value.is_empty() || value.starts_with("javascript:"),
            };
            if unsafe_href {
                self.errors.push("link without a safe href".to_string());
            }
            if matches!(attrs.get("target"), Some(Some(target)) if target.as_str() == "_blank") {
                self.errors
                    .push("link opens a new tab without warning".to_string());
            }
            let is_skip = attrs
                .get("class")
                .and_then(|value| value.as_deref())
                .map(|class| class.split_whitespace().any(|item| item == "skip-link"))
                .unwrap_or(false);
            if is_skip {
                self.skip_href = href.clone();
            }
            if let Some(value) = &href {
                if value.contains(CONTACT) {
                    self.contact_found = true;
                }
            }
            let i18n = self.current_key().is_some() || attrs.contains_key("data-i18n");
            self.link_stack.push(LinkFrame {
                href,
                text: String::new(),
                i18n,
            });
        }
    }

    fn handle_endtag(&mut self, tag: &str) {
        if (tag == "script" || tag == "style") && self.ignored_depth > 0 {
            self.ignored_depth -= 1;
        }
        if tag == "a" {
            if let Some(frame) = self.link_stack.pop() {
                let normalized = normalize_ws(&frame.text).to_lowercase();
                if GENERIC_LINKS.contains(&normalized.as_str()) {
                    self.errors.push(format!(
                        "non-descriptive link text {}",
                        py_repr(frame.text.trim())
                    ));
                }
                if normalized.is_empty() {
                    self.errors.push(format!(
                        "link {} has no text",
                        py_repr_opt(&frame.href)
                    ));
                }
                self.links.push((frame.href, normalized, frame.i18n));
            }
        }
        if let Some((top, _)) = self.stack.last() {
            if top.as_str() == tag {
                self.stack.pop();
            }
        }
    }

    fn handle_data(&mut self, data: &str) {
        if self.ignored_depth > 0 || data.trim().is_empty() {
            return;
        }
        match self.current_key() {
            None => {
                let snippet: String = data.trim().chars().take(60).collect();
                self.errors.push(format!(
                    "bare user-visible text without data-i18n: {}",
                    py_repr(&snippet)
                ));
            }
            Some(key) => {
                self.inline_text.entry(key).or_default().push_str(data);
                for link in &mut self.link_stack {
                    link.i18n = true;
                    link.text.push_str(data);
                }
            }
        }
    }
}

fn luminance(color: &str) -> Result<f64, String> {
    let trimmed = color.trim().trim_start_matches('#');
    if trimmed.len() != 6 || !trimmed.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(format!("not a 6-digit hex colour: {}", py_repr(color)));
    }
    let mut channels = [0f64; 3];
    for (index, offset) in [0usize, 2, 4].into_iter().enumerate() {
        let component = match u8::from_str_radix(&trimmed[offset..offset + 2], 16) {
            Ok(value) => value as f64 / 255.0,
            Err(_) => return Err(format!("not a 6-digit hex colour: {}", py_repr(color))),
        };
        channels[index] = if component <= 0.03928 {
            component / 12.92
        } else {
            ((component + 0.055) / 1.055).powf(2.4)
        };
    }
    Ok(0.2126 * channels[0] + 0.7152 * channels[1] + 0.0722 * channels[2])
}

fn contrast(first: &str, second: &str) -> Result<f64, String> {
    let a = luminance(first)?;
    let b = luminance(second)?;
    let (light, dark) = if a >= b { (a, b) } else { (b, a) };
    Ok((light + 0.05) / (dark + 0.05))
}

fn css_variables(css: &str) -> Result<BTreeMap<String, String>, regex::Error> {
    let root_re = Regex::new(r":root\s*\{([^}]*)\}")?;
    let var_re = Regex::new(r"(--[\w-]+)\s*:\s*([^;]+);")?;
    let mut variables = BTreeMap::new();
    if let Some(captures) = root_re.captures(css) {
        if let Some(body) = captures.get(1) {
            for found in var_re.captures_iter(body.as_str()) {
                if let (Some(name), Some(value)) = (found.get(1), found.get(2)) {
                    variables.insert(
                        name.as_str().trim().to_string(),
                        value.as_str().trim().to_string(),
                    );
                }
            }
        }
    }
    Ok(variables)
}

fn check_catalog_fallbacks(
    catalogs: &BTreeMap<String, BTreeMap<String, String>>,
    errors: &mut Vec<String>,
) {
    if let (Some(en), Some(pt)) = (
        catalogs.get(SECOND_LOCALE),
        catalogs.get(AUTHORITATIVE),
    ) {
        if en == pt {
            errors.push(
                "en and pt-BR catalogues are identical; EN translation is missing"
                    .to_string(),
            );
        }
    }
    let authoritative = catalogs.get(AUTHORITATIVE);
    let fallback = catalogs.get(SECOND_LOCALE);
    for (locale, catalog) in catalogs {
        if locale == AUTHORITATIVE || locale == SECOND_LOCALE {
            continue;
        }
        if let Some(pt) = authoritative {
            if catalog == pt {
                errors.push(format!(
                    "{locale} catalogue duplicates authoritative pt-BR; translation is missing"
                ));
            }
        }
        if let Some(en) = fallback {
            if catalog == en {
                errors.push(format!(
                    "{locale} catalogue duplicates en fallback; translation is missing"
                ));
            }
        }
    }
    for (locale, catalog) in catalogs {
        let badge = match catalog.get("status-example-badge") {
            Some(value) if !value.trim().is_empty() => value,
            _ => continue,
        };
        for key in ["status-example-note", "status-list-intro"] {
            if let Some(text) = catalog.get(key) {
                if !text.contains(badge.as_str()) {
                    errors.push(format!(
                        "{locale}.json: {key} does not include localized status-example-badge {} (fallback text?)",
                        py_repr(badge)
                    ));
                }
            }
        }
    }
}

fn check_catalogs(
    root: &Path,
    errors: &mut Vec<String>,
) -> BTreeMap<String, BTreeMap<String, String>> {
    let lang_dir = root.join("security").join("pages").join("lang");
    let mut paths: Vec<PathBuf> = match fs::read_dir(&lang_dir) {
        Ok(entries) => entries
            .filter_map(|entry| entry.ok())
            .map(|entry| entry.path())
            .filter(|path| matches!(path.extension().and_then(|ext| ext.to_str()), Some("json")))
            .collect(),
        Err(_) => Vec::new(),
    };
    paths.sort();
    let found: BTreeSet<String> = paths
        .iter()
        .filter_map(|path| path.file_stem().map(|stem| stem.to_string_lossy().into_owned()))
        .collect();
    let mut missing_locales: Vec<String> = REQUIRED_LOCALES
        .iter()
        .filter(|locale| !found.contains(**locale))
        .map(|locale| locale.to_string())
        .collect();
    missing_locales.sort();
    if !missing_locales.is_empty() {
        errors.push(format!(
            "missing locale catalogues: {}",
            py_list(&missing_locales)
        ));
    }

    let mut catalogs: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
    for path in &paths {
        let parsed: Result<Value, String> = fs::read_to_string(path)
            .map_err(|error| error.to_string())
            .and_then(|text| {
                serde_json::from_str::<Value>(&text).map_err(|error| error.to_string())
            });
        let value = match parsed {
            Ok(value) => value,
            Err(error) => {
                errors.push(format!(
                    "{}: cannot parse ({error})",
                    relative(root, path)
                ));
                continue;
            }
        };
        let mut data: BTreeMap<String, String> = BTreeMap::new();
        let mut flat = false;
        if let Value::Object(map) = value {
            flat = true;
            for (key, item) in map {
                match item {
                    Value::String(text) => {
                        data.insert(key, text);
                    }
                    _ => flat = false,
                }
            }
        }
        if !flat {
            errors.push(format!(
                "{}: expected a flat string map",
                relative(root, path)
            ));
            continue;
        }
        for (key, text) in &data {
            if !is_valid_key(key) {
                errors.push(format!(
                    "{}: invalid key {}",
                    relative(root, path),
                    py_repr(key)
                ));
            }
            if is_placeholder(text) {
                errors.push(format!(
                    "{}: {key} renders a [key] placeholder",
                    relative(root, path)
                ));
            }
        }
        let locale = match path.file_stem() {
            Some(stem) => stem.to_string_lossy().into_owned(),
            None => continue,
        };
        catalogs.insert(locale, data);
    }

    if !catalogs.is_empty() {
        let key_sets: BTreeMap<String, BTreeSet<String>> = catalogs
            .iter()
            .map(|(locale, data)| (locale.clone(), data.keys().cloned().collect()))
            .collect();
        let reference: BTreeSet<String> = match key_sets
            .get(AUTHORITATIVE)
            .or_else(|| key_sets.get(SECOND_LOCALE))
        {
            Some(keys) => keys.clone(),
            None => key_sets.values().next().cloned().unwrap_or_default(),
        };
        for (locale, keys) in &key_sets {
            if keys != &reference {
                let missing: Vec<String> = reference.difference(keys).cloned().collect();
                let extra: Vec<String> = keys.difference(&reference).cloned().collect();
                errors.push(format!(
                    "{locale}.json key set differs: missing={} extra={} (count {} vs {})",
                    py_list(&missing),
                    py_list(&extra),
                    keys.len(),
                    reference.len()
                ));
            }
        }
        check_catalog_fallbacks(&catalogs, errors);
    }
    catalogs
}

fn html_files(root: &Path) -> Vec<PathBuf> {
    let dir = root.join("security").join("pages").join("security");
    let mut files: Vec<PathBuf> = match fs::read_dir(&dir) {
        Ok(entries) => entries
            .filter_map(|entry| entry.ok())
            .map(|entry| entry.path())
            .filter(|path| matches!(path.extension().and_then(|ext| ext.to_str()), Some("html")))
            .collect(),
        Err(_) => Vec::new(),
    };
    files.sort();
    files
}

fn check_pages(
    root: &Path,
    files: &[PathBuf],
    errors: &mut Vec<String>,
    catalogs: &BTreeMap<String, BTreeMap<String, String>>,
) {
    if files.is_empty() {
        errors.push("no bulletin HTML pages found".to_string());
    }
    let mut used_keys: BTreeSet<String> = BTreeSet::new();
    for path in files {
        let loaded = match fs::read_to_string(path) {
            Ok(text) => {
                let mut parser = PageParser::new();
                parser.parse(&text);
                Some((parser, text))
            }
            Err(error) => {
                errors.push(format!("{}: cannot read ({error})", relative(root, path)));
                None
            }
        };
        let Some((parser, text)) = loaded else {
            continue;
        };
        let label = relative(root, path);
        for message in &parser.errors {
            errors.push(format!("{label}: {message}"));
        }
        if parser.html_lang.as_deref() != Some(AUTHORITATIVE) {
            errors.push(format!(
                "{label}: <html lang> must be {} (PT-BR first)",
                py_repr(AUTHORITATIVE)
            ));
        }
        if parser.headings.iter().filter(|&&level| level == 1).count() != 1
            || parser.headings.first().map(|&level| level != 1).unwrap_or(false)
        {
            errors.push(format!(
                "{label}: expected exactly one <h1> and it must come first"
            ));
        }
        let mut previous = 0u8;
        for &level in &parser.headings {
            if previous != 0 && level > previous + 1 {
                errors.push(format!("{label}: heading jump h{previous} -> h{level}"));
            }
            previous = level;
        }
        if !parser.main_id || !parser.main_focusable {
            errors.push(format!(
                "{label}: main#main must exist and be focusable for the skip link"
            ));
        }
        match &parser.first_focusable {
            None => errors.push(format!(
                "{label}: first focusable element must be the skip link to #main"
            )),
            Some((tag, attrs)) => {
                let is_skip = attrs
                    .get("class")
                    .and_then(|value| value.as_deref())
                    .map(|class| class.split_whitespace().any(|item| item == "skip-link"))
                    .unwrap_or(false);
                if tag.as_str() != "a" || !is_skip || parser.skip_href.as_deref() != Some("#main") {
                    errors.push(format!(
                        "{label}: first focusable element must be the skip link to #main"
                    ));
                }
            }
        }
        if parser.details == 0 || parser.details != parser.summaries {
            errors.push(format!(
                "{label}: FAQs must use matched <details>/<summary> pairs"
            ));
        }
        if !parser.authoritative {
            errors.push(format!(
                "{label}: missing data-authoritative-locale={} marker",
                py_repr(AUTHORITATIVE)
            ));
        }
        if !parser.contact_found {
            errors.push(format!(
                "{label}: reporting contact {} is not a reachable link",
                py_repr(CONTACT)
            ));
        }
        let mut missing_locales: Vec<String> = REQUIRED_LOCALES
            .iter()
            .filter(|locale| !parser.switcher_locales.contains(**locale))
            .map(|locale| locale.to_string())
            .collect();
        missing_locales.sort();
        for locale in missing_locales {
            errors.push(format!("{label}: language switcher lacks {locale}"));
        }
        if !text.contains(r#"data-i18n="authoritative-note""#) {
            errors.push(format!(
                "{label}: authoritative-note marker is missing"
            ));
        }

        used_keys.extend(parser.keys.iter().cloned());
        let authoritative = catalogs.get(AUTHORITATIVE);
        let reference = catalogs.get("en");
        for key in &parser.keys {
            for (locale, catalog) in catalogs {
                if !catalog.contains_key(key) {
                    errors.push(format!(
                        "{label}: key {} missing from {locale}.json",
                        py_repr(key)
                    ));
                }
            }
            if let Some(inline) = parser.inline_text.get(key) {
                if let Some(catalog) = authoritative {
                    if let Some(expected_raw) = catalog.get(key) {
                        if normalize_ws(inline) != normalize_ws(expected_raw) {
                            errors.push(format!(
                                "{label}: inline PT-BR text for {} differs from pt-BR.json",
                                py_repr(key)
                            ));
                        }
                    }
                }
                let in_authoritative = authoritative
                    .map(|catalog| catalog.contains_key(key))
                    .unwrap_or(false);
                let in_reference = reference
                    .map(|catalog| catalog.contains_key(key))
                    .unwrap_or(false);
                if !in_authoritative && in_reference {
                    errors.push(format!(
                        "{label}: key {} has no authoritative PT-BR text",
                        py_repr(key)
                    ));
                }
            }
        }
        for ((key, attribute), inline) in &parser.inline_attrs {
            if let Some(catalog) = authoritative {
                if let Some(expected_raw) = catalog.get(key) {
                    if !inline.is_empty()
                        && normalize_ws(inline) != normalize_ws(expected_raw)
                    {
                        errors.push(format!(
                            "{label}: inline {attribute} for {} differs from pt-BR.json",
                            py_repr(key)
                        ));
                    }
                }
            }
        }
        for (href, _text, has_i18n) in &parser.links {
            if !*has_i18n {
                errors.push(format!(
                    "{label}: link {} is not covered by a data-i18n key",
                    py_repr_opt(href)
                ));
            }
        }
    }
    for key in &used_keys {
        for (locale, catalog) in catalogs {
            if !catalog.contains_key(key) {
                errors.push(format!(
                    "key {} used by the pages but missing from {locale}.json",
                    py_repr(key)
                ));
            }
        }
    }
}

fn check_styles(root: &Path, errors: &mut Vec<String>) -> Result<(), Box<dyn std::error::Error>> {
    let css_path = root
        .join("security")
        .join("pages")
        .join("security")
        .join("security.css");
    let css = fs::read_to_string(&css_path)?;
    let variables = css_variables(&css)?;
    let relative_css = relative(root, &css_path);
    for (name, _) in TEXT_PAIRS.iter().chain(NONTEXT_PAIRS.iter()) {
        if !variables.contains_key(*name) {
            errors.push(format!("{relative_css}: missing custom property {name}"));
        }
    }
    for (name, background) in TEXT_PAIRS {
        if let (Some(foreground), Some(bg)) = (variables.get(name), variables.get(background)) {
            let ratio = contrast(foreground, bg).map_err(|error| {
                std::io::Error::new(std::io::ErrorKind::InvalidData, error)
            })?;
            if ratio < 4.5 {
                errors.push(format!(
                    "contrast {name} on {background}: {ratio:.2}:1 < 4.5:1"
                ));
            }
        }
    }
    for (name, background) in NONTEXT_PAIRS {
        if let (Some(foreground), Some(bg)) = (variables.get(name), variables.get(background)) {
            let ratio = contrast(foreground, bg).map_err(|error| {
                std::io::Error::new(std::io::ErrorKind::InvalidData, error)
            })?;
            if ratio < 3.0 {
                errors.push(format!(
                    "contrast {name} on {background}: {ratio:.2}:1 < 3:1"
                ));
            }
        }
    }
    if !css.contains(":focus-visible") || !css.contains("outline:") {
        errors.push(format!("{relative_css}: visible focus style is missing"));
    }
    if !css.contains(".skip-link") {
        errors.push(format!("{relative_css}: skip-link style is missing"));
    }
    Ok(())
}

fn check_loader(root: &Path, errors: &mut Vec<String>) -> Result<(), Box<dyn std::error::Error>> {
    let js_path = root.join("security").join("pages").join("i18n.js");
    let script = fs::read_to_string(&js_path)?;
    let relative_js = relative(root, &js_path);
    for needle in [
        "[data-i18n]",
        "\"pt-BR\"",
        "\"en\"",
        "root.lang = locale",
        "data-authoritative-locale",
        "var authoritative = \"pt-BR\"",
        "var fallback = \"en\"",
        "hasCatalog",
        ".language-switcher [data-locale]",
    ] {
        if !script.contains(needle) {
            errors.push(format!(
                "{relative_js}: missing loader contract {}",
                py_repr(needle)
            ));
        }
    }
    for locale in REQUIRED_LOCALES {
        let needle = format!("\"{locale}\"");
        if !script.contains(&needle) {
            errors.push(format!(
                "{relative_js}: loader supported locales missing {locale}"
            ));
        }
    }
    if script.contains("querySelectorAll(\"[data-locale]\")") {
        errors.push(format!(
            "{relative_js}: markActive must scope [data-locale] to language-switcher links, not the document root"
        ));
    }
    Ok(())
}

fn self_test() -> Result<bool, Box<dyn std::error::Error>> {
    let mut ok = true;
    match (contrast("#000000", "#ffffff"), contrast("#ffffff", "#ffffff")) {
        (Ok(max), Ok(one)) => {
            if (max - 21.0).abs() > 0.01 || (one - 1.0).abs() > 0.001 {
                ok = false;
            }
        }
        _ => ok = false,
    }
    if normalize_ws("  a \n b ") != "a b" {
        ok = false;
    }
    if !is_valid_key("foo-bar-1") || is_valid_key("Foo") || is_valid_key("a--b") {
        ok = false;
    }
    if !is_placeholder(" [key-1] ") || is_placeholder("key") || is_placeholder("[]") {
        ok = false;
    }
    let mut parser = PageParser::new();
    parser.parse(
        r##"<html lang="pt-BR"><body><a class="skip-link" href="#main" data-i18n="skip-to-content">Ir</a></body></html>"##,
    );
    if !parser.errors.is_empty()
        || !parser.keys.contains("skip-to-content")
        || parser.html_lang.as_deref() != Some("pt-BR")
    {
        ok = false;
    }
    let mut bad = PageParser::new();
    bad.parse(
        r#"<html lang="pt-BR"><body><p>bare</p><a href="x" data-i18n="click-here">here</a></body></html>"#,
    );
    if bad.errors.is_empty() {
        ok = false;
    }
    let mut nested = PageParser::new();
    nested.parse(
        r#"<html lang="pt-BR"><body><a href="x"><span data-i18n="link-label">Ir</span></a></body></html>"#,
    );
    if !nested.errors.is_empty()
        || !nested
            .links
            .iter()
            .all(|(_, _, has_i18n)| *has_i18n)
    {
        ok = false;
    }
    let mut switcher = PageParser::new();
    switcher.parse(
        r##"<html lang="pt-BR"><body><nav class="language-switcher"><a href="?lang=en" hreflang="en" lang="en" data-locale="en" data-i18n="locale-name-en">English</a></nav></body></html>"##,
    );
    if !switcher.errors.is_empty() || !switcher.switcher_locales.contains("en") {
        ok = false;
    }
    let mut attr_parser = PageParser::new();
    attr_parser.parse(
        r#"<html lang="pt-BR"><body><nav aria-label="Idioma" data-i18n-aria-label="language-label"></nav></body></html>"#,
    );
    let attr_key = (
        "language-label".to_string(),
        "data-i18n-aria-label".to_string(),
    );
    if attr_parser.inline_attrs.get(&attr_key).map(|value| value.as_str()) != Some("Idioma") {
        ok = false;
    }
    let mut bad_switcher = PageParser::new();
    bad_switcher.parse(
        r##"<html lang="pt-BR"><body><a href="?lang=fr" hreflang="en" lang="en" data-locale="en" data-i18n="locale-name-en">English</a></body></html>"##,
    );
    if bad_switcher.errors.is_empty() {
        ok = false;
    }
    let mut pt_catalog = BTreeMap::new();
    pt_catalog.insert(
        "status-example-badge".to_string(),
        "EXEMPLO".to_string(),
    );
    pt_catalog.insert(
        "status-example-note".to_string(),
        "EXEMPLO identifica registros ilustrativos.".to_string(),
    );
    pt_catalog.insert(
        "status-list-intro".to_string(),
        "A marca EXEMPLO indica esquema.".to_string(),
    );
    let mut en_catalog = pt_catalog.clone();
    en_catalog.insert("status-example-badge".to_string(), "EXAMPLE".to_string());
    en_catalog.insert(
        "status-example-note".to_string(),
        "EXAMPLE marks illustrative records.".to_string(),
    );
    en_catalog.insert(
        "status-list-intro".to_string(),
        "The EXAMPLE mark indicates schema.".to_string(),
    );
    let mut fallback_catalogs = BTreeMap::new();
    fallback_catalogs.insert(AUTHORITATIVE.to_string(), pt_catalog.clone());
    fallback_catalogs.insert(SECOND_LOCALE.to_string(), en_catalog.clone());
    fallback_catalogs.insert("fr".to_string(), pt_catalog.clone());
    let mut fallback_errors = Vec::new();
    check_catalog_fallbacks(&fallback_catalogs, &mut fallback_errors);
    if !fallback_errors
        .iter()
        .any(|message| message.contains("fr catalogue duplicates authoritative"))
    {
        ok = false;
    }
    fallback_errors.clear();
    let mut ja_catalog = en_catalog.clone();
    ja_catalog.insert("status-example-badge".to_string(), "例".to_string());
    ja_catalog.insert(
        "status-example-note".to_string(),
        "EXEMPLO はスキーマの例を示します。".to_string(),
    );
    fallback_catalogs.remove("fr");
    fallback_catalogs.insert("ja".to_string(), ja_catalog);
    check_catalog_fallbacks(&fallback_catalogs, &mut fallback_errors);
    if !fallback_errors
        .iter()
        .any(|message| message.contains("status-example-note"))
    {
        ok = false;
    }
    if let Ok(css) = css_variables(":root { --gb-bg: #ffffff; --gb-text: #1a1a1a; }") {
        if css.get("--gb-bg").map(|value| value.as_str()) != Some("#ffffff") {
            ok = false;
        }
    } else {
        ok = false;
    }
    if ok {
        println!("self-test: OK");
        Ok(true)
    } else {
        eprintln!("self-test: FAIL");
        Ok(false)
    }
}

fn run() -> Result<ExitCode, Box<dyn std::error::Error>> {
    let args: Vec<String> = env::args().skip(1).collect();
    let mut self_test_flag = false;
    for arg in &args {
        match arg.as_str() {
            "--self-test" => self_test_flag = true,
            "-h" | "--help" => {
                println!("{USAGE}");
                println!();
                println!(
                    "Offline contract gate for the PT-BR-first security bulletin pages (#2716)."
                );
                return Ok(ExitCode::SUCCESS);
            }
            other => {
                eprintln!("{USAGE}");
                eprintln!("check-security-pages: error: unrecognized arguments: {other}");
                return Ok(ExitCode::from(2));
            }
        }
    }
    if self_test_flag {
        return Ok(if self_test()? {
            ExitCode::SUCCESS
        } else {
            ExitCode::FAILURE
        });
    }

    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let files = html_files(&root);
    let mut errors: Vec<String> = Vec::new();
    let catalogs = check_catalogs(&root, &mut errors);
    check_pages(&root, &files, &mut errors, &catalogs);
    check_styles(&root, &mut errors)?;
    check_loader(&root, &mut errors)?;

    if !errors.is_empty() {
        println!("FAIL: {} problem(s)", errors.len());
        for error in &errors {
            println!("  - {error}");
        }
        Ok(ExitCode::from(1))
    } else {
        let key_count = catalogs
            .get(AUTHORITATIVE)
            .or_else(|| catalogs.values().next())
            .map(|data| data.len())
            .unwrap_or(0);
        println!(
            "OK: {} catalogues / {key_count} keys, {} pages, skip link, one h1, sequential headings, details/summary, authoritative marker, contact link, contrast and focus",
            catalogs.len(),
            files.len()
        );
        Ok(ExitCode::SUCCESS)
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(code) => code,
        Err(error) => {
            eprintln!("check-security-pages: {error}");
            ExitCode::from(1)
        }
    }
}
