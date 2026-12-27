//! External URL extraction and URL-safety helpers for campaign EML assets (#4659).

use url::Url;

use crate::campaign_eml::assets::{ArchivePolicy, AssetRef};

pub(crate) fn find_ascii_ci(haystack: &str, needle: &[u8], from: usize) -> Option<usize> {
    let bytes = haystack.as_bytes();
    if needle.is_empty() || from + needle.len() > bytes.len() {
        return None;
    }
    let mut index = from;
    while index + needle.len() <= bytes.len() {
        if bytes[index..index + needle.len()].eq_ignore_ascii_case(needle) {
            return Some(index);
        }
        index += 1;
    }
    None
}

fn attr_spans(slice: &str, attr: &str, offset: usize, kind: &str) -> Vec<AssetRef> {
    let bytes = slice.as_bytes();
    let needle = attr.as_bytes();
    let mut out = Vec::new();
    let mut cursor = 0usize;
    while let Some(relative) = find_ascii_ci(slice, needle, cursor) {
        let mut next = relative + needle.len();
        let prev_ok = relative == 0
            || !(bytes[relative - 1].is_ascii_alphanumeric()
                || bytes[relative - 1] == b'-'
                || bytes[relative - 1] == b'_');
        let mut probe = next;
        while probe < bytes.len() && bytes[probe].is_ascii_whitespace() {
            probe += 1;
        }
        if prev_ok && probe < bytes.len() && bytes[probe] == b'=' {
            probe += 1;
            while probe < bytes.len() && bytes[probe].is_ascii_whitespace() {
                probe += 1;
            }
            if probe < bytes.len() {
                let quote = match bytes[probe] {
                    b'"' | b'\'' => {
                        let marker = bytes[probe];
                        probe += 1;
                        Some(marker)
                    }
                    _ => None,
                };
                let start = probe;
                if let Some(marker) = quote {
                    while probe < bytes.len() && bytes[probe] != marker {
                        probe += 1;
                    }
                } else {
                    while probe < bytes.len()
                        && !bytes[probe].is_ascii_whitespace()
                        && bytes[probe] != b'>'
                    {
                        probe += 1;
                    }
                }
                if start < probe {
                    let raw = slice[start..probe].trim();
                    let url = decode_url(raw);
                    if is_external_candidate(&url) {
                        out.push(AssetRef {
                            start: offset + start,
                            end: offset + probe,
                            url,
                            kind: kind.to_string(),
                        });
                    }
                }
                next = probe;
            }
        }
        cursor = next.max(relative + 1);
    }
    out
}

fn css_url_spans(html: &str) -> Vec<AssetRef> {
    let bytes = html.as_bytes();
    let needle = b"url(";
    let mut out = Vec::new();
    let mut cursor = 0usize;
    while let Some(relative) = find_ascii_ci(html, needle, cursor) {
        let mut probe = relative + needle.len();
        while probe < bytes.len() && bytes[probe].is_ascii_whitespace() {
            probe += 1;
        }
        let quote = match bytes.get(probe).copied() {
            Some(b'"') | Some(b'\'') => {
                let marker = bytes[probe];
                probe += 1;
                Some(marker)
            }
            _ => None,
        };
        let start = probe;
        if let Some(marker) = quote {
            while probe < bytes.len() && bytes[probe] != marker {
                probe += 1;
            }
        } else {
            while probe < bytes.len() && bytes[probe] != b')' && !bytes[probe].is_ascii_whitespace() {
                probe += 1;
            }
        }
        if start < probe {
            let url = decode_url(html[start..probe].trim());
            if is_external_candidate(&url) {
                out.push(AssetRef {
                    start,
                    end: probe,
                    url,
                    kind: "css".to_string(),
                });
            }
        }
        cursor = probe.max(relative + needle.len());
    }
    out
}

fn link_stylesheet_spans(html: &str) -> Vec<AssetRef> {
    let mut out = Vec::new();
    let mut cursor = 0usize;
    while let Some(start) = find_ascii_ci(html, b"<link", cursor) {
        let Some(end_relative) = html[start..].find('>') else {
            break;
        };
        let end = start + end_relative;
        let tag = &html[start..end.min(html.len())];
        if tag.to_ascii_lowercase().contains("stylesheet") {
            out.extend(attr_spans(tag, "href", start, "stylesheet"));
        }
        cursor = (start + 5).max(end);
    }
    out
}

/// All external URL references found in the HTML, ordered by position.
pub fn extract_asset_refs(html: &str) -> Vec<AssetRef> {
    let mut refs = Vec::new();
    for attr in ["src", "background", "poster", "srcset"] {
        refs.extend(attr_spans(html, attr, 0, if attr == "src" { "image" } else { "asset" }));
    }
    refs.extend(link_stylesheet_spans(html));
    refs.extend(css_url_spans(html));
    refs.sort_by_key(|item| (item.start, item.end));
    refs.dedup_by(|left, right| left.start == right.start && left.end == right.end);
    refs
}

fn decode_url(raw: &str) -> String {
    raw.trim()
        .trim_matches(|ch| ch == '"' || ch == '\'')
        .replace("&amp;", "&")
        .trim()
        .to_string()
}

fn is_external_candidate(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    lower.starts_with("http://") || lower.starts_with("https://")
}

pub(crate) fn url_kind_from_ref(kind: &str, url: &str) -> String {
    if is_tracking_url(url) {
        return "tracking".to_string();
    }
    if kind == "stylesheet" || url.to_ascii_lowercase().ends_with(".css") {
        return "stylesheet".to_string();
    }
    kind.to_string()
}

pub(crate) fn is_tracking_url(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    lower.contains("/api/marketing/track/")
        || lower.contains("/api/marketing/unsubscribe/")
        || lower.contains("/api/marketing/track/open/")
}

pub(crate) fn host_allowed(url: &str, policy: &ArchivePolicy) -> bool {
    let Ok(parsed) = Url::parse(url) else {
        return false;
    };
    let scheme = parsed.scheme().to_ascii_lowercase();
    if scheme == "https" {
        // allowed
    } else if scheme == "http" && policy.allow_http {
        // allowed
    } else {
        return false;
    }
    let Some(host) = parsed.host_str() else {
        return false;
    };
    let host = host.trim_matches(|ch| ch == '[' || ch == ']').to_ascii_lowercase();
    if host.is_empty() || host == "localhost" || host.ends_with(".localhost") || host.ends_with(".local") {
        return false;
    }
    if let Ok(ip) = host.parse::<std::net::IpAddr>() {
        return match ip {
            std::net::IpAddr::V4(v4) => {
                !(v4.is_loopback()
                    || v4.is_unspecified()
                    || v4.is_private()
                    || v4.is_link_local()
                    || v4.is_broadcast()
                    || v4.is_multicast())
            }
            std::net::IpAddr::V6(v6) => {
                let first = v6.segments()[0];
                !(v6.is_loopback()
                    || v6.is_unspecified()
                    || v6.is_multicast()
                    || (first & 0xfe00) == 0xfc00
                    || (first & 0xffc0) == 0xfe80)
            }
        };
    }
    host.contains('.')
}

pub(crate) fn allowed_content_type(raw: &str) -> Option<String> {
    let base = raw
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    if base.starts_with("image/")
        || base == "text/css"
        || base.starts_with("font/")
        || base.starts_with("application/font")
        || base == "application/vnd.ms-fontobject"
    {
        Some(base)
    } else {
        None
    }
}

pub(crate) fn sanitized_content_type(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .filter(|ch| !ch.is_control() && *ch != '\r' && *ch != '\n')
        .take(120)
        .collect();
    if cleaned.trim().is_empty() {
        "application/octet-stream".to_string()
    } else {
        cleaned.trim().to_string()
    }
}

pub(crate) fn filename_for(url: &str, content_type: &str, index: usize) -> String {
    let from_path = Url::parse(url)
        .ok()
        .and_then(|parsed| {
            parsed
                .path_segments()
                .and_then(|mut parts| parts.next_back().map(str::to_string))
        })
        .unwrap_or_default();
    let cleaned: String = from_path
        .chars()
        .filter(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '-' | '_'))
        .take(64)
        .collect();
    if !cleaned.is_empty() && cleaned != "." && cleaned != ".." {
        return cleaned;
    }
    let ext = match content_type {
        "image/png" => "png",
        "image/jpeg" | "image/jpg" => "jpg",
        "image/gif" => "gif",
        "image/webp" => "webp",
        "image/svg+xml" => "svg",
        "text/css" => "css",
        _ => "bin",
    };
    format!("asset-{}.{ext}", index + 1)
}
