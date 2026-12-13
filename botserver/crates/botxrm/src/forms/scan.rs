//! Deterministic HTML form introspection.
//!
//! `scan_html` is pure and browser-free: it parses saved/rendered HTML with
//! `scraper`, returns the visible fillable controls and never talks to a page.
//! `fetch_html` is only used by the API when the caller sends a URL instead of
//! HTML; it applies a small SSRF guard and a size/time bound.

use std::collections::HashMap;
use std::net::ToSocketAddrs;

use scraper::{ElementRef, Html, Selector};
use serde::{Deserialize, Serialize};

use crate::forms::{gates, map};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FieldOption {
    pub value: String,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Field {
    pub tag: String,
    #[serde(rename = "type")]
    pub field_type: String,
    pub name: String,
    pub id: String,
    pub selector: String,
    pub label: String,
    pub placeholder: String,
    pub required: bool,
    pub options: Vec<FieldOption>,
    pub accept: String,
    #[serde(default)]
    pub canonical: Option<String>,
    #[serde(default)]
    pub gate: Option<String>,
}

fn text_of(el: &ElementRef<'_>) -> String {
    let joined = el.text().collect::<Vec<_>>().join(" ");
    joined.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn attr(el: &ElementRef<'_>, name: &str) -> String {
    el.value().attr(name).unwrap_or("").trim().to_string()
}

fn escape_attr(value: &str) -> String {
    value.replace('\\', "\\\\").replace('"', "\\\"")
}

fn css_escape_id(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for character in value.chars() {
        if character.is_ascii_alphanumeric() || matches!(character, '-' | '_' | ':') {
            out.push(character);
        } else {
            out.push('\\');
            out.push(character);
        }
    }
    out
}

fn is_hidden(el: &ElementRef<'_>) -> bool {
    if el.value().attr("hidden").is_some() || attr(el, "aria-hidden") == "true" {
        return true;
    }
    let style = attr(el, "style").to_ascii_lowercase().replace(' ', "");
    style.contains("display:none") || style.contains("visibility:hidden")
}

fn is_excluded_type(input_type: &str) -> bool {
    matches!(
        input_type.to_ascii_lowercase().as_str(),
        "hidden" | "submit" | "button" | "reset" | "image"
    )
}

fn selector_path(el: &ElementRef<'_>) -> String {
    let id = attr(el, "id");
    if !id.is_empty() {
        return format!("#{}", css_escape_id(&id));
    }
    let name = attr(el, "name");
    let tag = el.value().name().to_string();
    if !name.is_empty() {
        return format!("{tag}[name=\"{}\"]", escape_attr(&name));
    }

    let mut parts: Vec<String> = Vec::new();
    let mut current = Some(el.clone());
    while let Some(node) = current {
        let tag = node.value().name().to_string();
        if tag == "html" || tag == "body" {
            break;
        }
        let mut index = 1usize;
        let mut sibling = node.prev_sibling();
        while let Some(candidate) = sibling {
            if let Some(element) = ElementRef::wrap(candidate.clone()) {
                if element.value().name() == tag.as_str() {
                    index += 1;
                }
            }
            sibling = candidate.prev_sibling();
        }
        parts.push(format!("{tag}:nth-of-type({index})"));
        if parts.len() >= 6 {
            break;
        }
        current = node.parent().and_then(ElementRef::wrap);
    }
    parts.reverse();
    parts.join(" > ")
}

fn closest_label(el: &ElementRef<'_>) -> String {
    let mut current = el.parent().and_then(ElementRef::wrap);
    while let Some(element) = current {
        if element.value().name() == "label" {
            let text = text_of(&element);
            if !text.is_empty() {
                return text;
            }
        }
        current = element.parent().and_then(ElementRef::wrap);
    }
    String::new()
}

fn previous_text(el: &ElementRef<'_>) -> String {
    let mut sibling = el.prev_sibling();
    while let Some(node) = sibling {
        if let Some(element) = ElementRef::wrap(node.clone()) {
            let text = text_of(&element);
            if !text.is_empty() {
                return text;
            }
        }
        sibling = node.prev_sibling();
    }
    String::new()
}

fn label_of(
    el: &ElementRef<'_>,
    id_text: &HashMap<String, String>,
    label_for: &HashMap<String, String>,
) -> String {
    let id = attr(el, "id");
    if let Some(label) = label_for.get(&id) {
        if !label.is_empty() {
            return label.clone();
        }
    }
    let aria = attr(el, "aria-label");
    if !aria.is_empty() {
        return aria;
    }
    let labelled_by = attr(el, "aria-labelledby");
    if !labelled_by.is_empty() {
        let mut parts: Vec<String> = Vec::new();
        for key in labelled_by.split_whitespace() {
            if let Some(value) = id_text.get(key) {
                if !value.is_empty() {
                    parts.push(value.clone());
                }
            }
        }
        if !parts.is_empty() {
            return parts.join(" ");
        }
    }
    let placeholder = attr(el, "placeholder");
    if !placeholder.is_empty() {
        return placeholder;
    }
    let wrapped = closest_label(el);
    if !wrapped.is_empty() {
        return wrapped;
    }
    previous_text(el)
}

fn build_field(
    el: &ElementRef<'_>,
    id_text: &HashMap<String, String>,
    label_for: &HashMap<String, String>,
) -> Option<Field> {
    let tag = el.value().name().to_ascii_lowercase();
    let contenteditable = attr(el, "contenteditable") == "true";
    if !matches!(tag.as_str(), "input" | "select" | "textarea") && !contenteditable {
        return None;
    }
    if is_hidden(el) {
        return None;
    }

    let field_type = if tag == "select" {
        "select".to_string()
    } else if tag == "textarea" {
        "textarea".to_string()
    } else if contenteditable && tag != "input" {
        "contenteditable".to_string()
    } else {
        let kind = attr(el, "type");
        if kind.is_empty() {
            "text".to_string()
        } else {
            kind.to_ascii_lowercase()
        }
    };
    if tag == "input" && is_excluded_type(&field_type) {
        return None;
    }

    let required = el.value().attr("required").is_some() || attr(el, "aria-required") == "true";
    let mut options = Vec::new();
    if tag == "select" {
        if let Ok(selector) = Selector::parse("option") {
            for option in el.select(&selector) {
                options.push(FieldOption {
                    value: attr(&option, "value"),
                    text: text_of(&option),
                });
            }
        }
    }

    let mut field = Field {
        tag,
        field_type,
        name: attr(el, "name"),
        id: attr(el, "id"),
        selector: selector_path(el),
        label: label_of(el, id_text, label_for),
        placeholder: attr(el, "placeholder"),
        required,
        options,
        accept: attr(el, "accept"),
        canonical: None,
        gate: None,
    };
    field.canonical = map::canonical_for_field(&field).map(str::to_string);
    field.gate = gates::gate_for_field(&field).map(str::to_string);
    Some(field)
}

fn selector(pattern: &str) -> Option<Selector> {
    match Selector::parse(pattern) {
        Ok(selector) => Some(selector),
        Err(error) => {
            log::warn!("XRM form scan selector '{pattern}' is invalid: {error:?}");
            None
        }
    }
}

/// Scan saved/rendered HTML and return every visible fillable control.
pub fn scan_html(html: &str) -> Vec<Field> {
    let document = Html::parse_document(html);
    let mut id_text: HashMap<String, String> = HashMap::new();
    if let Some(elements) = selector("[id]") {
        for el in document.select(&elements) {
            let id = attr(&el, "id");
            if !id.is_empty() {
                id_text.entry(id).or_insert_with(|| text_of(&el));
            }
        }
    }
    let mut label_for: HashMap<String, String> = HashMap::new();
    if let Some(labels) = selector("label[for]") {
        for el in document.select(&labels) {
            let target = attr(&el, "for");
            if !target.is_empty() {
                label_for.entry(target).or_insert_with(|| text_of(&el));
            }
        }
    }

    let mut fields = Vec::new();
    if let Some(controls) = selector("input, select, textarea, [contenteditable]") {
        for el in document.select(&controls) {
            if let Some(field) = build_field(&el, &id_text, &label_for) {
                fields.push(field);
            }
        }
    }
    fields
}

/// Selector for the form's primary submit control.
///
/// The autopilot never clicks it: the executor returns it so a reviewer can
/// submit in the visible Browser tab after an explicit confirmation. Only an
/// explicit `submit` control is used, never a generic button, so a "Cancel" or
/// navigation button can never be mistaken for submission.
pub fn submit_selector(html: &str) -> Option<String> {
    let document = Html::parse_document(html);
    for pattern in ["button[type=\"submit\"]", "input[type=\"submit\"]"] {
        let Some(selector) = selector(pattern) else {
            continue;
        };
        if let Some(element) = document.select(&selector).next() {
            return Some(selector_path(&element));
        }
    }
    None
}

fn private_host(host: &str) -> bool {
    let host = host
        .trim_matches(|character| character == '[' || character == ']')
        .to_ascii_lowercase();
    if host == "localhost"
        || host == "::1"
        || host.ends_with(".local")
        || host.ends_with(".internal")
    {
        return true;
    }
    if host.starts_with("127.")
        || host.starts_with("10.")
        || host.starts_with("192.168.")
        || host.starts_with("169.254.")
        || host.starts_with("0.")
    {
        return true;
    }
    if let Some(rest) = host.strip_prefix("172.") {
        if let Some(second) = rest.split('.').next().and_then(|v| v.parse::<u8>().ok()) {
            return (16..=31).contains(&second);
        }
    }
    false
}

fn bound_body(body: String) -> String {
    if body.len() <= 2_000_000 {
        return body;
    }
    let mut cut = 2_000_000;
    while cut > 0 && !body.is_char_boundary(cut) {
        cut -= 1;
    }
    body[..cut].to_string()
}

/// Fallback for servers whose compressed body reqwest cannot decode.
async fn curl_html(url: &str) -> Result<String, String> {
    let url = url.to_string();
    tokio::task::spawn_blocking(move || {
        let output = std::process::Command::new("curl")
            .args([
                "-sS",
                "-L",
                "--max-time",
                "20",
                "--max-filesize",
                "2000000",
                "-A",
                "GeneralBots-XRM/1.0 (form scan)",
                "--proto",
                "=http,https",
                url.as_str(),
            ])
            .output()
            .map_err(|_| "could not fetch URL".to_string())?;
        if !output.status.success() {
            log::warn!("XRM form curl fallback failed: {:?}", output.status);
            return Err("could not fetch URL".to_string());
        }
        Ok(bound_body(
            String::from_utf8_lossy(&output.stdout).to_string(),
        ))
    })
    .await
    .map_err(|_| "could not fetch URL".to_string())?
}

/// Fetch a URL for scanning. Only public HTTP(S) hosts; bounded time and size.
pub async fn fetch_html(url: &str) -> Result<String, String> {
    let parsed = reqwest::Url::parse(url).map_err(|_| "invalid URL".to_string())?;
    if parsed.scheme() != "http" && parsed.scheme() != "https" {
        return Err("only http(s) URLs can be scanned".to_string());
    }
    match parsed.host_str() {
        Some(host) if !private_host(host) => {}
        _ => return Err("URL host is not allowed".to_string()),
    }
    let host = parsed
        .host_str()
        .ok_or_else(|| "URL host is not allowed".to_string())?
        .to_string();
    let port = parsed
        .port_or_known_default()
        .ok_or_else(|| "invalid URL port".to_string())?;
    let mut builder = reqwest::Client::builder().timeout(std::time::Duration::from_secs(15));
    if let Ok(mut addrs) = (host.as_str(), port).to_socket_addrs() {
        if let Some(addr) = addrs.find(|addr| addr.is_ipv4()) {
            builder = builder.resolve(&host, addr);
        }
    }
    let client = builder
        .build()
        .map_err(|_| "could not build HTTP client".to_string())?;
    let mut attempt = 0u32;
    let response = loop {
        attempt += 1;
        match client
            .get(parsed.clone())
            .header("user-agent", "GeneralBots-XRM/1.0 (form scan)")
            .send()
            .await
        {
            Ok(response) => break response,
            Err(error) => {
                log::warn!("XRM form fetch failed (attempt {attempt}): {error:?}");
                if attempt >= 3 {
                    return curl_html(url).await;
                }
                tokio::time::sleep(std::time::Duration::from_millis(300 * u64::from(attempt)))
                    .await;
            }
        }
    };
    if !response.status().is_success() {
        return Err(format!("fetch failed with HTTP {}", response.status()));
    }
    if response.content_length().unwrap_or(0) > 2_000_000 {
        return Err("page is too large to scan".to_string());
    }
    let body = match response.text().await {
        Ok(body) => body,
        Err(error) => {
            log::warn!("XRM form body read failed: {error}; using curl fallback");
            return curl_html(url).await;
        }
    };
    Ok(bound_body(body))
}
