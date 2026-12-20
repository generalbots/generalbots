use super::support::{locale_value, require_text, suite, LOCALES};

fn catalog_value(locale: &str, key: &str) -> String {
    match locale_value(locale, "settings-preview-find.ftl", key) {
        Some(value) => value,
        None => {
            assert!(false, "{locale} missing {key}");
            String::new()
        }
    }
}

fn fill_count(template: &str, count: usize) -> String {
    template.replace("{ $count }", &count.to_string())
}

struct FooterModel {
    clean: String,
    one: String,
    two: String,
    not_ready: String,
    dirty_theme: bool,
    dirty_compact: bool,
    theme_active: String,
    theme_saved: String,
    compact: bool,
    snapshot_compact: bool,
    status_state: String,
    status_text: String,
}

impl FooterModel {
    fn new(clean: &str, one: &str, two: &str, not_ready: &str) -> Self {
        Self {
            clean: clean.to_string(),
            one: one.to_string(),
            two: two.to_string(),
            not_ready: not_ready.to_string(),
            dirty_theme: false,
            dirty_compact: false,
            theme_active: "default".to_string(),
            theme_saved: "default".to_string(),
            compact: false,
            snapshot_compact: false,
            status_state: String::new(),
            status_text: String::new(),
        }
    }

    fn count(&self) -> usize {
        usize::from(self.dirty_theme) + usize::from(self.dirty_compact)
    }

    fn label(&self) -> String {
        match self.count() {
            0 => self.clean.clone(),
            1 => fill_count(&self.one, 1),
            count => fill_count(&self.two, count),
        }
    }

    fn apply_disabled(&self) -> bool {
        self.count() == 0
    }

    fn params_attr(&self) -> Option<String> {
        let count = self.count();
        if count == 0 {
            None
        } else {
            Some(format!("{{\"count\":{count}}}"))
        }
    }

    fn preview_theme(&mut self, accent: &str) {
        self.theme_active = accent.to_string();
        self.dirty_theme = self.theme_active != self.theme_saved;
    }

    fn set_compact(&mut self, compact: bool) {
        self.compact = compact;
        self.dirty_compact = self.compact != self.snapshot_compact;
    }

    fn refuse_commit(&mut self) {
        self.status_state = "error".to_string();
        self.status_text = self.not_ready.clone();
    }

    fn commit(&mut self) -> bool {
        self.theme_saved = self.theme_active.clone();
        self.snapshot_compact = self.compact;
        self.dirty_theme = false;
        self.dirty_compact = false;
        true
    }

    fn revert(&mut self) {
        self.compact = self.snapshot_compact;
        self.dirty_theme = false;
        self.dirty_compact = false;
    }

    fn translate_page(&self) -> String {
        let label = self.label();
        if let Some(params) = self.params_attr() {
            if params.contains("\"count\"") {
                return label;
            }
        }
        label
    }
}

#[test]
fn edge_4151_settings_pending_footer_uses_live_catalog_counts() {
    let footer = suite("settings/settings-preview.js");
    let elements = suite("js/i18n-elements.js");
    for key in [
        "settings-preview-clean",
        "settings-preview-pending-one",
        "settings-preview-pending",
        "settings-preview-theme-not-ready",
    ] {
        require_text(&footer, key, "preview footer catalog key");
    }
    require_text(&footer, "No pending changes", "clean fallback");
    require_text(&footer, "{count} pending change", "one fallback");
    require_text(&footer, "{count} pending changes", "many fallback");
    require_text(&footer, "data-i18n-params", "params attribute preserved");
    require_text(&footer, "removeAttribute(\"data-i18n-params\")", "params cleared when clean");
    require_text(&footer, "apply.disabled = !count", "apply disabled when clean");
    require_text(&footer, "GBThemeState.preview", "theme preview runs before commit");
    require_text(&footer, "GBThemeState.commit", "theme commit refuses while loading");
    require_text(&footer, "GBThemeState.cancel", "theme cancel reverts");
    require_text(&elements, "data-i18n-params", "translator reads params");
    require_text(&elements, "JSON.parse(paramsAttr)", "translator parses params");
    require_text(&elements, "translatePage", "later translation pass supported");

    for locale in LOCALES {
        let clean = catalog_value(locale, "settings-preview-clean");
        let one_template = catalog_value(locale, "settings-preview-pending-one");
        let two_template = catalog_value(locale, "settings-preview-pending");
        let not_ready = catalog_value(locale, "settings-preview-theme-not-ready");
        assert!(!clean.is_empty(), "{locale} clean label");
        assert!(!not_ready.is_empty(), "{locale} theme-not-ready label");
        let one = fill_count(&one_template, 1);
        let two = fill_count(&two_template, 2);
        assert!(one.contains('1'), "{locale} one includes 1");
        assert!(!one.contains('{') && !one.contains('}'), "{locale} one has no placeholder");
        assert!(two.contains('2'), "{locale} two includes 2");
        assert!(!two.contains('{') && !two.contains('}'), "{locale} two has no placeholder");
        if *locale == "en" {
            assert_eq!(one, "1 pending change");
            assert_eq!(two, "2 pending changes");
        }
        if *locale == "pt-BR" {
            assert_eq!(one, "1 alteração pendente");
            assert_eq!(two, "2 alterações pendentes");
        }

        let mut model = FooterModel::new(&clean, &one_template, &two_template, &not_ready);
        assert_eq!(model.label(), clean, "{locale} zero");
        assert!(model.apply_disabled(), "{locale} apply disabled initially");

        model.preview_theme("mindfulness");
        assert_eq!(model.label(), one, "{locale} one pending");
        assert_eq!(model.translate_page(), one, "{locale} one after translation");
        assert!(model.params_attr().is_some());
        assert!(!model.apply_disabled(), "{locale} apply enabled after edit");

        model.set_compact(true);
        assert_eq!(model.label(), two, "{locale} two pending");
        assert_eq!(model.translate_page(), two, "{locale} later translation pass");
        match model.params_attr() {
            Some(value) => assert!(value.contains("\"count\":2")),
            None => assert!(false, "{locale} params attr missing while dirty"),
        }

        model.refuse_commit();
        assert_eq!(model.label(), two, "{locale} draft after refused save");
        assert_eq!(model.status_state, "error");
        assert_eq!(model.status_text, not_ready);

        assert!(model.commit());
        assert_eq!(model.label(), clean, "{locale} successful save");
        assert!(model.apply_disabled(), "{locale} apply disabled after save");
        assert!(model.params_attr().is_none(), "{locale} params cleared after save");

        model.set_compact(false);
        assert_eq!(model.label(), one, "{locale} second edit");
        model.revert();
        assert_eq!(model.label(), clean, "{locale} revert");
        assert!(model.compact, "{locale} revert restores compact snapshot");

        model.set_compact(false);
        model.revert();
        assert_eq!(model.label(), clean, "{locale} cancel");
    }
}
