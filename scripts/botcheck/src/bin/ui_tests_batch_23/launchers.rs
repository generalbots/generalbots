use super::support::{contains, matches, suite};

#[derive(Clone)]
struct LauncherSpec {
    id: &'static str,
    file: &'static str,
    hx_get: &'static str,
    category: &'static str,
}

const LAUNCHERS: [LauncherSpec; 4] = [
    LauncherSpec { id: "assistant", file: "assistant/assistant-launcher.js", hx_get: "/suite/assistant/assistant.html", category: "ai" },
    LauncherSpec { id: "biometry", file: "biometry/biometry-launcher.js", hx_get: "/suite/biometry/biometry.html", category: "business" },
    LauncherSpec { id: "brazil", file: "brazil/brazil-launcher.js", hx_get: "/suite/brazil/brazil.html", category: "business" },
    LauncherSpec { id: "dashboards", file: "dashboards/dashboards-launcher.js", hx_get: "/suite/dashboards/dashboards.html", category: "business" },
];

#[derive(Clone)]
struct AppEntry {
    id: String,
    preview: bool,
    launcher_visibility: String,
    admin: bool,
    internal: bool,
    category: String,
    core: bool,
    icon: String,
    hx_get: String,
    enabled: bool,
}

fn launcher_entry(spec: &LauncherSpec) -> AppEntry {
    AppEntry {
        id: spec.id.into(),
        preview: true,
        launcher_visibility: "preview".into(),
        admin: false,
        internal: false,
        category: spec.category.into(),
        core: false,
        icon: format!("<path id=\"{}\"/>", spec.id),
        hx_get: spec.hx_get.into(),
        enabled: true,
    }
}

fn embedded_registry() -> Vec<AppEntry> {
    vec![
        AppEntry { id: "settings".into(), preview: false, launcher_visibility: String::new(), admin: false, internal: false, category: "system".into(), core: true, icon: "<circle/>".into(), hx_get: "/suite/settings/index.html".into(), enabled: true },
        AppEntry { id: "chat".into(), preview: false, launcher_visibility: String::new(), admin: false, internal: false, category: "ai".into(), core: false, icon: "<path/>".into(), hx_get: "/suite/partials/chat.html".into(), enabled: true },
        AppEntry { id: "lists".into(), preview: false, launcher_visibility: String::new(), admin: false, internal: false, category: "business".into(), core: false, icon: "<path/>".into(), hx_get: "/suite/lists/lists.html".into(), enabled: true },
        AppEntry { id: "events".into(), preview: false, launcher_visibility: String::new(), admin: true, internal: false, category: "system".into(), core: false, icon: "<path/>".into(), hx_get: "/suite/events/events.html".into(), enabled: true },
        AppEntry { id: "preview".into(), preview: false, launcher_visibility: String::new(), admin: false, internal: true, category: "tools".into(), core: false, icon: "<circle/>".into(), hx_get: "/suite/partials/preview.html".into(), enabled: true },
    ]
}

fn ensure_launcher(registry: &mut Option<Vec<AppEntry>>, entry: AppEntry) {
    if let Some(list) = registry {
        if list.iter().any(|item| item.id == entry.id) {
            return;
        }
        list.push(entry);
    }
}

fn is_discoverable(entry: &AppEntry, admin_opt: bool, shell_admin: bool) -> bool {
    if entry.internal || entry.launcher_visibility == "internal" {
        return false;
    }
    if entry.admin || entry.launcher_visibility == "admin" {
        return admin_opt && shell_admin;
    }
    true
}

fn start_menu_html(
    registry: &[AppEntry],
    product_apps: Option<&[String]>,
    preview_on: bool,
    shell_admin: bool,
) -> String {
    let allowed: Vec<String> = product_apps
        .map(|apps| apps.iter().map(|id| id.to_lowercase()).collect())
        .unwrap_or_default();
    let mut html = String::new();
    for app in registry {
        let listable = if app.internal || app.launcher_visibility == "internal" {
            false
        } else if app.admin || app.launcher_visibility == "admin" {
            shell_admin
        } else if app.preview || app.launcher_visibility == "preview" {
            preview_on && allowed.iter().any(|id| *id == app.id.to_lowercase())
        } else {
            true
        };
        if !listable {
            continue;
        }
        if product_apps.is_some() && !app.preview && !app.core && app.hx_get.is_empty() {
            continue;
        }
        if let Some(apps) = product_apps {
            if !app.preview && !app.core && !apps.iter().any(|id| id == &app.id) {
                continue;
            }
        }
        html.push_str(&format!("<div data-app-id=\"{}\"></div>", app.id));
    }
    html
}

#[test]
fn launchers_registration_eligibility_and_start_menu() {
    let registry_src = suite("js/window-manager/01_registry.js");
    let compat_src = suite("js/window-manager/01b_compat.js");
    let menu_src = suite("js/window-manager/05_start_menu.js");
    contains(&registry_src, "function refreshAppsCatalog()", "catalog refresh exported");
    contains(&registry_src, "gb-apps-catalog-loaded", "catalog event published");
    contains(&registry_src, "function canSeeAdminApps()", "role check present");
    contains(&compat_src, "function isDiscoverableApp(entry, opts)", "discoverability policy");
    contains(&compat_src, "if (entry.admin === true || entry.launcher_visibility === \"admin\")", "admin branch");
    contains(&compat_src, "opts && opts.admin === true && WM.canSeeAdminApps", "admin opt-in requires role");
    contains(&menu_src, "const previewAllowed = allowedIds(productApps)", "preview allow list");
    contains(&menu_src, "const previewOn = !!(window.GBPreviewMode && window.GBPreviewMode.isOn())", "preview mode gate");
    contains(&menu_src, "return previewOn && previewAllowed.has(String(app.id).toLowerCase())", "preview requires opt-in");
    contains(&menu_src, "if (app.internal === true || app.launcher_visibility === \"internal\") return false;", "internal hidden");
    contains(&menu_src, "if (app.admin === true || app.launcher_visibility === \"admin\")", "admin branch in menu");

    for spec in &LAUNCHERS {
        let src = suite(spec.file);
        contains(&src, &format!("id: \"{}\"", spec.id), "launcher id");
        contains(&src, &format!("hxGet: \"{}\"", spec.hx_get), "launcher hxGet");
        contains(&src, &format!("category: \"{}\"", spec.category), "launcher category");
        contains(&src, "enabled: true", "launcher enabled");
        contains(&src, "preview: true", "launcher preview flag");
        contains(&src, "launcher_visibility: \"preview\"", "launcher preview visibility");
        contains(&src, "if (!Array.isArray(list)) return;", "launcher waits for registry");
        contains(&src, "list[i] && list[i].id === APP.id", "launcher dedupe");
        contains(&src, "gb-apps-catalog-loaded", "launcher listens for catalog");
        contains(&src, "window.setTimeout(ensure, 50)", "launcher DOMContentLoaded fallback");
        assert!(!registry_src.contains(&format!("id: \"{}\"", spec.id)), "{} not hard-coded", spec.id);
        matches(&src, r"icon:\s*'<[^']+>'", "launcher inline icon");
    }

    let mut live_registry: Option<Vec<AppEntry>> = None;
    ensure_launcher(&mut live_registry, launcher_entry(&LAUNCHERS[0]));
    assert!(live_registry.is_none(), "launchers wait instead of creating registry");
    let base = embedded_registry();
    live_registry = Some(base.clone());
    for spec in &LAUNCHERS {
        ensure_launcher(&mut live_registry, launcher_entry(spec));
    }
    let list = live_registry.clone().unwrap_or_default();
    for spec in &LAUNCHERS {
        let entries: Vec<&AppEntry> = list.iter().filter(|app| app.id == spec.id).collect();
        assert_eq!(entries.len(), 1, "{} registers once", spec.id);
        let entry = entries[0];
        assert_eq!(entry.hx_get, spec.hx_get);
        assert_eq!(entry.category, spec.category);
        assert!(entry.preview && entry.launcher_visibility == "preview");
        assert!(entry.enabled && !entry.icon.is_empty());
        assert!(is_discoverable(entry, false, false));
    }
    ensure_launcher(&mut live_registry, launcher_entry(&LAUNCHERS[0]));
    let relisted = live_registry.clone().unwrap_or_default();
    assert_eq!(relisted.iter().filter(|app| app.id == "assistant").count(), 1);

    let events = list.iter().find(|app| app.id == "events").cloned();
    let preview = list.iter().find(|app| app.id == "preview").cloned();
    let Some(events_entry) = events else { assert!(false, "events entry missing"); return; };
    let Some(preview_entry) = preview else { assert!(false, "preview entry missing"); return; };
    assert!(!is_discoverable(&events_entry, false, false));
    assert!(!is_discoverable(&events_entry, true, false), "opting in without role cannot see admin");
    assert!(!is_discoverable(&preview_entry, false, false));
    assert!(is_discoverable(&events_entry, true, true));

    let registry = {
        let mut all = embedded_registry();
        for spec in &LAUNCHERS {
            all.push(launcher_entry(spec));
        }
        all
    };
    let listed = |html: &str, id: &str| html.contains(&format!("data-app-id=\"{id}\""));
    let apps: Vec<String> = ["chat", "lists", "assistant", "biometry", "brazil", "dashboards", "events", "preview", "minutes"]
        .iter().map(|s| s.to_string()).collect();
    let off = start_menu_html(&registry, Some(&apps), false, false);
    for spec in &LAUNCHERS {
        assert!(!listed(&off, spec.id), "{} hidden while preview off", spec.id);
    }
    assert!(!listed(&off, "events") && !listed(&off, "preview"));
    let no_product = start_menu_html(&registry, None, false, false);
    for spec in &LAUNCHERS {
        assert!(!listed(&no_product, spec.id), "{} hidden without product registry", spec.id);
    }
    assert!(listed(&no_product, "settings"), "core app lists without product registry");
    let preview_no_product = start_menu_html(&registry, None, true, false);
    for spec in &LAUNCHERS {
        assert!(!listed(&preview_no_product, spec.id), "{} needs product opt-in", spec.id);
    }
    let no_apps: [String; 0] = [];
    let empty_product = start_menu_html(&registry, Some(&no_apps), true, false);
    for spec in &LAUNCHERS {
        assert!(!listed(&empty_product, spec.id), "{} hidden with empty registry", spec.id);
    }
    let on = start_menu_html(&registry, Some(&apps), true, false);
    for spec in &LAUNCHERS {
        assert!(listed(&on, spec.id), "{} listed with preview+registry", spec.id);
    }
    assert!(listed(&on, "chat") && !listed(&on, "events") && !listed(&on, "preview"));
    let admin_on = start_menu_html(&registry, Some(&apps), true, true);
    assert!(listed(&admin_on, "events") && !listed(&admin_on, "preview"));
}

