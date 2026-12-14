use super::{all_apps, LauncherVisibility};
use std::collections::HashSet;

/// #2097/#2234 — "Always visible" list of the 7.0 launcher, extended by
/// #2234 so core office/business apps are supported and always available in
/// normal (non-preview) sessions. The registry entries must match this.
const ALWAYS_VISIBLE_7_0: &[&str] = &[
    "chat",
    "drive",
    // #3424 — one Clock surface: the duplicate `clock-widget` entry is
    // gone and the app id `clock` takes its place in every launcher.
    "clock",
    "jukebox",
    "player",
    "calculator",
    "browser",
    "notes",
    "notepad",
    "photos",
    "timer",
    "weather",
    "integrations",
    "settings",
    "docs",
    "sheet",
    "slides",
    "paper",
    "xrm",
    "billing",
    "products",
    "tasks",
    "calendar",
    "mail",
    "translation",
];

/// #2097 — apps the launcher lists only while Preview mode is on.
const PREVIEW_7_0: &[&str] = &[
    "canvas",
    "migration",
    "goals",
    "analytics",
    "approvals",
    "attendant",
    "automations",
    "banking",
    "campaigns",
    "designer",
    "fraud",
    "handoff",
    "hr",
    "kyc",
    "learn",
    "lists",
    "meet",
    "memory",
    "monitoring",
    "o365",
    "people",
    "plan",
    "plugins",
    "pos",
    "project",
    "recycle",
    "retail",
    "social",
    "store",
    "tax",
    "tickets",
    "timeclock",
    "vault",
    "vibe",
    "video",
    "vision",
    "workspace",
];

/// Registry entries that the issue does not name. They stay preview-only:
/// the issue's "always visible" list is exhaustive, so anything it does
/// not name can never be always visible. Listing them here (instead of
/// letting them pass silently) makes a new unclassified registry entry
/// fail the guard.
const REGISTRY_ONLY: &[&str] = &[
    "about", "database", "desktop", "editor", "research", "terminal",
];

/// #3377 — Minutes lives inside Meet's meeting details; the id stays so an
/// authorized deep link (and the Minutes tab) still opens it.
/// #3378 — Preview is contextual (it opens a specific file), never a
/// launcher entry.
const INTERNAL_7_0: &[&str] = &["minutes", "preview"];

/// #3436 — the Office "Events" tile is really the admin event-stream
/// console. Only an administrator launcher lists it.
const ADMIN_7_0: &[&str] = &["events"];

fn registry_visibility() -> std::collections::HashMap<String, LauncherVisibility> {
    all_apps()
        .into_iter()
        .map(|app| (app.id, app.launcher_visibility))
        .collect()
}

/// The guard: the two 7.0 lists and the registry must agree, and every
/// registry app must be classified exactly once (one enum value per
/// entry), so no launcher can disagree with another about an app.
#[test]
fn every_registry_app_is_in_exactly_one_launcher_list() {
    let registry = registry_visibility();
    assert!(!registry.is_empty(), "the app registry is empty");

    let mut seen: HashSet<&str> = HashSet::new();
    let mut unknown: Vec<&str> = Vec::new();
    let mut misplaced: Vec<String> = Vec::new();

    let classes: [(&str, LauncherVisibility, &[&str]); 4] = [
        ("always", LauncherVisibility::Always, ALWAYS_VISIBLE_7_0),
        ("preview", LauncherVisibility::Preview, PREVIEW_7_0),
        ("internal", LauncherVisibility::Internal, INTERNAL_7_0),
        ("admin", LauncherVisibility::Admin, ADMIN_7_0),
    ];
    for (label, expected, ids) in classes {
        for id in ids {
            assert!(seen.insert(*id), "{id} is listed twice in the 7.0 lists");
            match registry.get(*id) {
                None => unknown.push(*id),
                Some(actual) if *actual == expected => {}
                Some(actual) => {
                    misplaced.push(format!("{id} (issue: {label}, registry: {actual:?})"))
                }
            }
        }
    }

    assert!(
        unknown.is_empty(),
        "the launcher lists name apps missing from the registry: {}",
        unknown.join(", ")
    );
    assert!(
        misplaced.is_empty(),
        "registry disagrees with the launcher lists: {}",
        misplaced.join(", ")
    );

    let extras: HashSet<&str> = REGISTRY_ONLY.iter().copied().collect();
    let unclassified: Vec<&str> = registry
        .keys()
        .map(String::as_str)
        .filter(|id| !seen.contains(id) && !extras.contains(id))
        .collect();
    assert!(
        unclassified.is_empty(),
        "registry apps in neither a launcher list nor REGISTRY_ONLY: {}",
        unclassified.join(", ")
    );
    for id in REGISTRY_ONLY {
        match registry.get(*id) {
            None => panic!("REGISTRY_ONLY names a missing app: {id}"),
            Some(LauncherVisibility::Preview) => {}
            Some(LauncherVisibility::Always) => {
                panic!("{id} is registry-only, so it cannot be always visible")
            }
            Some(other) => panic!("{id} is registry-only, so it cannot be {other:?}"),
        }
    }
}

/// #3424/#3430/#3432 — the duplicate widget and the two dead apps are
/// gone; a link to any of them must resolve through the frontend alias
/// map instead of reappearing in the catalog.
#[test]
fn removed_apps_are_not_registered() {
    for removed in ["clock-widget", "concierge", "compliance"] {
        assert!(
            all_apps().iter().all(|app| app.id != removed),
            "`{removed}` was removed from the product but is still registered"
        );
    }
}

/// `.product` must not carry its own copy of the always-visible list: the
/// `apps=` line has to match the registry flag (#2097). A new always-visible
/// entry without a `.product` update fails here.
#[test]
fn product_apps_line_matches_the_registry_flag() {
    // Core surfaces are always available and must not be listed in apps=.
    const CORE_APPS: &[&str] = &["about", "settings", "auth"];
    for (label, raw) in [
        (".product", include_str!("../../../.product")),
        (
            ".product.desktop-local",
            include_str!("../../../.product.desktop-local"),
        ),
    ] {
        let line = raw
            .lines()
            .find(|line| line.starts_with("apps="))
            .unwrap_or_else(|| panic!("{label} has no apps= line"));
        let declared: HashSet<&str> = line
            .trim_start_matches("apps=")
            .split(',')
            .map(str::trim)
            .filter(|id| !id.is_empty())
            .collect();
        let expected: HashSet<&str> = ALWAYS_VISIBLE_7_0
            .iter()
            .copied()
            .filter(|id| !CORE_APPS.contains(id))
            .collect();
        let mut only_product: Vec<&&str> = declared.difference(&expected).collect();
        let mut only_registry: Vec<&&str> = expected.difference(&declared).collect();
        only_product.sort();
        only_registry.sort();
        assert!(
                only_product.is_empty() && only_registry.is_empty(),
                "{label} apps= disagrees with the registry flag — only in {label}: {only_product:?}, only in the registry: {only_registry:?}"
            );
    }
}
