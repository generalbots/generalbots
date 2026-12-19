use crate::apps_ui::batch_31::folder_root::support::read_repo;
use regex::Regex;

const LOCALES: [&str; 10] = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
const KEYS: [&str; 5] = [
    "store-detail-openable",
    "store-action-preview",
    "store-open-not-compiled",
    "store-open-missing-component",
    "store-preview-opening",
];

#[derive(Clone, Debug, Default)]
struct AppInfo {
    id: String,
    title: String,
    compiled: bool,
    available: bool,
    url: String,
    openable: Option<bool>,
    open_blocker: Option<String>,
    unavailable_reason: Option<String>,
}

impl AppInfo {
    fn base() -> Self {
        Self {
            id: "calendar".to_string(),
            title: "Calendar".to_string(),
            compiled: true,
            available: true,
            url: "/suite/calendar/calendar.html".to_string(),
            openable: Some(true),
            open_blocker: Some(String::new()),
            unavailable_reason: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Verdict {
    openable: bool,
    blocker: String,
}

fn has_route(url: &str) -> bool {
    let route = url.trim();
    !route.is_empty() && !route.starts_with('#')
}

fn verdict(app: Option<&AppInfo>) -> Verdict {
    let mut blocker = app
        .and_then(|app| app.open_blocker.clone())
        .unwrap_or_default();
    if blocker.is_empty() {
        if let Some(app) = app {
            if !app.compiled {
                blocker = "not_compiled".to_string();
            } else if !app.available {
                blocker = "missing_component".to_string();
            } else if !has_route(&app.url) {
                blocker = "no_route".to_string();
            }
        }
    }
    if let Some(app) = app {
        if app.openable == Some(false) && blocker.is_empty() {
            blocker = "blocked".to_string();
        }
    }
    let openable = app.is_some()
        && blocker.is_empty()
        && app.and_then(|app| app.openable) != Some(false);
    Verdict { openable, blocker }
}

fn label(app: Option<&AppInfo>, result: &Verdict) -> String {
    let reason = app.and_then(|app| app.unavailable_reason.clone());
    match result.blocker.as_str() {
        "not_compiled" => "This build does not include the app.".to_string(),
        "missing_component" => reason
            .filter(|text| !text.is_empty())
            .unwrap_or_else(|| "This deployment installs no component the app needs.".to_string()),
        "no_route" => "This app has no launch route in the current deployment.".to_string(),
        _ => reason
            .filter(|text| !text.is_empty())
            .unwrap_or_else(|| "This app cannot run in the current deployment.".to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registry_declares_launch_contract_and_blocker_order() {
        let launch = read_repo("botserver/src/apps/registry/launch.rs");
        for variant in ["NotCompiled", "MissingComponent", "NoRoute"] {
            assert!(
                launch.contains(&format!("    {variant},")),
                "missing blocker {variant}"
            );
        }
        for code in ["not_compiled", "missing_component", "no_route"] {
            assert!(
                launch.contains(&format!("\"{code}\"")),
                "missing wire code {code}"
            );
        }
        let compiled = launch.find("if !compiled");
        let available = launch.find("if !available");
        let route = launch.find("if !has_launch_route");
        assert!(
            matches!((compiled, available, route), (Some(build), Some(component), Some(launch_route))
                if component > build && launch_route > component),
            "blocker order must be build, component, route"
        );
        assert!(launch.contains("pub fn has_launch_route"), "route predicate is exported");
    }

    #[test]
    fn catalog_publishes_one_openable_verdict_beside_flags() {
        let catalog = read_repo("botserver/src/apps/catalog_handler.rs");
        assert!(catalog.contains("registry::launch_blocker(compiled, available, &a.url)"));
        assert!(catalog.contains("\"openable\": open_blocker.is_none()"));
        assert!(catalog.contains("\"open_blocker\": open_blocker.map(registry::OpenBlocker::code)"));
        let dynamic = read_repo("botserver/src/apps/bot_launcher_apps.rs");
        assert!(dynamic.contains("\"openable\": true"));
        assert!(dynamic.contains("\"open_blocker\": serde_json::Value::Null"));
    }

    #[test]
    fn store_preview_carries_verdict_blocker_and_preview_action() {
        let store = read_repo("botui/ui/suite/store/store.js");
        let checks = [
            ("openable: a.openable !== false", "catalog verdict dropped"),
            ("open_blocker: a.open_blocker", "blocker code dropped"),
            ("store-detail-openable", "detail sheet has no verdict row"),
            ("storeDetailPreview", "detail sheet has no preview button"),
            ("store-action-preview", "preview action has no label"),
            ("store-app-blocked", "blocked cards stay silent"),
            ("if (!openVerdict(app).openable)", "install/open action does not honour verdict"),
            ("previewApp(app)", "preview action is not bound"),
            ("openability: openVerdict", "verdict is not testable"),
            ("openDeepLink(app.id", "preview must resolve through the shared deep link"),
        ];
        for (needle, label) in checks {
            assert!(store.contains(needle), "store.js missing: {label}");
        }
        let html = read_repo("botui/ui/suite/store/store.html");
        assert!(html.contains("openability.js"), "page does not load the contract");
        let contract = html.find("openability.js").unwrap_or(usize::MAX);
        let store_pos = html.find("store.js").unwrap_or(usize::MAX);
        assert!(contract < store_pos, "the contract must load before the store");
    }

    #[test]
    fn every_locale_translates_the_new_preview_strings() {
        for locale in LOCALES {
            let text = read_repo(&format!("botlib/locales/{locale}/apps.ftl"));
            for key in KEYS {
                let pattern = match Regex::new(&format!("(?m)^{} = .+", regex::escape(key))) {
                    Ok(pattern) => pattern,
                    Err(_) => continue,
                };
                assert!(pattern.is_match(&text), "{locale} is missing {key}");
            }
        }
    }

    #[test]
    fn verdict_matches_build_component_route_and_server_override() {
        let base = AppInfo::base();
        assert_eq!(base.id, "calendar");
        assert_eq!(base.title, "Calendar");
        assert!(verdict(Some(&base)).openable, "a complete app opens");

        let mut app = base.clone();
        app.compiled = false;
        assert_eq!(verdict(Some(&app)).blocker, "not_compiled", "uncompiled app must be blocked");

        let mut app = base.clone();
        app.available = false;
        assert_eq!(verdict(Some(&app)).blocker, "missing_component", "missing component must be blocked");

        let mut app = base.clone();
        app.url.clear();
        assert_eq!(verdict(Some(&app)).blocker, "no_route", "no route must be blocked");

        let mut app = base.clone();
        app.url = "#panel".to_string();
        assert_eq!(verdict(Some(&app)).blocker, "no_route", "fragment placeholders are not routes");

        let mut app = base.clone();
        app.openable = Some(false);
        app.open_blocker = Some("missing_component".to_string());
        let result = verdict(Some(&app));
        assert_eq!(result.blocker, "missing_component", "server verdict wins");
        assert!(!result.openable);

        let helper = read_repo("botui/ui/suite/store/openability.js");
        assert!(helper.contains("not_compiled"));
        assert!(helper.contains("missing_component"));
        assert!(helper.contains("no_route"));
    }

    #[test]
    fn blocker_text_names_real_cause() {
        let mut app = AppInfo {
            title: "Mail".to_string(),
            unavailable_reason: Some("Needs the mail server (Stalwart)".to_string()),
            ..AppInfo::default()
        };
        assert_eq!(app.title, "Mail");
        assert!(label(Some(&app), &Verdict { openable: false, blocker: "not_compiled".to_string() }).contains("does not include"));
        assert!(label(Some(&app), &Verdict { openable: false, blocker: "missing_component".to_string() }).contains("Stalwart"));
        assert!(label(Some(&app), &Verdict { openable: false, blocker: "no_route".to_string() }).contains("no launch route"));
        app.unavailable_reason = None;
        assert!(label(None, &Verdict { openable: false, blocker: "missing_component".to_string() }).contains("installs no component"));
    }

    #[test]
    fn store_export_and_older_catalogs_keep_contract() {
        let broken = AppInfo {
            compiled: false,
            available: true,
            url: "/suite/x.html".to_string(),
            openable: Some(true),
            open_blocker: Some(String::new()),
            ..AppInfo::default()
        };
        let result = verdict(Some(&broken));
        assert!(!result.openable && result.blocker == "not_compiled");
        let legacy = AppInfo {
            compiled: true,
            available: true,
            url: "/suite/x.html".to_string(),
            openable: None,
            open_blocker: None,
            ..AppInfo::default()
        };
        assert!(verdict(Some(&legacy)).openable, "a catalog without openable keeps working");
        let helper = read_repo("botui/ui/suite/store/openability.js");
        assert!(helper.contains("window.GBStoreOpenability = { verdict: verdict, label: label };"));
    }
}
