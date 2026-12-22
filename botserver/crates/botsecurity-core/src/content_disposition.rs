//! Shared helpers for building safe `Content-Disposition` header values.
//!
//! Stored object names (Drive keys, mirrored provider names, attachment names)
//! are untrusted input. Placing one verbatim inside the quoted `filename`
//! parameter lets a `"` close the string early and inject extra parameters,
//! while CR/LF can split the header. Every download handler builds its header
//! through this module so the same filter is applied everywhere (#2843).

/// Strip characters that could break out of a quoted `filename` parameter or
/// inject header lines: quotes, backslashes, path separators and every C0/C1
/// control character (CR, LF and NUL included). Drop directional overrides,
/// isolates and line separators so the visible suffix stays unambiguous.
pub fn sanitize_filename(name: &str) -> String {
    name.chars()
        .filter(|&c| {
            !c.is_control()
                && !matches!(c, '"' | '\\' | '/' | '\u{061c}' | '\u{200e}' | '\u{200f}'
                | '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{feff}')
        })
        .collect()
}

fn disposition(kind: &str, original: &str) -> String {
    let cleaned = sanitize_filename(original);
    let name = cleaned.trim().trim_end_matches([' ', '.']);
    if name.len() > 255 {
        if let Some((_, ext)) = name.rsplit_once('.') {
            if (1..=16).contains(&ext.len()) && ext.bytes().all(|b| b.is_ascii_alphanumeric()) {
                return format!("{kind}; filename=\"download.{ext}\"");
            }
        }
        return format!("{kind}; filename=\"download\"");
    }
    if name.is_empty() {
        return format!("{kind}; filename=\"download\"");
    }
    if name.is_ascii() && !name.contains('%') {
        return format!("{kind}; filename=\"{name}\"");
    }
    // RFC 6266/8187. Use the same cleaned source for both parameters. Some
    // older clients decode percent escapes even inside the quoted fallback.
    let fallback: String = name
        .chars()
        .map(|c| if c.is_ascii() && c != '%' { c } else { '_' })
        .collect();
    let encoded = url::form_urlencoded::byte_serialize(name.as_bytes())
        .collect::<String>()
        .replace('+', "%20")
        .replace('*', "%2A");
    format!("{kind}; filename=\"{fallback}\"; filename*=UTF-8''{encoded}")
}

/// `attachment; filename="…"` with a sanitized name.
pub fn attachment_disposition(name: &str) -> String {
    disposition("attachment", name)
}

/// `inline; filename="…"` with a sanitized name.
pub fn inline_disposition(name: &str) -> String {
    disposition("inline", name)
}

/// Baseline response policy for downloads restricted to the current user.
/// Callers set their own media type, size and any application metadata.
pub fn private_attachment_headers(name: &str) -> axum::http::HeaderMap {
    use axum::http::{header, HeaderMap, HeaderValue};
    let mut headers = HeaderMap::new();
    let disposition = HeaderValue::from_str(&attachment_disposition(name))
        .unwrap_or_else(|_| HeaderValue::from_static("attachment"));
    headers.insert(header::CONTENT_DISPOSITION, disposition);
    headers.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("private, no-store"),
    );
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    headers
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn user_downloads_have_a_safe_disposition_and_no_cache_or_sniffing() {
        use axum::http::header;
        let headers = private_attachment_headers("notes\r\n.pdf");
        assert_eq!(
            headers[header::CONTENT_DISPOSITION],
            "attachment; filename=\"notes.pdf\""
        );
        assert_eq!(headers[header::CACHE_CONTROL], "private, no-store");
        assert_eq!(headers[header::X_CONTENT_TYPE_OPTIONS], "nosniff");
    }

    #[test]
    fn unusable_download_names_have_a_bounded_fallback() {
        let long_name = format!("{}.xlsx", "長".repeat(100));
        assert_eq!(
            attachment_disposition(&long_name),
            "attachment; filename=\"download.xlsx\""
        );
        for name in ["", "   ", " . ", "..", "/\\", "\u{feff}", &"x".repeat(256)] {
            assert_eq!(
                attachment_disposition(name),
                "attachment; filename=\"download\""
            );
        }
        assert_eq!(
            inline_disposition("a\u{202e}b\u{2069}.pdf. "),
            "inline; filename=\"ab.pdf\""
        );
    }

    #[test]
    fn unicode_and_literal_escape_sequences_are_preserved_only_in_extended_form() {
        let header = attachment_disposition("café 10%+*.pdf");
        assert!(header.is_ascii());
        assert!(header.contains("filename=\"caf_ 10_+*.pdf\""));
        assert!(header.ends_with("filename*=UTF-8''caf%C3%A9%2010%25%2B%2A.pdf"));
        assert!(axum::http::HeaderValue::from_str(&header).is_ok());
        assert!(inline_disposition("a%2fb").contains("filename=\"a_2fb\""));
    }

    #[test]
    fn strips_quote_backslash_and_control_payloads() {
        assert_eq!(sanitize_filename("a\"b\\c.txt"), "abc.txt");
        assert_eq!(
            sanitize_filename("evil\r\nX-Injected: 1.txt"),
            "evilX-Injected: 1.txt"
        );
        assert_eq!(sanitize_filename("a\0b\x01c\x7fd.txt"), "abcd.txt");
        assert_eq!(sanitize_filename("..\\..\\etc/passwd"), "....etcpasswd");
    }

    #[test]
    fn disposition_has_exactly_one_filename_parameter() {
        // A classic breakout: a quote closes `filename`, a second opens a new
        // one, CR/LF tries to add a header. All dangerous chars are stripped,
        // leaving a single quoted parameter (exactly two `"` delimiters).
        let hostile = "evil\" filename=\"attacker\r\nX-Injected: 1\x00.txt";
        let value = attachment_disposition(hostile);
        assert_eq!(
            value,
            "attachment; filename=\"evil filename=attackerX-Injected: 1.txt\""
        );
        assert!(value.starts_with("attachment; filename=\""));
        assert_eq!(value.matches('"').count(), 2);
        assert!(value
            .chars()
            .all(|c| !matches!(c, '\r' | '\n' | '\0' | '\\')));
        assert!(axum::http::HeaderValue::from_str(&value).is_ok());

        let inline = inline_disposition(hostile);
        assert!(inline.starts_with("inline; filename=\""));
        assert_eq!(inline.matches('"').count(), 2);
        assert!(axum::http::HeaderValue::from_str(&inline).is_ok());
    }
}
