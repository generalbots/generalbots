use super::support::{line_count, matches, read, require_absent, require_match, require_text, suite};
use regex::Regex;
use std::collections::BTreeSet;

const LOCALES: [&str; 10] = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];

struct SearchItem {
    title: String,
    meta: String,
    haystack: String,
}

struct SearchRow {
    title: String,
    meta: String,
}

struct SettingsFind {
    items: Vec<SearchItem>,
    results: Vec<SearchRow>,
    current: Option<usize>,
    expanded: bool,
    active_descendant: Option<String>,
    results_hidden: bool,
    empty_visible: bool,
    state_message: String,
}

fn meta_line(parts: &[&str]) -> String {
    let mut out: Vec<&str> = Vec::new();
    for part in parts {
        let value = part.trim();
        if !value.is_empty() && !out.contains(&value) {
            out.push(value);
        }
    }
    out.join(" · ")
}

fn make_item(
    section_label: &str,
    section_id: &str,
    card_heading: &str,
    group: &str,
    title: &str,
    detail: &str,
    label: &str,
    control_id: &str,
    control_name: &str,
    extra: &str,
) -> SearchItem {
    let meta = meta_line(&[section_label, group, detail]);
    let haystack = format!(
        "{section_label} {section_id} {card_heading} {group} {title} {detail} {label} {control_id} {control_name} {extra}"
    )
    .to_lowercase();
    SearchItem {
        title: title.to_string(),
        meta,
        haystack,
    }
}

impl SettingsFind {
    fn new(items: Vec<SearchItem>) -> Self {
        Self {
            items,
            results: Vec::new(),
            current: None,
            expanded: false,
            active_descendant: None,
            results_hidden: true,
            empty_visible: false,
            state_message: String::new(),
        }
    }
    fn add_item(&mut self, item: SearchItem) {
        self.items.push(item);
    }
    fn remove_last(&mut self) {
        self.items.pop();
    }
    fn close(&mut self) {
        self.results_hidden = true;
        self.results.clear();
        self.current = None;
        self.expanded = false;
        self.active_descendant = None;
        self.empty_visible = false;
    }
    fn search(&mut self, value: &str) {
        let query = value.trim().to_lowercase();
        if query.is_empty() {
            self.close();
            return;
        }
        let terms: Vec<&str> = query.split_whitespace().collect();
        let matched: Vec<&SearchItem> = self
            .items
            .iter()
            .filter(|item| terms.iter().all(|term| item.haystack.contains(term)))
            .collect();
        self.results = matched
            .iter()
            .take(9)
            .map(|item| SearchRow {
                title: item.title.clone(),
                meta: item.meta.clone(),
            })
            .collect();
        self.current = if self.results.is_empty() { None } else { Some(0) };
        self.empty_visible = false;
        if self.results.is_empty() {
            self.empty_visible = true;
            self.results_hidden = false;
            self.expanded = true;
            self.active_descendant = None;
            self.state_message = format!("No setting matches “{query}”.");
            return;
        }
        self.results_hidden = false;
        self.expanded = true;
        self.active_descendant = Some("settings-find-result-0".to_string());
        self.state_message = format!("{} settings found", self.results.len());
    }
    fn titles(&self) -> Vec<String> {
        self.results.iter().map(|row| row.title.clone()).collect()
    }
}

fn capture1(text: &str, pattern: &str) -> String {
    let re = match Regex::new(pattern) {
        Ok(value) => value,
        Err(_) => return String::new(),
    };
    let caps = match re.captures(text) {
        Some(value) => value,
        None => return String::new(),
    };
    match caps.get(1) {
        Some(value) => value.as_str().trim().to_string(),
        None => String::new(),
    }
}

fn group_text(caps: &regex::Captures<'_>, index: usize) -> String {
    match caps.get(index) {
        Some(value) => value.as_str().trim().to_string(),
        None => String::new(),
    }
}

fn layout_items(sidebar: &str, appearance: &str) -> Vec<SearchItem> {
    let mut section_label = capture1(
        sidebar,
        r##"(?s)<a href="#appearance".*?<span[^>]*>([^<]+)</span>"##,
    );
    if section_label.is_empty() {
        section_label = "Appearance".to_string();
    }
    let group = capture1(
        appearance,
        r#"data-i18n="settings-layout-preferences">([^<]+)</h2>"#,
    );
    let start = match appearance.find("data-i18n=\"settings-layout-preferences\"") {
        Some(value) => value,
        None => 0,
    };
    let tail = &appearance[start..];
    let end = match tail.find("<!-- Language") {
        Some(value) => value,
        None => tail.len(),
    };
    let block = &tail[..end];
    let pattern = r#"(?s)<span class="setting-title"[^>]*>([^<]+)</span>.*?<span class="setting-desc"[^>]*>([^<]+)</span>.*?<input[^>]*name="([^"]+)""#;
    let re = match Regex::new(pattern) {
        Ok(value) => value,
        Err(_) => return Vec::new(),
    };
    let mut items = Vec::new();
    for caps in re.captures_iter(block) {
        let title = group_text(&caps, 1);
        let detail = group_text(&caps, 2);
        let name = group_text(&caps, 3);
        items.push(make_item(
            &section_label,
            "appearance",
            &group,
            &group,
            &title,
            &detail,
            "",
            "",
            &name,
            "",
        ));
    }
    items
}

fn locale_value(text: &str, key: &str) -> String {
    let prefix = format!("{key} = ");
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix(&prefix) {
            return rest.trim().to_string();
        }
    }
    String::new()
}
#[test]
fn layout_preferences_results_name_each_own_toggle() {
    let sidebar = suite("settings/partials/00_sidebar.html");
    let appearance = suite("settings/partials/03_appearance_storage.html");
    let find = suite("settings/settings-find.js");
    assert!(sidebar.contains("id=\"settings-find-input\""), "find field exists");
    assert!(sidebar.contains("id=\"settings-find-results\""), "find results exist");
    assert!(find.contains("window.GBSettingsFind"), "module is exported");
    require_text(&find, "search: search", "module exposes search");
    require_text(&find, "control.closest(\".setting-row\")", "own row resolved first");
    require_text(&find, "headingOf(row)", "row heading is resolved");
    require_text(&find, "detailOf(row)", "row description is resolved");
    require_text(&find, "control.closest(\"label\")", "implicit wrapping labels work");
    require_text(&find, "closest(\".form-group, .setting-info\")", "caption labels work");
    require_text(&find, "theme-option", "theme choices are indexed");

    let items = layout_items(&sidebar, &appearance);
    assert_eq!(items.len(), 3, "Layout Preferences parses three toggles");
    let mut model = SettingsFind::new(items);
    model.search("Layout Preferences");
    assert_eq!(model.results.len(), 3, "group returns three toggles once each");
    assert_eq!(model.current, Some(0), "first result is the active option");
    assert!(model.state_message.contains("3 settings found"), "count announced");
    assert_eq!(
        model.titles(),
        vec![
            "Compact Mode".to_string(),
            "Show Sidebar".to_string(),
            "Animations".to_string()
        ],
        "each result names its own toggle"
    );
    let mut unique_titles = BTreeSet::new();
    for row in &model.results {
        unique_titles.insert(row.title.clone());
    }
    assert_eq!(unique_titles.len(), 3, "three visible names differ");
    assert!(
        model.results.iter().all(|row| row.meta.contains("Layout Preferences")),
        "group stays supporting context in every meta line"
    );
    assert!(
        model.results[0].meta.contains("Reduce spacing for more content"),
        "Compact Mode describes its own spacing effect"
    );
    assert!(
        model.results[1].meta.contains("Always show navigation sidebar")
            && !model.results[1].meta.contains("Reduce spacing"),
        "Show Sidebar never borrows Compact Mode description"
    );
    assert!(
        model.results[2].meta.contains("Enable UI animations and transitions")
            && !model.results[2].meta.contains("Reduce spacing"),
        "Animations never borrows Compact Mode description"
    );
    let mut unique_metas = BTreeSet::new();
    for row in &model.results {
        unique_metas.insert(row.meta.clone());
    }
    assert_eq!(unique_metas.len(), 3, "all three descriptions differ");

    model.search("Show Sidebar");
    assert_eq!(model.results.len(), 1, "Show Sidebar returns one result");
    assert_eq!(model.results[0].title, "Show Sidebar");
    assert!(model.results[0].meta.contains("Always show navigation sidebar"));
    assert!(!model.results[0].meta.contains("Reduce spacing"));

    model.search("Animations");
    assert_eq!(model.results.len(), 1, "Animations returns one result");
    assert_eq!(model.results[0].title, "Animations");
    assert!(model.results[0].meta.contains("Enable UI animations and transitions"));

    model.search("Reduce spacing");
    assert_eq!(model.results.len(), 1, "spacing copy finds Compact Mode");
    assert_eq!(model.results[0].title, "Compact Mode");
}
#[test]
fn active_descendant_and_synthetic_controls() {
    let sidebar = suite("settings/partials/00_sidebar.html");
    let appearance = suite("settings/partials/03_appearance_storage.html");
    let mut model = SettingsFind::new(layout_items(&sidebar, &appearance));

    model.search("Show Sidebar");
    assert_eq!(
        model.active_descendant.as_deref(),
        Some("settings-find-result-0"),
        "open list points at active option"
    );
    model.search("");
    assert!(
        model.active_descendant.is_none() && !model.expanded && model.results_hidden,
        "closing clears active descendant and collapses listbox"
    );
    model.search("zzzz-no-setting");
    assert!(
        model.active_descendant.is_none() && model.empty_visible,
        "empty state has no stale active option"
    );

    let implicit_snippet = r#"<h1>Implicit</h1><div class="setting-card"><label class="toggle">Implicit Only <input type="checkbox" name="implicit_only"></label></div>"#;
    let implicit_label = capture1(implicit_snippet, r#"class="toggle">\s*([^<]+?)\s*<input"#);
    let implicit_name = capture1(implicit_snippet, r#"name="([^"]+)""#);
    model.add_item(make_item(
        "Implicit",
        "implicit",
        "",
        "",
        &implicit_label,
        "",
        &implicit_label,
        "",
        &implicit_name,
        "checkbox",
    ));
    model.search("implicit only");
    assert_eq!(model.results.len(), 1, "implicit label yields one result");
    assert_eq!(model.results[0].title, "Implicit Only");

    model.remove_last();
    let caption_snippet = r#"<h1>Implicit</h1><div class="setting-card"><div class="card-header"><h2>Formats</h2></div><div class="form-group"><label>Date Style</label><select name="date_style"><option>US</option></select></div></div>"#;
    let caption = capture1(caption_snippet, r#"<div class="form-group"><label>([^<]+)</label>"#);
    let select_name = capture1(caption_snippet, r#"<select name="([^"]+)""#);
    let header = capture1(caption_snippet, r#"<div class="card-header"><h2>([^<]+)</h2>"#);
    model.add_item(make_item(
        "Implicit",
        "implicit",
        &header,
        &header,
        &caption,
        "",
        &caption,
        "",
        &select_name,
        "US US",
    ));
    model.search("date style");
    assert_eq!(model.results.len(), 1, "caption label yields one result");
    assert_eq!(model.results[0].title, "Date Style");

    for name in ["Ocean", "Forest"] {
        model.add_item(make_item(
            "Appearance",
            "appearance",
            "Accent",
            "",
            name,
            "",
            name,
            "",
            "",
            "theme-option",
        ));
    }
    model.search("ocean");
    assert_eq!(model.results.len(), 1, "generated theme button is named by text");
    assert_eq!(model.results[0].title, "Ocean");
    model.search("accent");
    let titles = model.titles();
    assert!(titles.contains(&"Ocean".to_string()), "Accent finds Ocean");
    assert!(titles.contains(&"Forest".to_string()), "Accent finds Forest");
}
#[test]
fn css_and_locale_catalogs_keep_layout_and_copy() {
    let find = suite("settings/settings-find.js");
    let find_css = suite("settings/settings-find-preview.css");
    require_match(
        &find_css,
        r"\.settings-find-result\s*\{[^}]*min-block-size:\s*44px",
        "each find result is at least a 44 px touch target",
    );
    require_match(
        &find_css,
        r"\.settings-find-title\s*\{[^}]*white-space:\s*normal",
        "long titles wrap",
    );
    require_match(
        &find_css,
        r"\.settings-find-meta\s*\{[^}]*white-space:\s*normal",
        "long descriptions wrap",
    );
    require_match(
        &find_css,
        r"\.settings-find-meta\s*\{[^}]*overflow-wrap:\s*anywhere",
        "long descriptions break anywhere",
    );
    require_absent(
        &find_css,
        r"\.settings-find-meta\s*\{[^}]*text-overflow:\s*ellipsis",
        "meta line does not clip description",
    );
    for locale in LOCALES {
        let find_catalog = read(&format!("botlib/locales/{locale}/settings-preview-find.ftl"));
        for key in [
            "settings-find-label",
            "settings-find-placeholder",
            "settings-find-count",
            "settings-find-none",
            "settings-find-jumped",
        ] {
            assert!(
                matches(&find_catalog, &format!(r"(?m)^{key} = \S")),
                "{locale} find catalog carries {key}"
            );
        }
        let settings_catalog = read(&format!("botlib/locales/{locale}/ui-settings.ftl"));
        for key in [
            "settings-layout-preferences",
            "settings-compact-mode",
            "settings-compact-mode-desc",
            "settings-show-sidebar",
            "settings-show-sidebar-desc",
            "settings-animations",
            "settings-animations-desc",
        ] {
            assert!(
                matches(&settings_catalog, &format!(r"(?m)^{key} = \S")),
                "{locale} row catalog carries {key}"
            );
        }
    }
    let pt = read("botlib/locales/pt-BR/ui-settings.ftl");
    let sidebar_value = locale_value(&pt, "settings-show-sidebar");
    let animations_value = locale_value(&pt, "settings-animations");
    assert!(
        !sidebar_value.is_empty() && !sidebar_value.starts_with("Show Sidebar"),
        "pt-BR supplies its own sidebar label"
    );
    assert!(
        !animations_value.is_empty() && !animations_value.starts_with("Animations"),
        "pt-BR supplies its own animations label"
    );
    assert!(
        line_count(&find) < 450 && line_count(&find_css) < 450,
        "touched settings find files stay under 450 lines"
    );
}
