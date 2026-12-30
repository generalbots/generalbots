//! Locale mapping regressions for the release-safe Paper fixture route.

use super::normalized_locale;

#[test]
fn locale_normalization_covers_supported_catalogs_and_falls_back_to_english() {
    assert_eq!(normalized_locale("pt-BR"), "pt-BR");
    assert_eq!(normalized_locale("pt-br"), "pt-BR");
    assert_eq!(normalized_locale("pt"), "pt-BR");
    assert_eq!(normalized_locale("es-MX"), "es");
    assert_eq!(normalized_locale("zh-CN"), "zh-CN");
    assert_eq!(normalized_locale("ja-JP"), "ja");
    assert_eq!(normalized_locale("en-US"), "en");
    assert_eq!(normalized_locale("unknown"), "en");
    assert_eq!(normalized_locale(""), "en");
}
