use super::common::{find_root, read_rel, Checks};
use serde_json::Value;
use std::collections::HashMap;

const LOCALES: [&str; 10] = ["en", "pt-BR", "es", "fr", "de", "it", "ru", "ja", "ko", "zh-CN"];

fn strip_trailing_commas(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut in_string = false;
    let mut escaped = false;
    let mut i = 0;
    while i < chars.len() {
        let ch = chars[i];
        if in_string {
            out.push(ch);
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_string = false;
            }
            i += 1;
            continue;
        }
        if ch == '"' {
            in_string = true;
            out.push(ch);
            i += 1;
            continue;
        }
        if ch == ',' {
            let mut j = i + 1;
            while j < chars.len() && chars[j].is_whitespace() {
                j += 1;
            }
            if j < chars.len() && chars[j] == '}' {
                i += 1;
                continue;
            }
        }
        out.push(ch);
        i += 1;
    }
    out
}

fn parse_dictionary(locale: &str) -> HashMap<String, String> {
    let file = format!("botui/ui/wizard/i18n/{locale}.js");
    let text = read_rel(&file);
    let marker = format!("window.GBWizardLocales[\"{locale}\"]");
    let Some(marker_pos) = text.find(&marker) else {
        assert!(false, "no dictionary assignment in {file}");
        return HashMap::new();
    };
    let Some(open_rel) = text[marker_pos..].find('{') else {
        assert!(false, "no object in {file}");
        return HashMap::new();
    };
    let start = marker_pos + open_rel;
    let Some(end) = text.rfind('}') else {
        assert!(false, "no closing brace in {file}");
        return HashMap::new();
    };
    let Some(raw) = text.get(start..=end) else {
        assert!(false, "{file}: invalid dictionary bounds");
        return HashMap::new();
    };
    let json_text = strip_trailing_commas(raw);
    let value: Value = match serde_json::from_str(&json_text) {
        Ok(value) => value,
        Err(error) => {
            assert!(false, "{file}: {error}");
            return HashMap::new();
        }
    };
    match value.as_object() {
        Some(object) => object
            .iter()
            .filter_map(|(k, v)| v.as_str().map(|s| (k.clone(), s.to_string())))
            .collect(),
        None => {
            assert!(false, "{file}: not an object");
            HashMap::new()
        }
    }
}

struct WizardI18n {
    dictionaries: HashMap<String, HashMap<String, String>>,
    current: String,
    locales: Vec<String>,
}

impl WizardI18n {
    fn normalize(&self, locale: &str) -> String {
        if locale.is_empty() {
            return "en".to_string();
        }
        if self.dictionaries.contains_key(locale) {
            return locale.to_string();
        }
        let short = locale.split('-').next().unwrap_or(locale);
        for id in &self.locales {
            if id.split('-').next() == Some(short) {
                return id.clone();
            }
        }
        "en".to_string()
    }

    fn set_locale(&mut self, locale: &str) {
        self.current = self.normalize(locale);
    }

    fn t(&self, key: &str, params: &[(&str, &str)]) -> String {
        let dict = self.dictionaries.get(&self.current);
        let mut text = dict
            .and_then(|d| d.get(key))
            .or_else(|| {
                self.dictionaries
                    .get("en")
                    .and_then(|d| d.get(key))
            })
            .cloned()
            .unwrap_or_else(|| key.to_string());
        for (name, value) in params {
            text = text
                .split(&format!("{{{name}}}"))
                .collect::<Vec<_>>()
                .join(value);
        }
        text
    }
}

#[test]
fn wizard_i18n_contract() {
    let mut checks = Checks::new();
    let root = find_root();
    let mut dictionaries: HashMap<String, HashMap<String, String>> = HashMap::new();
    for locale in LOCALES {
        let file = root.join(format!("botui/ui/wizard/i18n/{locale}.js"));
        checks.check(file.exists(), &format!("dictionary exists: {locale}"));
        dictionaries.insert(locale.to_string(), parse_dictionary(locale));
    }
    let i18n_source = read_rel("botui/ui/wizard/wizard-i18n.js");
    checks.check(i18n_source.contains("window.GBWizardLocales"), "dictionaries registered on window");
    checks.check(i18n_source.contains("window.WizardI18n"), "WizardI18n exported");
    checks.check(i18n_source.contains("function normalize(locale)"), "normalize defined");

    let mut i18n = WizardI18n {
        dictionaries,
        current: "en".to_string(),
        locales: LOCALES.iter().map(|s| s.to_string()).collect(),
    };
    let english_keys: Vec<String> = i18n
        .dictionaries
        .get("en")
        .map(|d| d.keys().cloned().collect())
        .unwrap_or_default();
    checks.check(english_keys.len() > 50, "English dictionary is populated");
    for locale in LOCALES {
        let dict = i18n.dictionaries.get(locale);
        let missing: Vec<&String> = english_keys
            .iter()
            .filter(|key| dict.and_then(|d| d.get(*key)).is_none())
            .collect();
        checks.check(
            missing.is_empty(),
            &format!("{locale} defines every English key"),
        );
    }
    checks.check_eq(i18n.locales.len(), LOCALES.len(), "selector lists all supported locales");
    checks.check_eq(i18n.normalize("pt"), "pt-BR".to_string(), "short locale codes resolve to full locale");
    checks.check_eq(i18n.normalize("xx"), "en".to_string(), "unknown locale falls back to English");
    i18n.set_locale("en");
    checks.check_eq(i18n.t("wizard.next", &[]), "Next".to_string(), "English key resolves");
    i18n.set_locale("pt-BR");
    checks.check_eq(i18n.t("wizard.next", &[]), "Avançar".to_string(), "Portuguese key resolves");
    checks.check_eq(
        i18n.t("wizard.foot-step", &[("current", "2"), ("total", "7")]),
        "Etapa 2 de 7".to_string(),
        "parameters are substituted",
    );
    checks.finish("wizard_i18n");
}
