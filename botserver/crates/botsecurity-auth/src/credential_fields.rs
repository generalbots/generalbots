//! Parse credential fields consistently across session and CSRF handlers.

use axum::http::HeaderMap;

/// Cookie names share the HTTP token grammar. Validate the configured name
/// before interpolating it into a Set-Cookie field.
pub(crate) fn valid_cookie_name(name: &str) -> bool {
    axum::http::HeaderName::from_bytes(name.as_bytes()).is_ok()
}

/// RFC 6265 cookie-octet, excluding quoted strings and empty credentials.
pub(crate) fn valid_cookie_value(value: &str) -> bool {
    !value.is_empty()
        && value.bytes().all(
            |byte| matches!(byte, 0x21 | 0x23..=0x2b | 0x2d..=0x3a | 0x3c..=0x5b | 0x5d..=0x7e),
        )
}

pub(crate) fn cookie_value<'a>(
    fields: impl IntoIterator<Item = &'a str>,
    name: &str,
) -> Option<String> {
    let mut found = None;
    for pair in fields.into_iter().flat_map(|field| field.split(';')) {
        let Some((key, value)) = pair.trim().split_once('=') else {
            if pair.trim() == name {
                return None;
            }
            continue;
        };
        if key.trim() != name {
            continue;
        }
        let value = value.trim();
        if !valid_cookie_value(value) || found.is_some_and(|prior: &str| prior != value) {
            return None;
        }
        found = Some(value);
    }
    found.map(str::to_owned)
}

pub(crate) fn single_header(headers: &HeaderMap, name: &str) -> Option<String> {
    let fields = headers.get_all(name);
    let mut values = fields.iter();
    let first = values.next()?.to_str().ok()?;
    if first.is_empty() || values.next().is_some() {
        return None;
    }
    Some(first.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::HeaderValue;

    #[test]
    fn cookies_accept_split_fields_and_reject_conflicting_values_in_either_order() {
        let split = ["other=1", "sid=value==; more=2"];
        assert_eq!(cookie_value(split, "sid").as_deref(), Some("value=="));
        assert_eq!(
            cookie_value(["sid=one; sid=one"], "sid").as_deref(),
            Some("one")
        );
        for fields in [
            ["sid=one", "sid=two"],
            ["sid=two", "sid=one"],
            ["sid=one; sid=two", "other=1"],
            ["sid=", "sid=two"],
            ["sid=one", "sid"],
        ] {
            assert!(cookie_value(fields, "sid").is_none());
        }
    }

    #[test]
    fn duplicate_token_headers_are_not_resolved_by_order() {
        let mut headers = HeaderMap::new();
        headers.append("x-csrf-token", HeaderValue::from_static("first"));
        assert_eq!(
            single_header(&headers, "x-csrf-token").as_deref(),
            Some("first")
        );
        headers.append("x-csrf-token", HeaderValue::from_static("second"));
        assert!(single_header(&headers, "x-csrf-token").is_none());
    }
}
