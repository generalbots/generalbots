//! Header/cookie credential selection for the goal-runs handlers (#3222).

use axum::http::{HeaderMap, HeaderValue};

use super::{auth_token, ACCESS_TOKEN_COOKIE};

fn headers(pairs: &[(&str, &str)]) -> HeaderMap {
    let mut map = HeaderMap::new();
    for (name, value) in pairs {
        if let (Ok(name), Ok(value)) = (
            axum::http::HeaderName::from_bytes(name.as_bytes()),
            HeaderValue::from_bytes(value.as_bytes()),
        ) {
            map.append(name, value);
        }
    }
    map
}

#[test]
fn a_bearer_header_stays_canonical() {
    let map = headers(&[("authorization", "Bearer bearer-token")]);
    assert_eq!(auth_token(&map), Some("bearer-token"));
}

#[test]
fn a_cookie_only_session_is_accepted() {
    let cookie = format!("theme=dark; {ACCESS_TOKEN_COOKIE}=cookie-token; other=1");
    let map = headers(&[("cookie", &cookie)]);
    assert_eq!(auth_token(&map), Some("cookie-token"));
}

#[test]
fn the_header_wins_over_the_cookie() {
    let cookie = format!("{ACCESS_TOKEN_COOKIE}=cookie-token");
    let map = headers(&[
        ("authorization", "Bearer header-token"),
        ("cookie", &cookie),
    ]);
    assert_eq!(auth_token(&map), Some("header-token"));
}

#[test]
fn missing_empty_or_foreign_cookies_yield_no_token() {
    assert_eq!(auth_token(&headers(&[])), None);
    let empty = format!("{ACCESS_TOKEN_COOKIE}=");
    assert_eq!(auth_token(&headers(&[("cookie", &empty)])), None);
    assert_eq!(
        auth_token(&headers(&[("cookie", "theme=dark; other=1")])),
        None
    );
    assert_eq!(
        auth_token(&headers(&[("authorization", "Basic abc")])),
        None
    );
}
