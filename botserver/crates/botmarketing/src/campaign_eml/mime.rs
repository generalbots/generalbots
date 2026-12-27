//! RFC 5322 / MIME builder and renderer for archived campaign emails (#4659).
//!
//! The generated `.eml` is a standard open-format message: headers, a
//! `multipart/alternative` text/plain + text/html body and, when assets were
//! archived, a `multipart/related` wrapper with base64 `Content-ID` inline
//! parts. No provider SDK or external parser is needed to open it.

use sha2::{Digest, Sha256};

use crate::campaign_eml::assets::InlineAsset;

const B64_ALPHABET: &[u8; 64] =
    b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub struct MimeMessageInput<'a> {
    pub from: &'a str,
    pub to: &'a str,
    pub subject: &'a str,
    pub date: &'a str,
    pub message_id: &'a str,
    pub text: &'a str,
    pub html: &'a str,
    pub custom_headers: &'a str,
    pub inline: &'a [InlineAsset],
}


pub fn base64_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity((bytes.len() + 2) / 3 * 4);
    for chunk in bytes.chunks(3) {
        let first = chunk[0];
        let second = chunk.get(1).copied().unwrap_or(0);
        let third = chunk.get(2).copied().unwrap_or(0);
        let combined = ((first as u32) << 16) | ((second as u32) << 8) | third as u32;
        out.push(B64_ALPHABET[((combined >> 18) & 0x3f) as usize] as char);
        out.push(B64_ALPHABET[((combined >> 12) & 0x3f) as usize] as char);
        if chunk.len() > 1 {
            out.push(B64_ALPHABET[((combined >> 6) & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(B64_ALPHABET[(combined & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

pub fn base64_decode(input: &str) -> Option<Vec<u8>> {
    let mut values: Vec<u8> = Vec::with_capacity(input.len());
    for byte in input.bytes() {
        if byte.is_ascii_whitespace() {
            continue;
        }
        let value = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' => 64,
            _ => return None,
        };
        values.push(value);
    }
    while values.last() == Some(&64) {
        values.pop();
    }
    if values.len() % 4 == 1 {
        return None;
    }
    let mut out = Vec::with_capacity(values.len() * 3 / 4);
    let mut index = 0usize;
    while index + 1 < values.len() {
        let a = values[index];
        let b = values[index + 1];
        let c = values.get(index + 2).copied().unwrap_or(0);
        let d = values.get(index + 3).copied().unwrap_or(0);
        if a >= 64 || b >= 64 || c >= 64 || d >= 64 {
            return None;
        }
        let combined = ((a as u32) << 18) | ((b as u32) << 12) | ((c as u32) << 6) | d as u32;
        out.push(((combined >> 16) & 0xff) as u8);
        if index + 2 < values.len() {
            out.push(((combined >> 8) & 0xff) as u8);
        }
        if index + 3 < values.len() {
            out.push((combined & 0xff) as u8);
        }
        index += 4;
    }
    Some(out)
}

fn base64_lines(bytes: &[u8]) -> String {
    let encoded = base64_encode(bytes);
    let mut out = String::with_capacity(encoded.len() + encoded.len() / 76 * 2);
    let bytes = encoded.as_bytes();
    let mut index = 0usize;
    while index < bytes.len() {
        let end = (index + 76).min(bytes.len());
        if let Ok(segment) = std::str::from_utf8(&bytes[index..end]) {
            out.push_str(segment);
            out.push_str("\r\n");
        }
        index = end;
    }
    out
}

/// Removes CR/LF/NUL and trims a single-line header value so no user input can
/// inject additional headers into the archived message.
pub fn sanitize_header_value(value: &str) -> String {
    value
        .chars()
        .map(|ch| if ch == '\r' || ch == '\n' || ch == '\0' { ' ' } else { ch })
        .collect::<String>()
        .trim()
        .to_string()
}

fn encode_header(name: &str, value: &str) -> String {
    let clean = sanitize_header_value(value);
    let ascii_only = clean.bytes().all(|byte| (32..=126).contains(&byte));
    if ascii_only && !clean.starts_with("=?") && clean.len() <= 900 {
        return format!("{name}: {clean}\r\n");
    }
    let mut chunks: Vec<String> = Vec::new();
    let mut current: Vec<u8> = Vec::new();
    for ch in clean.chars() {
        let mut buffer = [0u8; 4];
        let encoded = ch.encode_utf8(&mut buffer).as_bytes();
        if current.len() + encoded.len() > 39 && !current.is_empty() {
            chunks.push(format!("=?UTF-8?B?{}?=", base64_encode(&current)));
            current.clear();
        }
        current.extend_from_slice(encoded);
    }
    if !current.is_empty() {
        chunks.push(format!("=?UTF-8?B?{}?=", base64_encode(&current)));
    }
    if chunks.is_empty() {
        chunks.push(String::new());
    }
    format!("{name}: {}\r\n", chunks.join("\r\n "))
}

/// Drops credential-like headers and sanitizes the remaining custom header
/// block (`List-Unsubscribe`, etc.) before it enters the archived `.eml`.
pub fn sanitize_custom_headers(raw: &str) -> Vec<String> {
    const SENSITIVE: [&str; 8] = [
        "authorization",
        "proxy-authorization",
        "cookie",
        "set-cookie",
        "x-api-key",
        "x-auth-token",
        "x-smtp-password",
        "authentication-results",
    ];
    let mut out = Vec::new();
    for line in raw.lines() {
        let line = sanitize_header_value(line);
        if line.is_empty() {
            continue;
        }
        let Some((name, value)) = line.split_once(':') else {
            continue;
        };
        let lower_name = name.trim().to_ascii_lowercase();
        if SENSITIVE.contains(&lower_name.as_str()) {
            continue;
        }
        let lower_value = value.to_ascii_lowercase();
        if lower_value.contains("bearer ")
            || lower_value.contains("password=")
            || lower_value.contains("api_key=")
            || lower_value.contains("access_token=")
            || lower_value.contains("client_secret=")
        {
            continue;
        }
        let clean_value = sanitize_header_value(value);
        if clean_value.is_empty() {
            continue;
        }
        out.push(format!("{}: {}", name.trim(), clean_value));
    }
    out
}

fn html_to_text(html: &str) -> String {
    let mut out = String::new();
    let mut in_tag = false;
    for ch in html.chars() {
        match ch {
            '<' => {
                in_tag = true;
                out.push(' ');
            }
            '>' => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    let decoded = out
        .replace("&nbsp;", " ")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'");
    decoded.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn alternative_part(text: &str, html: &str, boundary: &str) -> String {
    let mut out = String::new();
    out.push_str(&format!("--{boundary}\r\n"));
    out.push_str("Content-Type: text/plain; charset=\"utf-8\"\r\n");
    out.push_str("Content-Transfer-Encoding: base64\r\n\r\n");
    out.push_str(&base64_lines(text.as_bytes()));
    out.push_str(&format!("--{boundary}\r\n"));
    out.push_str("Content-Type: text/html; charset=\"utf-8\"\r\n");
    out.push_str("Content-Transfer-Encoding: base64\r\n\r\n");
    out.push_str(&base64_lines(html.as_bytes()));
    out.push_str(&format!("--{boundary}--\r\n"));
    out
}

pub fn build_mime(input: &MimeMessageInput<'_>) -> String {
    let text_body = if input.text.trim().is_empty() {
        html_to_text(input.html)
    } else {
        input.text.to_string()
    };
    let seed = hex::encode(Sha256::digest(
        format!(
            "{}|{}|{}|{}",
            input.message_id, input.to, input.subject, input.date
        )
        .as_bytes(),
    ));
    let alt_boundary = format!("=_gb_alt_{}", &seed[..20]);
    let rel_boundary = format!("=_gb_rel_{}", &seed[20..40]);

    let mut out = String::new();
    out.push_str(&encode_header("From", input.from));
    out.push_str(&encode_header("To", input.to));
    out.push_str(&encode_header("Subject", input.subject));
    out.push_str(&encode_header("Date", input.date));
    out.push_str(&encode_header("Message-ID", input.message_id));
    out.push_str("MIME-Version: 1.0\r\n");
    for header in sanitize_custom_headers(input.custom_headers) {
        out.push_str(&header);
        out.push_str("\r\n");
    }

    let alt = alternative_part(&text_body, input.html, &alt_boundary);
    if input.inline.is_empty() {
        out.push_str(&format!(
            "Content-Type: multipart/alternative; boundary=\"{alt_boundary}\"\r\n\r\n"
        ));
        out.push_str(&alt);
        return out;
    }

    out.push_str(&format!(
        "Content-Type: multipart/related; boundary=\"{rel_boundary}\"; type=\"text/html\"\r\n\r\n"
    ));
    out.push_str(&format!("--{rel_boundary}\r\n"));
    out.push_str(&format!(
        "Content-Type: multipart/alternative; boundary=\"{alt_boundary}\"\r\n\r\n"
    ));
    out.push_str(&alt);
    out.push_str("\r\n");
    for asset in input.inline {
        out.push_str(&format!("--{rel_boundary}\r\n"));
        out.push_str(&format!(
            "Content-Type: {}; name=\"{}\"\r\n",
            asset.content_type,
            sanitize_header_value(&asset.filename)
        ));
        out.push_str("Content-Transfer-Encoding: base64\r\n");
        out.push_str(&format!("Content-ID: <{}>\r\n", asset.cid));
        out.push_str(&format!(
            "Content-Disposition: inline; filename=\"{}\"\r\n\r\n",
            sanitize_header_value(&asset.filename)
        ));
        out.push_str(&base64_lines(&asset.bytes));
        out.push_str("\r\n");
    }
    out.push_str(&format!("--{rel_boundary}--\r\n"));
    out
}


pub use crate::campaign_eml::mime_parse::{render_archived_html, RenderedEmail};
