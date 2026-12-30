use chrono::{DateTime, Utc};

pub fn format_document_list_item(id: &str, title: &str, time: &str, is_new: bool) -> String {
    let mut html = String::new();
    let new_class = if is_new { " new-item" } else { "" };

    html.push_str("<div class=\"paper-item");
    html.push_str(new_class);
    html.push_str("\" role=\"button\" tabindex=\"0\" data-paper-open=\"1\" data-id=\"");
    html.push_str(&html_escape(id));
    html.push_str("\"><div class=\"paper-item-icon\" aria-hidden=\"true\">📄</div>");
    html.push_str("<div class=\"paper-item-info\">");
    html.push_str("<span class=\"paper-item-title\">");
    html.push_str(&html_escape(title));
    html.push_str("</span>");
    html.push_str("<span class=\"paper-item-time\">");
    html.push_str(&html_escape(time));
    html.push_str("</span>");
    html.push_str("</div>");
    html.push_str("</div>");
    html
}

pub fn format_document_content(title: &str, content: &str) -> String {
    format_document_content_with_id("", title, content)
}

/// Render an opened document together with the id it was loaded under, so a
/// later save or export writes back to that object instead of minting a new id.
pub fn format_document_content_with_id(id: &str, title: &str, content: &str) -> String {
    let mut html = String::new();
    html.push_str("<div class=\"paper-editor\" data-title=\"");
    html.push_str(&html_escape(title));
    if !id.is_empty() {
        html.push_str("\" data-note-id=\"");
        html.push_str(&html_escape(id));
    }
    html.push_str("\"><div class=\"paper-title\" contenteditable=\"true\" data-placeholder=\"Untitled\">");
    html.push_str(&html_escape(title));
    html.push_str("</div><div class=\"paper-body\" contenteditable=\"true\">");
    if content.trim().is_empty() {
        html.push_str("<p data-placeholder=\"Start writing...\"></p>");
    } else {
        html.push_str(&document_to_html(content));
    }
    html.push_str("</div></div>");
    html
}

pub fn format_ai_response(content: &str) -> String {
    let mut html = String::new();
    html.push_str("<div class=\"ai-response\"><div class=\"ai-response-header\">");
    html.push_str("<span class=\"ai-icon\"></span><span>AI Response</span></div>");
    html.push_str("<div class=\"ai-response-content\">");
    html.push_str(&html_escape(content));
    html.push_str("</div><div class=\"ai-response-actions\">");
    html.push_str("<button class=\"btn-copy\" onclick=\"copyAiResponse(this)\">Copy</button>");
    html.push_str("<button class=\"btn-insert\" onclick=\"insertAiResponse(this)\">Insert</button>");
    html.push_str("<button class=\"btn-replace\" onclick=\"replaceWithAiResponse(this)\">Replace</button>");
    html.push_str("</div></div>");
    html
}

pub fn format_error(message: &str) -> String {
    let mut html = String::new();
    html.push_str("<div class=\"error-message\"><span class=\"error-icon\"></span><span>");
    html.push_str(&html_escape(message));
    html.push_str("</span></div>");
    html
}

pub fn format_relative_time(time: DateTime<Utc>) -> String {
    let now = Utc::now();
    let duration = now.signed_duration_since(time);

    if duration.num_seconds() < 60 {
        "just now".to_string()
    } else if duration.num_minutes() < 60 {
        format!("{}m ago", duration.num_minutes())
    } else if duration.num_hours() < 24 {
        format!("{}h ago", duration.num_hours())
    } else if duration.num_days() < 7 {
        format!("{}d ago", duration.num_days())
    } else {
        time.format("%b %d").to_string()
    }
}

pub fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

/// True when `content` contains a real HTML tag anywhere in the payload.
/// Rich editor documents can start with a bare text node followed by markup
/// (`Heading<div>...</div>`), while genuinely plain text such as `2 < 3`
/// stays on the escaping/Markdown path.
pub fn looks_like_html(content: &str) -> bool {
    let bytes = content.as_bytes();
    let mut index = 0;
    while index < bytes.len() {
        let Some(offset) = bytes[index..].iter().position(|byte| *byte == b'<') else {
            return false;
        };
        let start = index + offset;
        let mut cursor = start + 1;
        if cursor < bytes.len() && bytes[cursor] == b'/' {
            cursor += 1;
        }
        if cursor >= bytes.len() || !bytes[cursor].is_ascii_alphabetic() {
            index = start + 1;
            continue;
        }
        cursor += 1;
        while cursor < bytes.len()
            && (bytes[cursor].is_ascii_alphanumeric() || matches!(bytes[cursor], b'-' | b':'))
        {
            cursor += 1;
        }
        if cursor >= bytes.len() {
            return false;
        }
        let boundary = bytes[cursor];
        if !matches!(boundary, b'>' | b'/' | b' ' | b'\t' | b'\n' | b'\r') {
            index = start + 1;
            continue;
        }
        if boundary == b'>' || bytes[cursor + 1..].contains(&b'>') {
            return true;
        }
        index = start + 1;
    }
    false
}

pub fn document_to_html(content: &str) -> String {
    if looks_like_html(content) {
        content.to_string()
    } else {
        markdown_to_html(content)
    }
}

pub fn markdown_to_html(markdown: &str) -> String {
    let mut html = String::new();
    let mut list_tag: Option<&'static str> = None;
    let mut in_code_block = false;

    fn close_list(html: &mut String, list_tag: &mut Option<&'static str>) {
        if let Some(tag) = list_tag.take() {
            html.push_str("</");
            html.push_str(tag);
            html.push('>');
        }
    }

    for line in markdown.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("```") {
            if in_code_block {
                html.push_str("</code></pre>");
                in_code_block = false;
            } else {
                close_list(&mut html, &mut list_tag);
                html.push_str("<pre><code>");
                in_code_block = true;
            }
            continue;
        }
        if in_code_block {
            html.push_str(&html_escape(line));
            html.push('\n');
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("### ") {
            close_list(&mut html, &mut list_tag);
            html.push_str("<h3>");
            html.push_str(&format_inline_markdown(rest));
            html.push_str("</h3>");
        } else if let Some(rest) = trimmed.strip_prefix("## ") {
            close_list(&mut html, &mut list_tag);
            html.push_str("<h2>");
            html.push_str(&format_inline_markdown(rest));
            html.push_str("</h2>");
        } else if let Some(rest) = trimmed.strip_prefix("# ") {
            close_list(&mut html, &mut list_tag);
            html.push_str("<h1>");
            html.push_str(&format_inline_markdown(rest));
            html.push_str("</h1>");
        } else if let Some(rest) = trimmed.strip_prefix("- [ ] ") {
            if list_tag != Some("ul") {
                close_list(&mut html, &mut list_tag);
                html.push_str("<ul class=\"todo-list\">");
                list_tag = Some("ul");
            }
            html.push_str("<li><input type=\"checkbox\"> ");
            html.push_str(&html_escape(rest));
            html.push_str("</li>");
        } else if let Some(rest) = trimmed.strip_prefix("- [x] ") {
            if list_tag != Some("ul") {
                close_list(&mut html, &mut list_tag);
                html.push_str("<ul class=\"todo-list\">");
                list_tag = Some("ul");
            }
            html.push_str("<li><input type=\"checkbox\" checked> ");
            html.push_str(&html_escape(rest));
            html.push_str("</li>");
        } else if let Some(rest) = trimmed.strip_prefix("- ").or_else(|| trimmed.strip_prefix("* ")) {
            if list_tag != Some("ul") {
                close_list(&mut html, &mut list_tag);
                html.push_str("<ul>");
                list_tag = Some("ul");
            }
            html.push_str("<li>");
            html.push_str(&format_inline_markdown(rest));
            html.push_str("</li>");
        } else if let Some(pos) = ordered_marker(trimmed) {
            if list_tag != Some("ol") {
                close_list(&mut html, &mut list_tag);
                html.push_str("<ol>");
                list_tag = Some("ol");
            }
            html.push_str("<li>");
            html.push_str(&format_inline_markdown(&trimmed[pos..]));
            html.push_str("</li>");
        } else if trimmed.starts_with('>') {
            close_list(&mut html, &mut list_tag);
            html.push_str("<blockquote><p>");
            html.push_str(&format_inline_markdown(trimmed.trim_start_matches('>').trim()));
            html.push_str("</p></blockquote>");
        } else if trimmed.is_empty() {
            close_list(&mut html, &mut list_tag);
            html.push_str("<br>");
        } else {
            close_list(&mut html, &mut list_tag);
            html.push_str("<p>");
            html.push_str(&format_inline_markdown(trimmed));
            html.push_str("</p>");
        }
    }
    close_list(&mut html, &mut list_tag);
    if in_code_block {
        html.push_str("</code></pre>");
    }
    html
}

fn ordered_marker(trimmed: &str) -> Option<usize> {
    let digit_count = trimmed
        .chars()
        .take_while(|ch| ch.is_ascii_digit())
        .count();
    if digit_count == 0 {
        return None;
    }
    let rest = trimmed[digit_count..].strip_prefix(". ")?;
    let consumed = trimmed.len() - rest.len();
    Some(consumed)
}

fn format_inline_markdown(text: &str) -> String {
    let escaped = html_escape(text);
    let mut out = String::new();
    let mut rest = escaped.as_str();
    while !rest.is_empty() {
        if let Some(after) = rest.strip_prefix("**") {
            if let Some(end) = after.find("**") {
                out.push_str("<strong>");
                out.push_str(&after[..end]);
                out.push_str("</strong>");
                rest = &after[end + 2..];
                continue;
            }
        }
        if let Some(after) = rest.strip_prefix("__") {
            if let Some(end) = after.find("__") {
                out.push_str("<strong>");
                out.push_str(&after[..end]);
                out.push_str("</strong>");
                rest = &after[end + 2..];
                continue;
            }
        }
        if let Some(after) = rest.strip_prefix('*') {
            if let Some(end) = after.find('*') {
                out.push_str("<em>");
                out.push_str(&after[..end]);
                out.push_str("</em>");
                rest = &after[end + 1..];
                continue;
            }
        }
        if let Some(after) = rest.strip_prefix('`') {
            if let Some(end) = after.find('`') {
                out.push_str("<code>");
                out.push_str(&after[..end]);
                out.push_str("</code>");
                rest = &after[end + 1..];
                continue;
            }
        }
        if let Some(ch) = rest.chars().next() {
            out.push(ch);
            rest = &rest[ch.len_utf8()..];
        } else {
            break;
        }
    }
    out
}

pub fn strip_markdown(markdown: &str) -> String {
    let mut result = String::new();
    for line in markdown.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("```") {
            continue;
        }
        let content = if let Some(rest) = trimmed.strip_prefix("### ") {
            rest
        } else if let Some(rest) = trimmed.strip_prefix("## ") {
            rest
        } else if let Some(rest) = trimmed.strip_prefix("# ") {
            rest
        } else if let Some(rest) = trimmed.strip_prefix("- [ ] ") {
            rest
        } else if let Some(rest) = trimmed.strip_prefix("- [x] ") {
            rest
        } else if let Some(rest) = trimmed.strip_prefix("- ").or_else(|| trimmed.strip_prefix("* ")) {
            rest
        } else if let Some(pos) = ordered_marker(trimmed) {
            &trimmed[pos..]
        } else {
            trimmed
        };
        let clean = content.replace("**", "").replace("__", "").replace(['*', '_', '`'], "");
        result.push_str(&clean);
        result.push('\n');
    }
    result
}

fn decode_basic_entities(text: &str) -> String {
    text.replace("&nbsp;", " ")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
}

/// Plain text for an HTML editor document. Block elements become line breaks
/// and tags are removed; markdown input is reported unchanged as plain text.
pub fn html_to_text(html: &str) -> String {
    let mut out = String::new();
    let mut chars = html.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '<' {
            let mut tag = String::new();
            for next in chars.by_ref() {
                if next == '>' {
                    break;
                }
                tag.push(next);
            }
            let lower = tag.trim_start_matches('/').to_lowercase();
            let name = lower.split_whitespace().next().unwrap_or("");
            if matches!(name, "p" | "div" | "li" | "tr" | "h1" | "h2" | "h3" | "h4" | "blockquote" | "pre") {
                out.push('\n');
                if name == "li" {
                    out.push_str("- ");
                }
            } else if name == "br" {
                out.push('\n');
            }
            continue;
        }
        out.push(ch);
    }
    decode_basic_entities(&out)
}

/// Text extracted from either an HTML editor document or Markdown.
pub fn strip_document_text(content: &str) -> String {
    if looks_like_html(content) {
        html_to_text(content)
    } else {
        strip_markdown(content)
    }
}

/// Convert a stored HTML editor document to Markdown for `.md` export.
pub fn html_to_markdown(html: &str) -> String {
    let mut text = html.to_string();
    for (tag, marker) in [
        ("<h1>", "# "),
        ("<h2>", "## "),
        ("<h3>", "### "),
        ("<strong>", "**"),
        ("</strong>", "**"),
        ("<b>", "**"),
        ("</b>", "**"),
        ("<em>", "*"),
        ("</em>", "*"),
        ("<i>", "*"),
        ("</i>", "*"),
        ("<code>", "`"),
        ("</code>", "`"),
        ("<li>", "- "),
    ] {
        text = text.replace(tag, marker);
    }
    for tag in ["</h1>", "</h2>", "</h3>", "</p>", "</div>", "</li>", "</tr>", "</blockquote>", "</pre>", "<p>", "<div>", "<br>", "<br/>", "<br />"] {
        text = text.replace(tag, "\n");
    }
    let plain = html_to_text_tags_only(&text);
    plain
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

fn html_to_text_tags_only(value: &str) -> String {
    let mut out = String::new();
    let mut in_tag = false;
    for ch in value.chars() {
        if ch == '<' {
            in_tag = true;
        } else if ch == '>' {
            in_tag = false;
        } else if !in_tag {
            out.push(ch);
        }
    }
    decode_basic_entities(&out)
}

#[cfg(test)]
#[path = "utils_tests.rs"]
mod utils_tests;
