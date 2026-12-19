use super::support::{between, regex};
use std::collections::BTreeMap;

fn quoted_strings(fragment: &str) -> Vec<String> {
    regex(r"'([^']+)'")
        .captures_iter(fragment)
        .filter_map(|captures| captures.get(1).map(|m| m.as_str().to_string()))
        .collect()
}

fn loader_modules(source: &str) -> Vec<String> {
    let list = between(source, "var modules = [", "];", "loader modules");
    quoted_strings(list)
}

fn feature_modules(source: &str, feature: &str) -> Vec<String> {
    let start = format!("{feature}: [");
    let list = between(source, &start, "]", "loader feature");
    quoted_strings(list)
}

pub fn query_params(url: &str) -> BTreeMap<String, String> {
    let mut params = BTreeMap::new();
    if let Some((_, query)) = url.split_once('?') {
        for pair in query.split('&') {
            if let Some((key, value)) = pair.split_once('=') {
                params.insert(key.to_string(), value.to_string());
            } else if !pair.is_empty() {
                params.insert(pair.to_string(), String::new());
            }
        }
    }
    params
}

fn module_url(src: &str, revision: &str) -> String {
    let (base, query) = match src.split_once('?') {
        Some((base, query)) => (base, query),
        None => (src, ""),
    };
    let params = query_params(src);
    let flag = if params.contains_key("v") { "rev" } else { "v" };
    if query.is_empty() {
        format!("{base}?{flag}={revision}")
    } else {
        format!("{base}?{query}&{flag}={revision}")
    }
}

pub struct Script {
    pub src: String,
    pub async_flag: bool,
}

pub struct Loader {
    source: String,
    revision: String,
    pub scripts: Vec<Script>,
    loading: bool,
    pub loaded: bool,
    pub failed: bool,
    pub content_html: String,
    pub button_text: String,
}

impl Loader {
    pub fn new(source: &str) -> Self {
        Self {
            source: source.to_string(),
            revision: "7.7.7".to_string(),
            scripts: Vec::new(),
            loading: false,
            loaded: false,
            failed: false,
            content_html: String::new(),
            button_text: String::new(),
        }
    }

    pub fn start(&mut self) {
        if self.failed {
            self.show_retry();
            return;
        }
        if self.loading || self.loaded {
            return;
        }
        self.loading = true;
        let mut modules = loader_modules(&self.source);
        modules.insert(0, "/suite/js/gb-shared_a.js".to_string());
        for src in modules {
            let url = module_url(&src, &self.revision);
            self.scripts.push(Script {
                src: url,
                async_flag: false,
            });
        }
    }

    pub fn load_feature(&mut self, name: &str) -> usize {
        let modules = feature_modules(&self.source, name);
        let start = self.scripts.len();
        for src in &modules {
            self.scripts.push(Script {
                src: module_url(src, &self.revision),
                async_flag: false,
            });
        }
        self.scripts.len() - start
    }

    pub fn finish_core(&mut self, failed: bool) {
        if failed {
            self.failed = true;
            self.loading = false;
            self.show_retry();
            return;
        }
        if self.loaded || self.failed {
            return;
        }
        self.scripts.push(Script {
            src: module_url("/suite/drive/modules/99_init.js", &self.revision),
            async_flag: false,
        });
    }

    pub fn init_loaded(&mut self) {
        self.loading = false;
        self.loaded = true;
    }

    fn show_retry(&mut self) {
        self.content_html = "<div class=\"empty-state\" role=\"status\" aria-live=\"polite\">\
            <h3 data-i18n=\"drive-list-error-title\"></h3>\
            <p data-i18n=\"drive-list-error-desc\"></p>\
            <button type=\"button\" class=\"btn-primary\" data-i18n=\"action-retry\"></button>\
            </div>"
            .to_string();
        self.button_text = "Retry".to_string();
    }
}
