use super::support::{require_match, require_text, suite};

const PRODUCT_APPS: [&str; 6] = ["drive", "terminal", "integrations", "chat", "sheet", "editor"];

#[derive(Clone, Debug)]
struct App {
    id: &'static str,
    title: &'static str,
    hx_get: &'static str,
}

fn full_registry() -> Vec<App> {
    let mut apps = Vec::new();
    for id in PRODUCT_APPS {
        apps.push(App { id, title: id, hx_get: "/suite/product" });
    }
    apps.push(App { id: "retail", title: "Retail", hx_get: "/suite/retail/retail.html" });
    apps.push(App { id: "kyc", title: "KYC", hx_get: "/suite/kyc/kyc.html" });
    apps
}

fn filtered_registry(full: &[App]) -> Vec<App> {
    full.iter()
        .filter(|app| PRODUCT_APPS.contains(&app.id))
        .cloned()
        .collect()
}

fn resolve_launch_app<'a>(id: &str, visible: Option<&'a [App]>, full: &'a [App]) -> Option<&'a App> {
    let visible_list = visible.unwrap_or(full);
    let fallback = full.iter().find(|app| app.id == id);
    for app in visible_list {
        if app.id != id {
            continue;
        }
        if !app.hx_get.is_empty() || fallback.is_none() {
            return Some(app);
        }
        break;
    }
    fallback
}

#[derive(Clone, Debug, PartialEq)]
struct Launch {
    id: String,
    title: String,
    hx_get: Option<String>,
    width: Option<i64>,
    height: Option<i64>,
}

fn launch_from_menu(
    id: &str,
    title: &str,
    hx_get_arg: &str,
    opts: (Option<i64>, Option<i64>),
    visible: Option<&[App]>,
    full: &[App],
) -> Launch {
    let app = resolve_launch_app(id, visible, full);
    let title = if title.is_empty() {
        app.map(|a| a.title.to_string()).unwrap_or_else(|| id.to_string())
    } else {
        title.to_string()
    };
    let hx = if !hx_get_arg.is_empty() {
        Some(hx_get_arg.to_string())
    } else {
        app.and_then(|a| if a.hx_get.is_empty() { None } else { Some(a.hx_get.to_string()) })
    };
    Launch {
        id: id.to_string(),
        title,
        hx_get: hx,
        width: opts.0,
        height: opts.1,
    }
}

fn fetch_url(launch: &Launch, timestamp: i64) -> Option<String> {
    launch.hx_get.as_ref().map(|hx| {
        let sep = if hx.contains('?') { '&' } else { '?' };
        format!("{hx}{sep}_={timestamp}")
    })
}

fn menu_tile_ids(visible: &[App], product_on: bool) -> Vec<&'static str> {
    visible
        .iter()
        .filter(|app| !product_on || PRODUCT_APPS.contains(&app.id))
        .map(|app| app.id)
        .collect()
}

#[test]
fn launcher_registry_fallback_resolves_filtered_apps() {
    let start = suite("js/window-manager/05_start_menu.js");
    let registry = suite("js/window-manager/01_registry.js");
    let deeplinks = suite("js/window-manager/06_deeplinks.js");
    let chrome = suite("js/window-manager/03_window_chrome.js");
    let core = suite("js/window-manager/02_class_core.js");

    require_match(&registry, r##"id: "retail", title: "Retail", category: "business", color: "#ec4899", hxGet: "/suite/retail/retail\.html""##, "retail registry entry");
    require_match(&registry, r##"id: "kyc", title: "KYC", category: "business", color: "#64748b", hxGet: "/suite/kyc/kyc\.html""##, "kyc registry entry");
    require_text(&registry, "WM.APPS_REGISTRY = APPS_REGISTRY;", "unfiltered registry exposed");
    require_text(&registry, "window.APPS_REGISTRY = merged;", "product filtered registry exposed");
    require_text(&start, "function resolveLaunchApp(id) {", "launch resolver");
    require_text(&start, "var visible = window.APPS_REGISTRY || APPS_REGISTRY || [];", "visible registry lookup");
    require_text(&start, "var full = WM.APPS_REGISTRY || [];", "fallback to full registry");
    require_text(&start, "return fallback;", "fallback returned");
    require_text(&start, "const app = resolveLaunchApp(id);", "launch uses resolver");
    require_text(&start, "if (!hxGet && app && typeof app.hxGet === \"string\") hxGet = app.hxGet;", "hxGet filled from registry");
    require_text(&start, "fetch(hxGet + sep + \"_=\" + Date.now())", "cache-busted hxGet fetch");
    require_text(&start, "if (body) this._injectBodyContent(id, html);", "fetched markup injected");
    require_text(&start, "if (hxGet && typeof hxGet === \"object\") {", "geometry third arg normalized");
    require_text(&start, "const enabledApps = productApps ? allowedIds(productApps) : null;", "start menu product filter");
    require_text(&start, "return enabledApps.has(a.id);", "menu tiles filtered by product");
    require_text(&start, "launchFromMenu('${app.id}', '${label", "menu carries explicit hxGet");
    require_text(&core, "class WindowManager", "window manager core loaded");
    require_text(&deeplinks, "getWindow", "getWindow module");
    require_text(&chrome, "_injectBodyContent", "chrome injection hook");

    let full = full_registry();
    let visible = filtered_registry(&full);
    let visible_ids: Vec<&str> = visible.iter().map(|app| app.id).collect();
    assert!(!visible_ids.contains(&"retail"), "retail absent from filtered launcher registry");
    assert!(!visible_ids.contains(&"kyc"), "kyc absent from filtered launcher registry");
    assert!(full.iter().any(|app| app.id == "retail"), "unfiltered registry addresses retail");
    assert!(full.iter().any(|app| app.id == "kyc"), "unfiltered registry addresses kyc");

    let retail = launch_from_menu("retail", "Retail", "", (None, None), Some(&visible), &full);
    assert_eq!(retail.title, "Retail");
    assert!(fetch_url(&retail, 1234).map(|u| u.starts_with("/suite/retail/retail.html?")).unwrap_or(false));
    assert!(!fetch_url(&retail, 1234).unwrap_or_default().contains("partials/retail.html"));

    let kyc = launch_from_menu("kyc", "KYC", "", (None, None), Some(&visible), &full);
    assert_eq!(kyc.title, "KYC", "explicit title wins");
    assert!(fetch_url(&kyc, 1234).map(|u| u.starts_with("/suite/kyc/kyc.html?")).unwrap_or(false));

    let restored = launch_from_menu("kyc", "KYC", "", (Some(980), Some(640)), Some(&visible), &full);
    assert_eq!(restored.title, "KYC", "restore with geometry keeps title");
    assert_eq!((restored.width, restored.height), (Some(980), Some(640)));
    assert!(fetch_url(&restored, 99).map(|u| u.starts_with("/suite/kyc/kyc.html?")).unwrap_or(false));

    // Reload restore can fire before window.APPS_REGISTRY exists at all.
    let before_rebuild = launch_from_menu("retail", "Retail", "", (None, None), None, &full);
    assert!(fetch_url(&before_rebuild, 7).map(|u| u.starts_with("/suite/retail/retail.html?")).unwrap_or(false));

    let ghost = launch_from_menu("ghost-app", "Ghost", "", (None, None), Some(&visible), &full);
    assert_eq!(ghost.title, "Ghost");
    assert_eq!(ghost.hx_get, None, "unknown id does not guess a URL");
    assert_eq!(fetch_url(&ghost, 1), None);

    let tiles = menu_tile_ids(&visible, true);
    assert!(tiles.contains(&"chat"), "product app remains listed");
    assert!(!tiles.contains(&"retail"), "retail stays out of start menu");
    assert!(!tiles.contains(&"kyc"), "kyc stays out of start menu");
}
