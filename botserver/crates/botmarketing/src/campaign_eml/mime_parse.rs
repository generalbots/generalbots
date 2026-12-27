//! MIME parser and offline renderer for archived campaign EML (#4659).

use crate::campaign_eml::assets::InlineAsset;
use crate::campaign_eml::mime::{base64_decode, base64_encode};

#[derive(Debug, Clone)]
pub struct RenderedEmail {
    pub html: String,
    pub text: Option<String>,
}

fn split_headers_body(raw: &str) -> Option<(&str, &str)> {
    if let Some(index) = raw.find("\r\n\r\n") {
        return Some((&raw[..index], &raw[index + 4..]));
    }
    raw.find("\n\n").map(|index| (&raw[..index], &raw[index + 2..]))
}

fn parse_headers(block: &str) -> Vec<(String, String)> {
    let mut headers: Vec<(String, String)> = Vec::new();
    for line in block.lines() {
        let line = line.trim_end_matches('\r');
        let Some((name, value)) = line.split_once(':') else {
            continue;
        };
        let key = name.trim().to_ascii_lowercase();
        let joined = match headers.iter_mut().find(|(existing, _)| existing == &key) {
            Some((_, existing)) => {
                existing.push(' ');
                existing.push_str(value.trim());
                continue;
            }
            None => value.trim().to_string(),
        };
        headers.push((key, joined));
    }
    headers
}

fn header_lookup<'a>(headers: &'a [(String, String)], name: &str) -> Option<&'a str> {
    headers
        .iter()
        .find(|(key, _)| key == name)
        .map(|(_, value)| value.as_str())
}

fn boundary_param(content_type: &str) -> Option<String> {
    for part in content_type.split(';').skip(1) {
        let trimmed = part.trim();
        let Some((name, value)) = trimmed.split_once('=') else {
            continue;
        };
        if name.trim().eq_ignore_ascii_case("boundary") {
            let value = value.trim().trim_matches('"');
            if !value.is_empty() {
                return Some(value.to_string());
            }
        }
    }
    None
}

#[derive(Default)]
struct ParsedEntity {
    html: Option<String>,
    text: Option<String>,
    inline: Vec<InlineAsset>,
}

fn decode_leaf_body(body: &str, encoding: &str) -> Vec<u8> {
    if encoding.to_ascii_lowercase().contains("base64") {
        if let Some(decoded) = base64_decode(body) {
            return decoded;
        }
    }
    body.as_bytes().to_vec()
}

fn parse_entity(raw: &str, parsed: &mut ParsedEntity) {
    let trimmed = raw.trim_start_matches(|ch| ch == '\r' || ch == '\n');
    let (header_block, body) = split_headers_body(trimmed).unwrap_or(("", trimmed));
    let headers = parse_headers(header_block);
    let content_type = header_lookup(&headers, "content-type").unwrap_or("text/plain");
    let base_type = content_type
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    if base_type.starts_with("multipart/") {
        let Some(boundary) = boundary_param(content_type) else {
            return;
        };
        let delimiter = format!("--{boundary}");
        for chunk in body.split(&delimiter).skip(1) {
            let candidate = chunk.strip_prefix("\r\n").unwrap_or_else(|| chunk.strip_prefix('\n').unwrap_or(chunk));
            if candidate.starts_with("--") {
                break;
            }
            parse_entity(candidate, parsed);
        }
        return;
    }
    let encoding = header_lookup(&headers, "content-transfer-encoding").unwrap_or("7bit");
    let decoded = decode_leaf_body(body, encoding);
    let content_id = header_lookup(&headers, "content-id")
        .map(|value| value.trim().trim_matches(|ch| ch == '<' || ch == '>').to_string())
        .filter(|value| !value.is_empty());
    if let Some(cid) = content_id {
        parsed.inline.push(InlineAsset {
            cid,
            content_type: content_type.to_string(),
            filename: content_id_filename(headers.as_slice()),
            bytes: decoded,
        });
        return;
    }
    let text = String::from_utf8_lossy(&decoded).to_string();
    if base_type == "text/html" {
        if parsed.html.is_none() {
            parsed.html = Some(text);
        }
    } else if base_type == "text/plain" && parsed.text.is_none() {
        parsed.text = Some(text);
    }
}

fn content_id_filename(headers: &[(String, String)]) -> String {
    let disposition = header_lookup(headers, "content-disposition").unwrap_or("");
    for part in disposition.split(';').skip(1) {
        let trimmed = part.trim();
        let Some((name, value)) = trimmed.split_once('=') else {
            continue;
        };
        if name.trim().eq_ignore_ascii_case("filename") {
            return value.trim().trim_matches('"').to_string();
        }
    }
    "asset".to_string()
}

fn escape_html_text(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// Extracts the archived HTML (with archived assets inlined as `data:` URIs)
/// from the stored `.eml` so the campaign viewer can render it offline.
pub fn render_archived_html(eml: &str) -> RenderedEmail {
    let mut parsed = ParsedEntity::default();
    parse_entity(eml, &mut parsed);
    let mut html = match parsed.html {
        Some(value) => value,
        None => {
            let fallback = parsed.text.clone().unwrap_or_default();
            format!("<pre>{}</pre>", escape_html_text(&fallback))
        }
    };
    for asset in &parsed.inline {
        let data_uri = format!(
            "data:{};base64,{}",
            asset.content_type.split(';').next().unwrap_or("application/octet-stream").trim(),
            base64_encode(&asset.bytes)
        );
        let marker = format!("cid:{}", asset.cid);
        html = html.replace(&marker, &data_uri);
    }
    RenderedEmail {
        html,
        text: parsed.text,
    }
}
