use super::*;

fn location(response: Response) -> String {
    response
        .headers()
        .get(header::LOCATION)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("")
        .to_string()
}

#[test]
fn a_cancelled_consent_returns_to_the_same_catalog_without_secrets() {
    let target = location(redirect_to_catalog(
        "https://bot.example",
        "/integrations",
        "denied",
        "drive",
        false,
    ));
    assert_eq!(
        target,
        "https://bot.example/integrations?integration=denied&oauth_provider=drive"
    );
    for banned in ["code=", "state=", "token="] {
        assert!(!target.contains(banned), "return URL leaked {banned}");
    }
}

#[test]
fn a_return_path_with_a_query_keeps_one_parameter_separator() {
    let target = location(redirect_to_catalog(
        "https://bot.example",
        "/integrations?tab=connected",
        "connected",
        "gmail",
        true,
    ));
    assert_eq!(
        target,
        "https://bot.example/integrations?tab=connected&integration=connected&oauth_provider=gmail&resumed=1"
    );
    assert_eq!(target.matches('?').count(), 1);
}

#[test]
fn protocol_relative_and_off_site_return_targets_fall_back_to_the_catalog() {
    for hostile in [
        "//evil.example",
        "/\\evil.example",
        "///evil.example",
        "//evil.example/integrations",
        "https://evil.example",
        "javascript:alert(1)",
        "/path\r\nLocation: https://evil.example",
    ] {
        assert_eq!(
            safe_return_to(Some(hostile)),
            DEFAULT_RETURN_TO,
            "hostile return_to was accepted: {hostile:?}"
        );
        let target = location(redirect_to_catalog(
            "https://bot.example",
            &safe_return_to(Some(hostile)),
            "connected",
            "drive",
            false,
        ));
        assert!(
            target.starts_with("https://bot.example/"),
            "redirect left the origin for {hostile:?}: {target}"
        );
        assert!(
            !target.contains("evil.example"),
            "redirect carried the attacker host for {hostile:?}: {target}"
        );
    }
}

#[test]
fn a_same_origin_relative_return_path_is_preserved() {
    assert_eq!(
        safe_return_to(Some("/integrations?tab=connected")),
        "/integrations?tab=connected"
    );
    assert_eq!(safe_return_to(Some("  /apps  ")), "/apps");
    assert_eq!(safe_return_to(Some("/")), "/");
    assert_eq!(safe_return_to(None), DEFAULT_RETURN_TO);
    assert_eq!(safe_return_to(Some("")), DEFAULT_RETURN_TO);
    assert_eq!(safe_return_to(Some("   ")), DEFAULT_RETURN_TO);
}
