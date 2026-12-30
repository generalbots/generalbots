use super::*;
use crate::mvp_fixture::SAMPLE_LOCALE_CODES;
use axum::http::HeaderValue;

fn catalog_default_title(locale: &str) -> String {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../botlib/locales")
        .join(locale);
    let catalog = std::fs::read_to_string(root.join("ui-apps-runtime.ftl"))
        .unwrap_or_else(|error| panic!("read {locale} catalog: {error}"));
    catalog
        .lines()
        .find_map(|line| line.strip_prefix("slides-default-title = "))
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| panic!("{locale} catalog defines slides-default-title"))
}

#[test]
fn blank_deck_title_uses_the_localized_catalog_default_in_all_ten_locales() {
    for code in SAMPLE_LOCALE_CODES {
        let locale = botlib::i18n::locale_from_request(Some(code), None);
        let expected = catalog_default_title(code);
        let deck = blank_presentation("owner-4776", "deck-4776", &locale);
        assert_eq!(deck.name, expected, "{code} uses slides-default-title");
        let html = crate::ui_fragments::sidebars::render_presentation_view(&deck, 0);
        let escaped = crate::ui_fragments::html_escape(&expected);
        assert!(
            html.contains(&escaped),
            "{code} blank view heading renders the localized default"
        );
    }
}

#[test]
fn request_locale_selects_explicit_locale_then_accept_language() {
    let mut headers = HeaderMap::new();
    headers.insert(
        header::ACCEPT_LANGUAGE,
        HeaderValue::from_static("pt-BR,pt;q=0.9,en;q=0.8"),
    );
    let from_browser = request_locale(&headers);
    assert_eq!(
        blank_presentation("owner-4776", "deck-pt", &from_browser).name,
        catalog_default_title("pt-BR")
    );

    headers.insert(
        axum::http::HeaderName::from_static("x-locale"),
        HeaderValue::from_static("ja"),
    );
    let explicit = request_locale(&headers);
    assert_eq!(
        blank_presentation("owner-4776", "deck-ja", &explicit).name,
        catalog_default_title("ja")
    );
}
