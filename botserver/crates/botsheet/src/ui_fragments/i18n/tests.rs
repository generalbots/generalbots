    use super::*;

    #[test]
    fn english_default_without_header() {
        assert_eq!(Lang::from_headers(&HeaderMap::new()), Lang::En);
    }

    #[test]
    fn portuguese_accept_language() {
        let mut headers = HeaderMap::new();
        headers.insert(ACCEPT_LANGUAGE, "pt-BR,pt;q=0.9,en;q=0.8".parse().unwrap());
        assert_eq!(Lang::from_headers(&headers), Lang::Pt);
    }

    #[test]
    fn english_accept_language() {
        let mut headers = HeaderMap::new();
        headers.insert(ACCEPT_LANGUAGE, "en-US,en;q=0.9".parse().unwrap());
        assert_eq!(Lang::from_headers(&headers), Lang::En);
    }

    #[test]
    fn unknown_locale_falls_back_to_english() {
        let mut headers = HeaderMap::new();
        headers.insert(ACCEPT_LANGUAGE, "de-DE,de;q=0.9".parse().unwrap());
        assert_eq!(Lang::from_headers(&headers), Lang::En);
    }

    #[test]
    fn lookup_translates() {
        assert_eq!(t(Lang::En, "common.sheets"), "Sheets");
        assert_eq!(t(Lang::Pt, "common.sheets"), "Planilhas");
        assert_eq!(t(Lang::Pt, "common.sheets"), "Planilhas");
    }

    #[test]
    fn missing_key_returns_key() {
        assert_eq!(t(Lang::En, "no.such.key"), "no.such.key");
    }

    #[test]
    fn placeholder_substitution() {
        assert_eq!(
            tf(Lang::En, "metadata.sheets_count", &[("n", "3")]),
            "3 sheet(s)"
        );
        let confirm = tf(Lang::Pt, "tabs.confirm_delete", &[("name", "Sheet1")]);
        assert!(confirm.starts_with("Excluir Sheet1?"));
        assert!(confirm.contains("As demais abas desta planilha permanecem."));
    }

    #[test]
    fn pt_falls_back_to_en_for_missing_entry() {
        let mut headers = HeaderMap::new();
        headers.insert(ACCEPT_LANGUAGE, "pt".parse().unwrap());
        let lang = Lang::from_headers(&headers);
        assert_eq!(t(lang, "common.error_label"), "Erro:");
        assert_eq!(t(Lang::Pt, "no.such.key"), "no.such.key");
    }
