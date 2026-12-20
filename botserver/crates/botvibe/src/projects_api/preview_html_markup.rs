//! Structural HTML scanner for the dev-VM preview proxy.
//!
//! Rewrites only real `src`/`href` attributes on start tags; comments, text
//! nodes and raw-text element bodies (script/style/...) stay untouched.

use super::preview_html::rewrite_url_value;

fn find_ascii_ci(haystack: &str, needle: &str) -> Option<usize> {
    if needle.is_empty() {
        return Some(0);
    }
    let haystack = haystack.as_bytes();
    let needle = needle.as_bytes();
    if needle.len() > haystack.len() {
        return None;
    }
    haystack
        .windows(needle.len())
        .position(|window| window.eq_ignore_ascii_case(needle))
}

fn tag_name(html: &str, name_start: usize) -> &str {
    let bytes = html.as_bytes();
    let mut end = name_start;
    while end < bytes.len() {
        let b = bytes[end];
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b':' | b'_') {
            end += 1;
        } else {
            break;
        }
    }
    &html[name_start..end]
}

fn find_tag_end(html: &str, start: usize) -> usize {
    let bytes = html.as_bytes();
    let mut i = start + 1;
    let mut quote: Option<u8> = None;
    while i < bytes.len() {
        let b = bytes[i];
        match quote {
            Some(q) => {
                if b == q {
                    quote = None;
                }
            }
            None => {
                if b == b'"' || b == b'\'' {
                    quote = Some(b);
                } else if b == b'>' {
                    return i + 1;
                }
            }
        }
        i += 1;
    }
    html.len()
}

fn is_raw_text_tag(name: &str) -> bool {
    [
        "script",
        "style",
        "textarea",
        "title",
        "xmp",
        "iframe",
        "noembed",
        "noframes",
        "plaintext",
    ]
    .into_iter()
    .any(|tag| name.eq_ignore_ascii_case(tag))
}

fn skip_raw_text(html: &str, content_start: usize, name: &str) -> usize {
    if name.eq_ignore_ascii_case("plaintext") {
        return html.len();
    }
    let close = format!("</{name}");
    match find_ascii_ci(&html[content_start..], &close) {
        Some(rel) => content_start + rel,
        None => html.len(),
    }
}

fn is_url_attribute(name: &str) -> bool {
    name.eq_ignore_ascii_case("src") || name.eq_ignore_ascii_case("href")
}

pub(crate) fn rewrite_html_urls(
    html: &str,
    proxy_base: &str,
    document_path: &str,
) -> String {
    let mut out = String::with_capacity(html.len() + 64);
    let mut i = 0;
    while i < html.len() {
        let rel = match html[i..].find('<') {
            Some(pos) => pos,
            None => {
                out.push_str(&html[i..]);
                break;
            }
        };
        let start = i + rel;
        out.push_str(&html[i..start]);
        let rest = &html[start..];
        if rest.starts_with("<!--") {
            let end = match html[start + 4..].find("-->") {
                Some(pos) => start + 4 + pos + 3,
                None => html.len(),
            };
            out.push_str(&html[start..end]);
            i = end;
            continue;
        }
        if rest.starts_with("<!") || rest.starts_with("<?") || rest.starts_with("</") {
            let end = find_tag_end(html, start);
            out.push_str(&html[start..end]);
            i = end;
            continue;
        }
        if rest.len() > 1 && rest.as_bytes()[1].is_ascii_alphabetic() {
            let name = tag_name(html, start + 1);
            let end = find_tag_end(html, start);
            let tag = &html[start..end];
            out.push_str(&rewrite_start_tag(tag, proxy_base, document_path));
            i = end;
            if is_raw_text_tag(name) {
                let content_end = skip_raw_text(html, i, name);
                out.push_str(&html[i..content_end]);
                i = content_end;
            }
            continue;
        }
        out.push('<');
        i = start + 1;
    }
    out
}

fn rewrite_start_tag(tag: &str, proxy_base: &str, document_path: &str) -> String {
    if !tag.starts_with('<') {
        return tag.to_string();
    }
    let name_end = tag_name(tag, 1).len() + 1;
    let mut out = String::with_capacity(tag.len() + 32);
    out.push_str(&tag[..name_end]);
    let bytes = tag.as_bytes();
    let mut i = name_end;
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'>' || b == b'/' {
            out.push(b as char);
            i += 1;
            continue;
        }
        if b.is_ascii_whitespace() {
            out.push(b as char);
            i += 1;
            continue;
        }
        let name_start = i;
        while i < bytes.len() {
            let b = bytes[i];
            if b.is_ascii_whitespace() || matches!(b, b'=' | b'>' | b'<') || b == b'/' {
                break;
            }
            i += 1;
        }
        if i == name_start {
            let ch = tag[i..].chars().next().unwrap_or(' ');
            out.push(ch);
            i += ch.len_utf8();
            continue;
        }
        let attr_name = &tag[name_start..i];
        out.push_str(attr_name);
        let ws_start = i;
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        out.push_str(&tag[ws_start..i]);
        if i < bytes.len() && bytes[i] == b'=' {
            out.push('=');
            i += 1;
            let ws2 = i;
            while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            out.push_str(&tag[ws2..i]);
            if i < bytes.len() && (bytes[i] == b'"' || bytes[i] == b'\'') {
                let quote = bytes[i];
                out.push(quote as char);
                i += 1;
                let value_start = i;
                while i < bytes.len() && bytes[i] != quote {
                    i += 1;
                }
                let value = &tag[value_start..i];
                if is_url_attribute(attr_name) {
                    out.push_str(&rewrite_url_value(value, proxy_base, document_path));
                } else {
                    out.push_str(value);
                }
                if i < bytes.len() {
                    out.push(quote as char);
                    i += 1;
                }
            } else {
                let value_start = i;
                while i < bytes.len() && !bytes[i].is_ascii_whitespace() && bytes[i] != b'>' {
                    i += 1;
                }
                let value = &tag[value_start..i];
                if is_url_attribute(attr_name) {
                    out.push_str(&rewrite_url_value(value, proxy_base, document_path));
                } else {
                    out.push_str(value);
                }
            }
        }
    }
    out
}

fn find_shim_insertion(html: &str) -> Option<usize> {
    let mut first_script = None;
    let mut i = 0;
    while i < html.len() {
        let rel = html[i..].find('<')?;
        let start = i + rel;
        let rest = &html[start..];
        if rest.starts_with("<!--") {
            i = match html[start + 4..].find("-->") {
                Some(pos) => start + 4 + pos + 3,
                None => html.len(),
            };
            continue;
        }
        if rest.starts_with("<!") || rest.starts_with("<?") || rest.starts_with("</") {
            i = find_tag_end(html, start);
            continue;
        }
        if rest.len() > 1 && rest.as_bytes()[1].is_ascii_alphabetic() {
            let name = tag_name(html, start + 1);
            let end = find_tag_end(html, start);
            if name.eq_ignore_ascii_case("script") && first_script.is_none() {
                first_script = Some(start);
            }
            if name.eq_ignore_ascii_case("head") {
                return Some(match first_script {
                    Some(script) if script < start => script,
                    _ => end,
                });
            }
            i = end;
            if is_raw_text_tag(name) {
                i = skip_raw_text(html, i, name);
            }
            continue;
        }
        i = start + 1;
    }
    first_script
}

pub(crate) fn inject_shim(html: &mut String, shim: &str) {
    let insertion = match find_shim_insertion(html) {
        Some(index) => index,
        None => {
            let trimmed_start = html.len() - html.trim_start().len();
            let rest = &html[trimmed_start..];
            let starts_doctype = rest
                .as_bytes()
                .get(..9)
                .map(|prefix| prefix.eq_ignore_ascii_case(b"<!doctype"))
                .unwrap_or(false);
            if starts_doctype {
                find_tag_end(html, trimmed_start)
            } else {
                trimmed_start
            }
        }
    };
    let mut out = String::with_capacity(html.len() + shim.len());
    out.push_str(&html[..insertion]);
    out.push_str(shim);
    out.push_str(&html[insertion..]);
    *html = out;
}
