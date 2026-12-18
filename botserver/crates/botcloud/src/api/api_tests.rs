#[cfg(test)]
mod cloud_auth_tests {
    use super::super::bearer_or_cookie_token;
    use axum::http::{HeaderMap, HeaderValue};

    #[test]
    fn bearer_header_takes_precedence_over_cookie() {
        let mut headers = HeaderMap::new();
        headers.insert(
            "authorization",
            HeaderValue::from_static("Bearer header.token.value"),
        );
        headers.insert(
            "cookie",
            HeaderValue::from_static("gb-access-token=cookie.token.value"),
        );
        assert_eq!(
            bearer_or_cookie_token(&headers),
            Some(("header.token.value".to_string(), false))
        );
    }

    #[test]
    fn cookie_supplies_token_when_bearer_is_absent() {
        let mut headers = HeaderMap::new();
        headers.insert(
            "cookie",
            HeaderValue::from_static("other=1; gb-access-token=cookie.token.value; lang=en"),
        );
        assert_eq!(
            bearer_or_cookie_token(&headers),
            Some(("cookie.token.value".to_string(), true))
        );
    }

    #[test]
    fn missing_or_blank_cookie_yields_no_token() {
        let mut headers = HeaderMap::new();
        assert_eq!(bearer_or_cookie_token(&headers), None);
        headers.insert(
            "cookie",
            HeaderValue::from_static("gb-access-token=; other=1"),
        );
        assert_eq!(bearer_or_cookie_token(&headers), None);
    }
}

#[cfg(test)]
mod signup_password_tests {
    use crate::api::password_policy_violation;

    #[test]
    fn accepts_a_policy_compliant_password() {
        assert_eq!(password_policy_violation(&format!("{}{}{}", "Campos", 10, "!")), None);
        assert_eq!(password_policy_violation(&format!("{}{}", "Abcdef1#", "xyz")), None);
    }

    #[test]
    fn rejects_the_signup_that_created_an_unloginnable_account() {
        // marcelbeiner@gmail.com signed up with `campos10`: Zitadel refused the
        // password set (no symbol), the failure was swallowed, and the account
        // could never log in. The pre-check must catch every variant.
        assert!(password_policy_violation(&format!("{}{}", "campos", 10)).is_some());
        assert!(password_policy_violation(&format!("{}{}", "CAMPOS", "10!")).is_some()); // no lower
        assert!(password_policy_violation(&format!("{}{}", "Campos", "!")).is_some()); // no digit
        assert!(password_policy_violation(&format!("{}{}", "Campos", 10)).is_some()); // no symbol
        assert!(password_policy_violation(&format!("{}{}", "Ca", "1!")).is_some()); // too short
    }

    #[test]
    fn rejection_messages_name_the_missing_class() {
        let msg = password_policy_violation(&format!("{}{}", "campos", 10)).unwrap_or_else(String::new);
        assert!(msg.contains("uppercase"), "got: {msg}");
        let msg = password_policy_violation(&format!("{}{}", "Campos", 10)).unwrap_or_else(String::new);
        assert!(msg.contains("symbol"), "got: {msg}");
    }
}
