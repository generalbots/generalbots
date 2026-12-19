use super::common::{compile_regex, find_root, must_all, read_repo, read_suite};
use std::collections::HashMap;

const LOCALES: [&str; 10] = [
    "en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN",
];

fn parse_query(search: &str) -> HashMap<String, String> {
    let mut out = HashMap::new();
    let trimmed = search.trim_start_matches('?');
    for pair in trimmed.split('&') {
        if pair.is_empty() {
            continue;
        }
        let mut parts = pair.splitn(2, '=');
        let key = parts.next().unwrap_or("");
        let value = parts.next().unwrap_or("");
        out.insert(key.to_string(), value.to_string());
    }
    out
}

struct TabsSim {
    active: [bool; 3],
    aria: [&'static str; 3],
    views_active: [bool; 3],
    mounted_context: Option<String>,
    mounted_root_is_host: bool,
    mounted_once: bool,
    opened: Vec<(String, String)>,
    last_url: Option<String>,
    params: (String, String, String),
}

const VIEWS: [&str; 3] = ["all", "lists", "templates"];

impl TabsSim {
    fn new(search: &str) -> Self {
        let query = parse_query(search);
        let pick = |name: &str| query.get(name).cloned().unwrap_or_default();
        let tab = if !pick("tab").is_empty() {
            pick("tab")
        } else if !pick("view").is_empty() {
            pick("view")
        } else {
            String::new()
        };
        let template = if !pick("template").is_empty() {
            pick("template")
        } else if !pick("template_id").is_empty() {
            pick("template_id")
        } else {
            pick("id")
        };
        let mode = pick("mode");
        let initial = if VIEWS.contains(&tab.as_str()) {
            tab.clone()
        } else {
            "all".to_string()
        };
        let mut sim = Self {
            active: [false; 3],
            aria: ["false"; 3],
            views_active: [false; 3],
            mounted_context: None,
            mounted_root_is_host: false,
            mounted_once: false,
            opened: Vec::new(),
            last_url: None,
            params: (String::new(), String::new(), String::new()),
        };
        sim.activate(&initial, true, &template, &mode);
        sim
    }

    fn activate(&mut self, view: &str, persist: bool, template: &str, mode: &str) {
        let view = if VIEWS.contains(&view) { view } else { "all" };
        for (index, name) in VIEWS.iter().enumerate() {
            let on = *name == view;
            self.active[index] = on;
            self.aria[index] = if on { "true" } else { "false" };
            self.views_active[index] = on;
        }
        if view == "templates" {
            if !self.mounted_once {
                self.mounted_once = true;
                self.mounted_context = Some("campaigns".into());
                self.mounted_root_is_host = true;
            }
            if !template.is_empty() {
                let open_mode = if mode.is_empty() { "edit" } else { mode };
                self.opened
                    .push((template.to_string(), open_mode.to_string()));
            }
        }
        if persist {
            self.params = (
                view.to_string(),
                template.to_string(),
                mode.to_string(),
            );
            let mut url = format!("/campaigns?tab={view}");
            if !template.is_empty() {
                url.push_str("&template=");
                url.push_str(template);
            }
            if !mode.is_empty() {
                url.push_str("&mode=");
                url.push_str(mode);
            }
            self.last_url = Some(url);
        }
    }

    fn deep_link(&mut self, app_id: &str, tab: &str, template: &str) {
        if app_id != "campaigns" && !app_id.starts_with("campaigns-") {
            return;
        }
        if tab.is_empty() {
            return;
        }
        self.activate(tab, true, template, "");
    }
}

#[test]
fn standalone_templates_launcher_is_retired_into_campaigns() {
    let root = find_root();
    let registry = read_suite(&root, "js/window-manager/01_registry.js");
    let start = match registry.find("const APPS_REGISTRY = [") {
        Some(start) => start,
        None => {
            assert!(false, "registry array");
            return;
        }
    };
    let tail = &registry[start..];
    let end = match tail.find("\n];") {
        Some(end) => end,
        None => {
            assert!(false, "registry array end");
            return;
        }
    };
    let array = &tail[..end];
    assert!(!array.contains("id: \"templates\""));
    must_all(
        &registry,
        &[
            "isAdminAppId",
            "canSeeAdminApps",
        ],
        "registry contracts",
    );
    assert!(!registry.contains("APP_ALIASES"));
    assert!(!registry.contains("APP_ALIAS_PARAMS"));
    assert!(!registry.contains("PIN_ALIASES"));
    assert!(!registry.contains("REMOVED_APPS"));
}

#[test]
fn campaigns_exposes_templates_tab_and_mounts_shared_editor() {
    let root = find_root();
    let html = read_suite(&root, "campaigns/campaigns.html");
    for pattern in [
        r#"data-view="templates""#,
        r#"id="templates-view""#,
        r#"id="campaigns-templates-host""#,
        r#"data-i18n="campaigns-templates""#,
    ] {
        assert!(compile_regex(pattern).is_match(&html));
    }
    must_all(
        &html,
        &[
            "/suite/templates/templates-core.js",
            "/suite/templates/templates-editor.js",
            "/suite/campaigns/campaigns-tabs.js",
        ],
        "campaigns templates scripts",
    );
}

#[test]
fn templates_and_campaigns_labels_exist_in_every_locale() {
    let root = find_root();
    let keys = [
        "campaign-new",
        "campaigns-all",
        "campaigns-lists",
        "campaigns-templates",
        "campaigns-title",
        "templates-title",
        "templates-moved-to-campaigns",
        "templates-open-in-campaigns",
    ];
    for locale in LOCALES {
        let text = read_repo(
            &root,
            &format!("botlib/locales/{locale}/ui-apps-runtime.ftl"),
        );
        for key in keys {
            let pattern = format!("(?m)^{} =", regex::escape(key));
            assert!(
                compile_regex(&pattern).is_match(&text),
                "{locale} defines {key}"
            );
        }
    }
}

#[test]
fn tab_url_mounts_editor_and_opens_linked_template() {
    let mut sim = TabsSim::new("?tab=templates&template=tpl-1");
    assert!(sim.active[2]);
    assert_eq!(sim.aria[2], "true");
    assert!(sim.views_active[2]);
    assert!(!sim.views_active[0]);
    assert_eq!(sim.mounted_context.as_deref(), Some("campaigns"));
    assert!(sim.mounted_root_is_host);
    assert_eq!(sim.last_url.as_deref(), Some("/campaigns?tab=templates&template=tpl-1"));
    assert_eq!(sim.opened, vec![("tpl-1".to_string(), "edit".to_string())]);

    let root = find_root();
    let tabs_js = read_suite(&root, "campaigns/campaigns-tabs.js");
    must_all(
        &tabs_js,
        &[
            "openTemplate(opts.template, opts.mode || \"edit\")",
            "context: \"campaigns\"",
            "campaigns-templates-host",
            "gb:deep-link",
        ],
        "campaigns tabs controller",
    );
}

#[test]
fn preview_deep_link_opens_same_tab_in_preview_mode() {
    let sim = TabsSim::new("?tab=templates&template_id=tpl-9&mode=preview");
    assert_eq!(sim.opened, vec![("tpl-9".to_string(), "preview".to_string())]);
    assert_eq!(
        sim.last_url.as_deref(),
        Some("/campaigns?tab=templates&template=tpl-9&mode=preview")
    );
}

#[test]
fn open_campaigns_window_reacts_to_deep_link_event() {
    let mut sim = TabsSim::new("?tab=all");
    sim.deep_link("campaigns", "templates", "tpl-2");
    assert!(sim.active[2]);
    assert_eq!(sim.opened, vec![("tpl-2".to_string(), "edit".to_string())]);
}
