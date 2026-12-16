use super::support::{check, regex, strip_comments, LOCALES};
use std::fs;
use std::path::Path;

#[derive(Clone, Debug)]
pub struct CssBlock {
    pub selector: String,
    pub body: String,
}

pub fn norm(text: &str) -> String {
    let collapsed = match regex(r"\s+") {
        Ok(re) => re.replace_all(text, " ").into_owned(),
        Err(_) => text.to_string(),
    };
    collapsed.trim().to_string()
}

pub fn blocks(source: &str) -> Result<Vec<CssBlock>, String> {
    let clean = strip_comments(source)?;
    let bytes = clean.as_bytes();
    let mut out = Vec::new();
    let mut index = 0usize;
    while index < clean.len() {
        let open = match clean[index..].find('{') {
            Some(offset) => index + offset,
            None => break,
        };
        let mut depth = 1i32;
        let mut close = open + 1;
        while close < bytes.len() {
            if bytes[close] == b'{' {
                depth += 1;
            } else if bytes[close] == b'}' {
                depth -= 1;
                if depth == 0 {
                    break;
                }
            }
            close += 1;
        }
        if close >= bytes.len() {
            break;
        }
        out.push(CssBlock {
            selector: norm(&clean[index..open]),
            body: clean[open + 1..close].to_string(),
        });
        index = close + 1;
    }
    Ok(out)
}

pub fn flatten(source: &str) -> Result<Vec<CssBlock>, String> {
    let mut out = Vec::new();
    for block in blocks(source)? {
        if block.selector.starts_with('@') {
            let mut nested = flatten(&block.body)?;
            out.append(&mut nested);
        } else {
            out.push(block);
        }
    }
    Ok(out)
}

pub fn selector_parts(selector: &str) -> Vec<String> {
    selector
        .split(',')
        .map(norm)
        .filter(|part| !part.is_empty())
        .collect()
}

pub fn bodies(rules: &[CssBlock], selector: &str) -> Vec<String> {
    let wanted = norm(selector);
    rules
        .iter()
        .filter(|rule| selector_parts(&rule.selector).iter().any(|part| part == &wanted))
        .map(|rule| norm(&rule.body))
        .collect()
}

pub fn at_container_bodies(source: &str, name: &str) -> Result<Vec<(String, String)>, String> {
    let clean = strip_comments(source)?;
    let bytes = clean.as_bytes();
    let mut out = Vec::new();
    let mut index = 0usize;
    while let Some(found) = clean[index..].find("@container") {
        let start = index + found;
        let open = match clean[start..].find('{') {
            Some(offset) => start + offset,
            None => break,
        };
        let mut depth = 1i32;
        let mut close = open + 1;
        while close < bytes.len() {
            if bytes[close] == b'{' {
                depth += 1;
            } else if bytes[close] == b'}' {
                depth -= 1;
                if depth == 0 {
                    break;
                }
            }
            close += 1;
        }
        if close >= bytes.len() {
            break;
        }
        let header = norm(&clean[start..open]);
        if header.contains(name) {
            out.push((header, clean[open + 1..close].to_string()));
        }
        index = close + 1;
    }
    Ok(out)
}

pub fn declares(body: &str, pattern: &str) -> Result<bool, String> {
    Ok(regex(pattern)?.is_match(body))
}

pub fn locale_has_key(root: &Path, key: &str) -> Result<bool, String> {
    let pattern = format!(r"(?m)^{key}\s*=");
    let re = regex(&pattern)?;
    for locale in LOCALES {
        let dir = root.join("botlib/locales").join(locale);
        if !dir.is_dir() {
            return Ok(false);
        }
        let entries = fs::read_dir(&dir)
            .map_err(|error| format!("cannot read {}: {error}", dir.display()))?;
        let mut found = false;
        for entry in entries {
            let entry = match entry {
                Ok(value) => value,
                Err(_) => continue,
            };
            let path = entry.path();
            if path.extension().and_then(|value| value.to_str()) != Some("ftl") {
                continue;
            }
            let text = fs::read_to_string(&path)
                .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
            if re.is_match(&text) {
                found = true;
                break;
            }
        }
        if !found {
            return Ok(false);
        }
    }
    Ok(true)
}

pub struct ProductsModel {
    pub modal_open: bool,
    pub ajax_calls: usize,
    pub active_tab: String,
    pub catalog_active: bool,
    pub services_active: bool,
    pub trigger_remembered: bool,
    pub trigger_focused: bool,
}

impl ProductsModel {
    pub fn new() -> Self {
        Self {
            modal_open: false,
            ajax_calls: 0,
            active_tab: "catalog".to_string(),
            catalog_active: true,
            services_active: false,
            trigger_remembered: false,
            trigger_focused: false,
        }
    }

    pub fn click_tab(&mut self, view: &str) {
        self.active_tab = view.to_string();
        self.catalog_active = view == "catalog";
        self.services_active = view == "services";
    }

    pub fn click_new_product(&mut self) {
        self.trigger_remembered = true;
        self.ajax_calls += 1;
        self.modal_open = true;
    }

    pub fn close_modal(&mut self) {
        self.modal_open = false;
        if self.trigger_remembered {
            self.trigger_remembered = false;
            self.trigger_focused = true;
        }
    }
}

pub fn has_action(html: &str, id: &str, key: &str, label: &str) -> Result<(), String> {
    let pattern = format!(r#"(?s)<button[^>]*id="{id}"[^>]*>(.*?)</button>"#);
    let re = regex(&pattern)?;
    let inner = match re.captures(html) {
        Some(captures) => match captures.get(1) {
            Some(value) => value.as_str().to_string(),
            None => String::new(),
        },
        None => String::new(),
    };
    check(
        !inner.is_empty(),
        &format!("{label} action is still in the catalog header/list"),
    )?;
    let marker = format!("data-i18n=\"{key}\"");
    check(
        inner.contains(&marker),
        &format!("{label} keeps a visible localized text label"),
    )?;
    let tags = regex(r"<[^>]+>")?;
    let stripped = tags.replace_all(&inner, " ");
    let text = norm(&stripped);
    check(
        !text.is_empty(),
        &format!("{label} has fallback text, not an icon-only control"),
    )
}
