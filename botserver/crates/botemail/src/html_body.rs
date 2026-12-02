//! Allowlist sanitizer for stored HTML mail bodies (#3075 D5).
//!
//! The message pane rendered `body_html` through
//! `botsecurity_core::validation::sanitize_html`, which escapes every tag, so a
//! real message showed `<p>` and its tracking pixel as literal text. A body is
//! markup and has to reach the pane as markup — but never unsanitized: script,
//! style, frames, forms and every attribute that can execute code or load a
//! remote asset are removed here, and only an allowlist of formatting
//! elements survives. The browser-side `GBMailSanitize` policy keeps running as
//! a second line of defence.

/// Elements kept in a message body. Everything else is unwrapped (its text is
/// kept) or dropped together with its content (see `DROP_WITH_CONTENT`).
const ALLOWED_TAGS: &[&str] = &[
    "a", "b", "blockquote", "br", "caption", "code", "col", "colgroup", "dd", "div", "dl", "dt",
    "em", "h1", "h2", "h3", "h4", "h5", "h6", "hr", "i", "li", "ol", "p", "pre", "q", "s",
    "small", "span", "strike", "strong", "sub", "sup", "table", "tbody", "td", "tfoot", "th",
    "thead", "tr", "u", "ul", "wbr",
];

/// Elements with no closing tag.
const VOID_TAGS: &[&str] = &["br", "col", "hr", "wbr"];

/// Elements whose content is never safe or useful in a read-only pane.
const DROP_WITH_CONTENT: &[&str] = &[
    "applet", "audio", "base", "embed", "frame", "frameset", "head", "iframe", "math", "noscript",
    "object", "script", "style", "svg", "template", "textarea", "title", "video",
];

/// How many characters of an attribute value are kept.
const ATTRIBUTE_LIMIT: usize = 2048;

/// Renders a stored HTML body as balanced, sanitized markup.
pub fn sanitize(html: &str) -> String {
    let bytes = html.as_bytes();
    let mut out = String::with_capacity(html.len());
    let mut open: Vec<String> = Vec::new();
    let mut index = 0usize;

    while index < bytes.len() {
        if bytes[index] != b'<' {
            let start = index;
            while index < bytes.len() && bytes[index] != b'<' {
                index += 1;
            }
            if let Some(text) = html.get(start..index) {
                out.push_str(text);
            }
            continue;
        }
        let rest = match html.get(index..) {
            Some(value) => value,
            None => break,
        };
        if rest.starts_with("<!--") {
            index = match rest.find("-->") {
                Some(offset) => index + offset + 3,
                None => bytes.len(),
            };
            continue;
        }
        let end = match tag_end(bytes, index) {
            Some(value) => value,
            None => {
                out.push_str("&lt;");
                index += 1;
                continue;
            }
        };
        let raw = html.get(index + 1..end).unwrap_or_default();
        index = end + 1;

        let tag = raw.trim();
        if tag.is_empty() || tag.starts_with('!') || tag.starts_with('?') {
            continue;
        }
        let closing = tag.starts_with('/');
        let body = tag.trim_start_matches('/').trim();
        let self_closing = body.ends_with('/');
        let name = tag_name(body);
        if name.is_empty() {
            continue;
        }
        if DROP_WITH_CONTENT.contains(&name.as_str()) {
            if !closing && !self_closing {
                index = skip_element(html, index, &name);
            }
            continue;
        }
        if !ALLOWED_TAGS.contains(&name.as_str()) {
            continue;
        }
        if closing {
            if let Some(position) = open.iter().rposition(|element| element == &name) {
                while open.len() > position {
                    if let Some(element) = open.pop() {
                        out.push_str("</");
                        out.push_str(&element);
                        out.push('>');
                    }
                }
            }
            continue;
        }

        out.push('<');
        out.push_str(&name);
        out.push_str(&attributes(&name, body));
        out.push('>');
        if !VOID_TAGS.contains(&name.as_str()) && !self_closing {
            open.push(name);
        }
    }

    while let Some(element) = open.pop() {
        out.push_str("</");
        out.push_str(&element);
        out.push('>');
    }
    out
}

/// Position of the `>` that closes the tag starting at `start`, ignoring the
/// ones inside quoted attribute values. `None` means the input is malformed and
/// the `<` must be treated as text.
fn tag_end(bytes: &[u8], start: usize) -> Option<usize> {
    let mut quote: Option<u8> = None;
    let mut index = start + 1;
    while index < bytes.len() {
        let byte = bytes[index];
        match quote {
            Some(mark) => {
                if byte == mark {
                    quote = None;
                }
            }
            None => match byte {
                b'"' | b'\'' => quote = Some(byte),
                b'>' => return Some(index),
                b'<' => return None,
                _ => {}
            },
        }
        index += 1;
    }
    None
}

/// Index just past the closing tag of `name`, so a dropped element takes its
/// content with it.
fn skip_element(html: &str, from: usize, name: &str) -> usize {
    if from >= html.len() {
        return html.len();
    }
    let lowered = html.to_ascii_lowercase();
    let needle = format!("</{name}");
    let tail = match lowered.get(from..) {
        Some(value) => value,
        None => return html.len(),
    };
    match tail.find(&needle) {
        Some(offset) => {
            let at = from + offset;
            match tag_end(html.as_bytes(), at) {
                Some(end) => end + 1,
                None => html.len(),
            }
        }
        None => html.len(),
    }
}

fn tag_name(body: &str) -> String {
    let mut name = String::new();
    for character in body.chars() {
        if character.is_ascii_alphanumeric() || character == '-' {
            name.push(character.to_ascii_lowercase());
        } else {
            break;
        }
    }
    name
}

fn is_attribute_char(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b':' | b'.')
}

/// Rebuilds the opening tag with only the attributes the allowlist accepts.
fn attributes(tag: &str, body: &str) -> String {
    let bytes = body.as_bytes();
    let mut index = 0;
    while index < bytes.len() && (bytes[index].is_ascii_alphanumeric() || bytes[index] == b'-') {
        index += 1;
    }

    let mut out = String::new();
    while index < bytes.len() {
        while index < bytes.len() && (bytes[index].is_ascii_whitespace() || bytes[index] == b'/') {
            index += 1;
        }
        if index >= bytes.len() {
            break;
        }
        let name_start = index;
        while index < bytes.len() && is_attribute_char(bytes[index]) {
            index += 1;
        }
        let attribute = body
            .get(name_start..index)
            .unwrap_or_default()
            .to_ascii_lowercase();
        while index < bytes.len() && bytes[index].is_ascii_whitespace() {
            index += 1;
        }

        let mut value = String::new();
        if index < bytes.len() && bytes[index] == b'=' {
            index += 1;
            while index < bytes.len() && bytes[index].is_ascii_whitespace() {
                index += 1;
            }
            if index < bytes.len() && (bytes[index] == b'"' || bytes[index] == b'\'') {
                let quote = bytes[index];
                index += 1;
                let start = index;
                while index < bytes.len() && bytes[index] != quote {
                    index += 1;
                }
                value = body.get(start..index).unwrap_or_default().to_string();
                if index < bytes.len() {
                    index += 1;
                }
            } else {
                let start = index;
                while index < bytes.len() && !bytes[index].is_ascii_whitespace() && bytes[index] != b'/'
                {
                    index += 1;
                }
                value = body.get(start..index).unwrap_or_default().to_string();
            }
        }

        if attribute.is_empty() {
            index += 1;
            continue;
        }
        if let Some(rendered) = allowed_attribute(tag, &attribute, &value) {
            out.push_str(&rendered);
        }
    }
    out
}

fn allowed_attribute(tag: &str, attribute: &str, value: &str) -> Option<String> {
    match attribute {
        "title" => Some(format!(" title=\"{}\"", escape_attribute(&limit(value, 200)))),
        "colspan" | "rowspan" if tag == "td" || tag == "th" => {
            if !value.is_empty() && value.len() <= 3 && value.bytes().all(|b| b.is_ascii_digit()) {
                Some(format!(" {attribute}=\"{value}\""))
            } else {
                None
            }
        }
        "href" if tag == "a" => safe_href(value).map(|href| {
            format!(
                " href=\"{}\" rel=\"noopener noreferrer\" target=\"_blank\"",
                escape_attribute(&href)
            )
        }),
        _ => None,
    }
}

/// Keeps only absolute `http(s)`, `mailto:` and in-page links. Relative,
/// protocol-relative, `javascript:` and `data:` values are dropped.
fn safe_href(value: &str) -> Option<String> {
    let decoded = decode_entities(value);
    let cleaned: String = decoded
        .chars()
        .filter(|character| !character.is_control() && !character.is_whitespace())
        .collect();
    let lowered = cleaned.to_ascii_lowercase();
    let allowed = lowered.starts_with("http://")
        || lowered.starts_with("https://")
        || lowered.starts_with("mailto:")
        || lowered.starts_with('#');
    if !allowed {
        return None;
    }
    Some(limit(&cleaned, ATTRIBUTE_LIMIT))
}

/// Decodes the entities that can hide a scheme (`&#106;`, `&#x6a;`,
/// `&colon;`), leaving anything unrecognised untouched.
fn decode_entities(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut rest = value;
    while let Some(position) = rest.find('&') {
        out.push_str(rest.get(..position).unwrap_or_default());
        let tail = rest.get(position..).unwrap_or_default();
        if let Some(semicolon) = tail.find(';') {
            let entity = tail.get(1..semicolon).unwrap_or_default();
            let decoded = if let Some(hex) = entity
                .strip_prefix("#x")
                .or_else(|| entity.strip_prefix("#X"))
            {
                u32::from_str_radix(hex, 16).ok().and_then(char::from_u32)
            } else if let Some(decimal) = entity.strip_prefix('#') {
                decimal.parse::<u32>().ok().and_then(char::from_u32)
            } else {
                match entity.to_ascii_lowercase().as_str() {
                    "colon" => Some(':'),
                    "sol" => Some('/'),
                    "amp" => Some('&'),
                    _ => None,
                }
            };
            if let Some(character) = decoded {
                if semicolon <= 12 {
                    out.push(character);
                    rest = tail.get(semicolon + 1..).unwrap_or_default();
                    continue;
                }
            }
        }
        out.push('&');
        rest = tail.get(1..).unwrap_or_default();
    }
    out.push_str(rest);
    out
}

fn escape_attribute(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#x27;")
}

fn limit(value: &str, maximum: usize) -> String {
    value.chars().take(maximum).collect()
}

#[cfg(test)]
mod tests {
    use super::sanitize;

    #[test]
    fn keeps_formatting_and_text() {
        assert_eq!(
            sanitize("<p>Hello <strong>world</strong></p>"),
            "<p>Hello <strong>world</strong></p>"
        );
    }

    #[test]
    fn drops_tracking_pixels_and_remote_assets() {
        let output = sanitize("<p>Hi</p><img src=\"https://tracking.example/open?m=1\">");
        assert_eq!(output, "<p>Hi</p>");
    }

    #[test]
    fn drops_scripts_styles_and_handlers() {
        let output = sanitize(
            "<script>alert(1)</script><style>p{color:red}</style><p onclick=\"x()\">ok</p>",
        );
        assert_eq!(output, "<p>ok</p>");
    }

    #[test]
    fn drops_javascript_and_obfuscated_schemes() {
        assert_eq!(sanitize("<a href=\"javascript:alert(1)\">x</a>"), "<a>x</a>");
        assert_eq!(
            sanitize("<a href=\"java&#115;cript:alert(1)\">x</a>"),
            "<a>x</a>"
        );
        assert_eq!(
            sanitize("<a href=\"https://example.com/a\">x</a>"),
            "<a href=\"https://example.com/a\" rel=\"noopener noreferrer\" target=\"_blank\">x</a>"
        );
    }

    #[test]
    fn closes_unbalanced_markup() {
        assert_eq!(sanitize("<div><p>open"), "<div><p>open</p></div>");
    }

    #[test]
    fn keeps_entities_and_escapes_stray_angles() {
        assert_eq!(sanitize("a &amp; b < c"), "a &amp; b &lt; c");
    }

    #[test]
    fn drops_table_style_attributes_but_keeps_spans() {
        assert_eq!(
            sanitize("<table><tr><td colspan=\"2\" style=\"x\">c</td></tr></table>"),
            "<table><tr><td colspan=\"2\">c</td></tr></table>"
        );
    }
}
