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
