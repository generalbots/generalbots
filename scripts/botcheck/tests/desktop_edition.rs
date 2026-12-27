//! Offline validation for the #4179 Desktop Edition epic.
//!
//! Checks the shared app catalog, file association inventory, desktop launch
//! request host, launcher/Settings surfaces, tray integration and Linux
//! install/uninstall artifact cleanup. No Node, Python or Tauri runtime needed.

use regex::Regex;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."))
}

fn read(root: &Path, relative: &str) -> String {
    fs::read_to_string(root.join(relative))
        .unwrap_or_else(|error| panic!("could not read {relative}: {error}"))
}

fn assert_contains(haystack: &str, needle: &str, context: &str) {
    assert!(
        haystack.contains(needle),
        "{context} must contain {needle:?}"
    );
}

struct RegistryApp {
    id: String,
    title: String,
    category: String,
    route: String,
    icon: String,
    internal: bool,
    admin: bool,
}

fn parse_registry(source: &str) -> Vec<RegistryApp> {
    // Every APPS_REGISTRY object is one line in 01_registry.js.
    let id_re = Regex::new(r#"(?m)^\s*\{\s*id:\s*"([^"]+)",\s*title:\s*"([^"]+)",\s*category:\s*"([^"]+)""#)
        .expect("id regex");
    let route_re = Regex::new(r#"hxGet:\s*"([^"]+)""#).expect("route regex");
    let icon_re = Regex::new(r#"icon:\s*'([^']+)'"#).expect("icon regex");
    let mut apps = Vec::new();
    for line in source.lines() {
        let Some(caps) = id_re.captures(line) else {
            continue;
        };
        let id = caps.get(1).map(|m| m.as_str()).unwrap_or_default();
        let title = caps.get(2).map(|m| m.as_str()).unwrap_or_default();
        let category = caps.get(3).map(|m| m.as_str()).unwrap_or_default();
        let route = route_re
            .captures(line)
            .and_then(|c| c.get(1))
            .map(|m| m.as_str().to_string())
            .unwrap_or_default();
        let icon = icon_re
            .captures(line)
            .and_then(|c| c.get(1))
            .map(|m| m.as_str().to_string())
            .unwrap_or_default();
        apps.push(RegistryApp {
            id: id.to_string(),
            title: title.to_string(),
            category: category.to_string(),
            route,
            icon,
            internal: line.contains("internal: true"),
            admin: line.contains("admin: true"),
        });
    }
    apps
}

fn registry_eligible(app: &RegistryApp) -> bool {
    if ["settings", "about", "auth", "events", "plugins", "preview", "minutes", "research"]
        .contains(&app.id.as_str())
    {
        return false;
    }
    !app.internal && !app.admin
}

fn parse_tsv(source: &str) -> Vec<Vec<String>> {
    source
        .lines()
        .skip(1)
        .filter(|line| !line.trim().is_empty())
        .map(|line| {
            line.split('\t')
                .map(|part| part.to_string())
                .collect::<Vec<String>>()
        })
        .collect()
}

fn route_file(route: &str) -> String {
    let path = route.split('?').next().unwrap_or(route);
    if let Some(rest) = path.strip_prefix('/') {
        format!("botui/ui/{rest}")
    } else {
        path.to_string()
    }
}

#[test]
fn desktop_catalog_is_derived_from_registry_and_packaging_manifest_matches() {
    let root = repo_root();
    let registry_source = read(&root, "botui/ui/suite/js/window-manager/01_registry.js");
    let apps = parse_registry(&registry_source);
    assert!(apps.len() >= 60, "registry parse found too few apps: {}", apps.len());
    let ids: Vec<&str> = apps.iter().map(|app| app.id.as_str()).collect();
    let unique: BTreeSet<&str> = ids.iter().copied().collect();
    assert_eq!(unique.len(), ids.len(), "duplicate registry app ids");

    let mut expected = BTreeMap::new();
    let mut registry_by_id = BTreeMap::new();
    for app in &apps {
        assert!(!app.route.is_empty(), "registry app {} has no route", app.id);
        assert!(!app.icon.is_empty(), "registry app {} has no icon markup", app.id);
        let target = route_file(&app.route);
        assert!(
            root.join(&target).is_file(),
            "registry app {} route target is missing: {target}",
            app.id
        );
        registry_by_id.insert(app.id.clone(), app);
        if registry_eligible(app) {
            expected.insert(app.id.clone(), app);
        }
    }
    for excluded in ["settings", "about", "preview", "minutes", "events", "plugins", "research"] {
        assert!(!expected.contains_key(excluded), "{excluded} must not be an ordinary app entry");
    }
    assert!(expected.contains_key("photos"), "Photos must remain an ordinary app entry");
    assert!(expected.contains_key("sheet"));
    assert!(expected.contains_key("docs"));
    assert!(expected.contains_key("slides"));

    // Launcher eligibility policy in JS includes the same exclusions.
    let catalog = read(&root, "botui/ui/suite/js/window-manager/01c_desktop_catalog.js");
    for needle in [
        "CORE_EXCLUDED",
        "CONTEXTUAL_EXCLUDED",
        "ADMIN_EXCLUDED",
        "PRODUCT_HIDDEN",
        "research: true",
        "desktopExclusionReason",
        "isDesktopEligible",
        "validateCatalog",
        "uploadWithoutConsent: false",
    ] {
        assert_contains(&catalog, needle, "desktop catalog");
    }
    assert_contains(&catalog, "settings: true", "desktop catalog");
    assert_contains(&catalog, "preview: true", "desktop catalog");
    assert_contains(&catalog, "events: true", "desktop catalog");

    let manifest = parse_tsv(&read(&root, "desktop/linux/apps.tsv"));
    let manifest_ids: BTreeSet<String> = manifest
        .iter()
        .map(|row| row.first().cloned().unwrap_or_default())
        .collect();
    assert_eq!(manifest.len(), manifest_ids.len(), "duplicate ids in desktop/linux/apps.tsv");
    let mut expected_ids: BTreeSet<String> = expected.keys().cloned().collect();
    // #4385 — Banking is marked internal in the registry (general entry points
    // open Integrations → Banking) but stays packaged and accepted by the
    // single-instance host so legacy record deep links still resolve.
    for deep_link in ["banking"] {
        let app = registry_by_id
            .get(deep_link)
            .unwrap_or_else(|| panic!("expected deep-linkable app {deep_link} in registry"));
        assert!(
            app.internal || app.admin,
            "{deep_link} is packaged outside launcher eligibility only while internal or admin"
        );
        expected_ids.insert(deep_link.to_string());
    }
    assert_eq!(manifest_ids, expected_ids, "desktop/linux/apps.tsv drifted from registry policy");
    for row in &manifest {
        assert_eq!(row.len(), 4, "bad desktop/linux/apps.tsv row: {row:?}");
        let app = registry_by_id.get(&row[0]).expect("manifest id exists in registry");
        assert_eq!(row[1], app.title, "title drift for {}", row[0]);
        assert_eq!(row[2], app.route, "route drift for {}", row[0]);
        assert_eq!(row[3], app.category, "category drift for {}", row[0]);
    }

    // Rust single-instance allowlist mirrors the eligible desktop app ids.
    let requests = read(&root, "botapp/src/desktop/requests.rs");
    let start = requests.find("pub const KNOWN_DESKTOP_APP_IDS").expect("known id list");
    let end = requests[start..].find("];").expect("known id list end") + start;
    let rust_ids: BTreeSet<String> = Regex::new(r#"\"([a-z0-9]+)\""#)
        .expect("rust id regex")
        .captures_iter(&requests[start..end])
        .filter_map(|caps| caps.get(1).map(|m| m.as_str().to_string()))
        .collect();
    assert_eq!(rust_ids, expected_ids, "Rust known app ids drifted from registry policy");
}

#[test]
fn file_association_catalog_covers_formats_and_matches_backend_and_linux_manifest() {
    let root = repo_root();
    let catalog = read(&root, "botui/ui/suite/js/window-manager/01c_desktop_catalog.js");
    let format_re = Regex::new(
        r#"\{ ext: "([^"]+)", mime: "([^"]+)", uti: "([^"]+)", family: "([^"]+)", target: "([^"]+)", capability: "([^"]+)", available: (true|false)(?:, reason: "([^"]*)")? \}"#,
    )
    .expect("format regex");
    let mut js_rows: Vec<Vec<String>> = Vec::new();
    for caps in format_re.captures_iter(&catalog) {
        let reason = caps.get(8).map(|m| m.as_str().to_string()).unwrap_or_default();
        js_rows.push(vec![
            caps.get(1).map(|m| m.as_str()).unwrap_or_default().to_string(),
            caps.get(2).map(|m| m.as_str()).unwrap_or_default().to_string(),
            caps.get(3).map(|m| m.as_str()).unwrap_or_default().to_string(),
            caps.get(4).map(|m| m.as_str()).unwrap_or_default().to_string(),
            caps.get(5).map(|m| m.as_str()).unwrap_or_default().to_string(),
            caps.get(6).map(|m| m.as_str()).unwrap_or_default().to_string(),
            caps.get(7).map(|m| m.as_str()).unwrap_or_default().to_string(),
            reason,
        ]);
    }
    assert!(js_rows.len() >= 28, "expected full file format inventory, got {}", js_rows.len());

    let required = [
        "docx", "doc", "odt", "rtf", "txt", "xlsx", "xls", "ods", "csv", "tsv", "pptx", "ppt",
        "odp", "jpg", "jpeg", "png", "gif", "webp", "bmp", "tiff", "svg", "heic", "avif",
    ];
    let mut exts = BTreeSet::new();
    for row in &js_rows {
        assert_eq!(row.len(), 8, "bad format row: {row:?}");
        let ext = &row[0];
        assert!(exts.insert(ext.clone()), "duplicate format extension {ext}");
        assert!(!row[1].is_empty() && !row[2].is_empty(), "missing MIME/UTI for {ext}");
        assert!(["editable", "view-only", "imported"].contains(&row[5].as_str()));
        assert!(row[6] == "true" || row[6] == "false");
        if row[6] == "false" {
            assert!(!row[7].is_empty(), "unavailable format {ext} must explain why");
        }
        assert!(["docs", "sheet", "slides", "photos"].contains(&row[4].as_str()));
    }
    for ext in required {
        assert!(exts.contains(ext), "missing required format {ext}");
    }
    for missing in ["pdf", "ppsx", "xlsb", "raw"] {
        let row = js_rows
            .iter()
            .find(|row| row[0] == missing)
            .unwrap_or_else(|| panic!("expected explicit unavailable row for {missing}"));
        assert_eq!(row[6], "false", "{missing} must be disabled until verified");
        assert!(!row[7].is_empty());
    }
    assert_contains(&catalog, "FAMILIES", "file association catalog");
    assert_contains(&catalog, "file-assoc-family-documents", "file association family labels");
    assert_contains(&catalog, "file-assoc-error-unsupported", "file association error keys");
    assert_contains(&catalog, "file-assoc-error-unavailable", "file association unavailable key");

    let manifest = parse_tsv(&read(&root, "desktop/linux/file-formats.tsv"));
    assert_eq!(manifest, js_rows, "desktop/linux/file-formats.tsv drifted from JS catalog");

    // Rust backend policy mirrors the same formats (ext/mime/uti/family/target/capability/available).
    let rust_catalog = read(&root, "botapp/src/desktop/associations/catalog.rs");
    let rust_runner = read(&root, "botapp/src/desktop/associations/runner/mod.rs");
    let rust_windows = read(&root, "botapp/src/desktop/associations/runner/windows.rs");
    let rust_macos = read(&root, "botapp/src/desktop/associations/runner/macos.rs");
    let rust_linux = read(&root, "botapp/src/desktop/associations/runner/linux.rs");
    let rust_apply = read(&root, "botapp/src/desktop/associations/apply.rs");
    let rust_mod = read(&root, "botapp/src/desktop/associations/mod.rs");
    let rust_tests = read(&root, "botapp/src/desktop/associations/tests.rs");
    let rust = [
        rust_catalog.as_str(),
        rust_runner.as_str(),
        rust_windows.as_str(),
        rust_macos.as_str(),
        rust_linux.as_str(),
        rust_apply.as_str(),
        rust_mod.as_str(),
        rust_tests.as_str(),
    ]
    .join("\n");
    let rust_re = Regex::new(
        r#"Format \{ ext: "([^"]+)", mime: "([^"]+)", uti: "([^"]+)", family: "([^"]+)", target: "([^"]+)", capability: "([^"]+)", available: (true|false), reason: (None|Some\("([^"]*)"\)) \}"#,
    )
    .expect("rust format regex");
    let mut rust_rows: Vec<Vec<String>> = Vec::new();
    for caps in rust_re.captures_iter(&rust_catalog) {
        let reason = caps.get(9).map(|m| m.as_str().to_string()).unwrap_or_default();
        rust_rows.push(vec![
            caps.get(1).map(|m| m.as_str()).unwrap_or_default().to_string(),
            caps.get(2).map(|m| m.as_str()).unwrap_or_default().to_string(),
            caps.get(3).map(|m| m.as_str()).unwrap_or_default().to_string(),
            caps.get(4).map(|m| m.as_str()).unwrap_or_default().to_string(),
            caps.get(5).map(|m| m.as_str()).unwrap_or_default().to_string(),
            caps.get(6).map(|m| m.as_str()).unwrap_or_default().to_string(),
            caps.get(7).map(|m| m.as_str()).unwrap_or_default().to_string(),
            reason,
        ]);
    }
    assert_eq!(rust_rows, js_rows, "Rust FORMATS drifted from JS file catalog");

    for needle in [
        "SavedDefault",
        "restore_owned_defaults",
        "still-valid prior handler",
        "clear_default",
        "desktop_file_association_status",
        "desktop_set_file_associations",
        "desktop_open_file_association_settings",
        "cleanup_owned_associations",
        "policy restriction",
        "unavailable_formats_are_rejected",
        "uninstall_cleanup_removes_owned_without_touching_new_user_choice",
    ] {
        assert_contains(&rust, needle, "associations backend");
    }
    let safe = read(&root, "botapp/src/desktop/safe_command.rs");
    assert_contains(&safe, "\"xdg-mime\"", "allowed commands");
}

#[test]
fn desktop_request_host_parses_forwards_and_queues_once() {
    let root = repo_root();
    let requests = read(&root, "botapp/src/desktop/requests.rs");
    for needle in [
        "pub fn parse_launch_args",
        "--launcher",
        "--app",
        "--open",
        "cwd.join(raw)",
        "value.contains(\"://\")",
        "Unsupported file type",
        "DesktopRequest::Launcher",
        "DesktopRequest::App",
        "DesktopRequest::Open",
        "DesktopLaunchQueue",
        "pub fn take_json",
        "desktop_take_requests",
        "queue_delivers_each_request_exactly_once",
        "failed_parse_does_not_enqueue_partial_requests",
        "resolves_relative_open_paths_against_senders_cwd",
        "preserves_absolute_paths_with_spaces_and_unicode",
        "rejects_unknown_apps_urls_unsupported_formats_and_unknown_flags",
    ] {
        assert_contains(&requests, needle, "desktop requests host");
    }
    let single = read(&root, "botapp/src/desktop/single_instance.rs");
    for needle in [
        "parse_launch_args(&args, Path::new(&cwd))",
        "DesktopLaunchQueue",
        "gb-desktop-request-ready",
        "focus_running_window",
    ] {
        assert_contains(&single, needle, "single-instance host");
    }
    let app = read(&root, "botapp/src/desktop/app.rs");
    assert_contains(&app, "single_instance::register(tauri::Builder::default())", "app.rs single instance");
    assert_contains(&app, "DesktopLaunchQueue::from_env()", "app.rs queue");
    assert_contains(&app, "desktop_take_requests", "app.rs command");
    assert_contains(&app, "desktop_file_association_status", "app.rs associations command");
    assert_contains(&app, "keeping the host alive for tray activation", "app.rs tray keepalive");
    let lite = read(&root, "botapp/src/desktop/app_lite.rs");
    assert_contains(&lite, "DesktopLaunchQueue::from_env()", "app_lite.rs queue");
    assert_contains(&lite, "desktop_take_requests", "app_lite.rs command");
    assert_contains(&lite, "keeping the host alive for tray activation", "app_lite.rs tray keepalive");
    let payload = read(&root, "botapp/src/desktop/payload.rs");
    assert_contains(&payload, "--desktop-uninstall-clean", "uninstall cleanup switch");
    assert_contains(&payload, "cleanup_owned_associations", "uninstall cleanup handler");
}

#[test]
fn launcher_tray_and_start_menu_gaps_are_wired() {
    let root = repo_root();
    let desktop = read(&root, "botui/ui/suite/desktop.html");
    assert_contains(&desktop, "01c_desktop_catalog.js", "desktop.html catalog script");
    assert_contains(&desktop, "01d_desktop_launcher.js", "desktop.html launcher script");
    assert_contains(&desktop, "desktop-launcher.css", "desktop.html launcher styles");
    let launcher = read(&root, "botui/ui/suite/js/window-manager/01d_desktop_launcher.js");
    for needle in [
        "window.GBLauncher",
        "General Bots launcher",
        "gbLauncherSearch",
        "gbLauncherSettingsBtn",
        "file-associations",
        "ArrowDown",
        "ArrowRight",
        "start-menu-no-apps",
        "mode === \"launcher\"",
        "params.get(\"app\")",
        "focusSearch",
        "installNativeBridge",
    ] {
        assert_contains(&launcher, needle, "desktop launcher");
    }
    let start = read(&root, "botui/ui/suite/js/window-manager/05_start_menu.js");
    assert_contains(&start, "start-menu-settings-btn", "start menu settings button");
    assert_contains(&start, "section: 'file-associations'", "settings opens file associations");
    assert_contains(&start, "launcher-settings", "localized settings label");

    let tray = read(&root, "botapp/src/desktop/tray/mod.rs");
    for needle in [
        "LAUNCHER_ID",
        "SEARCH_ID",
        "handle_tray_click",
        "handle_tray_double_click",
        "active_now",
        "TrayEvent::Launcher",
    ] {
        assert_contains(&tray, needle, "tray integration");
    }
    let menu = read(&root, "botapp/src/desktop/tray/menu.rs");
    assert_contains(&menu, "pub(super) fn open_launcher", "tray menu launcher");
    assert_contains(&menu, "GBLauncher.open", "tray menu opens launcher");
    assert_contains(&menu, "Duration::from_millis(280)", "tray click debounce");
    assert_contains(&menu, "focus_search", "suite search remains reachable");
    assert_contains(&menu, "tray-launcher", "tray launcher label key");
    for locale in ["en", "pt-BR", "es", "it", "ru"] {
        let json = read(&root, &format!("botapp/i18n/{locale}.json"));
        assert_contains(&json, "\"tray-launcher\"", "native tray launcher locale");
        assert_contains(&json, "\"tray-search\"", "native tray search locale");
    }
}

#[test]
fn settings_file_associations_page_is_complete_and_safe() {
    let root = repo_root();
    let nav = read(&root, "botui/ui/suite/settings/nav-registry.js");
    assert_contains(&nav, "id: \"file-associations\"", "settings nav registry");
    assert_contains(&nav, "requires: \"desktop-host\"", "desktop host gate");
    let sidebar = read(&root, "botui/ui/suite/settings/partials/00_sidebar.html");
    assert_contains(&sidebar, "href=\"#file-associations\"", "settings sidebar link");
    let index = read(&root, "botui/ui/suite/settings/index.html");
    assert_contains(&index, "23_file_associations.html", "settings partial load");
    assert_contains(&index, "settings-file-associations.js", "settings script load");
    assert_contains(&index, "01c_desktop_catalog.js", "settings shared catalog load");
    let partial = read(&root, "botui/ui/suite/settings/partials/23_file_associations.html");
    for needle in [
        "file-associations-section",
        "file-assoc-all-office",
        "file-assoc-all-images",
        "file-assoc-select-all",
        "file-assoc-manage-system",
        "file-assoc-apply",
        "file-assoc-cancel",
        "file-assoc-review",
        "file-assoc-unavailable-card",
        "role=\"status\"",
        "aria-live=\"polite\"",
        "File associations",
        "All office files",
        "All image files",
        "Select all supported types",
        "Manage in system settings",
    ] {
        assert_contains(&partial, needle, "file associations partial");
    }
    let script = read(&root, "botui/ui/suite/settings/settings-file-associations.js");
    for needle in [
        "desktop_file_association_status",
        "desktop_set_file_associations",
        "desktop_open_file_association_settings",
        "requireConfirmation: true",
        "GBModal.confirm",
        "cancelPending",
        "currentHandler",
        "Pending OS confirmation",
        "file-assoc-applied-partial",
        "failed",
        "restricted",
        "payload.available === false",
        "GBFileAssociations",
    ] {
        assert_contains(&script, needle, "file associations settings script");
    }
    assert_contains(&script, "textContent", "file association DOM safety");
    assert_contains(&read(&root, "botui/ui/suite/settings/settings-nav.js"), "file-associations", "settings section loader");
}

#[test]
fn linux_install_tracks_owned_artifacts_and_uninstall_cleans_only_owned() {
    let root = repo_root();
    let install = read(&root, "desktop/linux/install.sh");
    for needle in [
        "desktop-apps.tsv",
        "desktop-file-formats.tsv",
        "desktop-artifacts.tsv",
        "printf 'scope\\tstable_id\\tversion\\tpath",
        "org.generalbots.desktop.Launcher.desktop",
        "org.generalbots.desktop.app.",
        "--app ${app_id}",
        "general-bots.directory",
        "General Bots.desktop",
        "desktop_quote",
        "metadata::trusted",
        "update-desktop-database",
        "gtk-update-icon-cache",
        "xdg-desktop-menu forceupdate",
        "MimeType=",
        "uninstall.sh",
        "general-bots.desktop",
    ] {
        assert_contains(&install, needle, "Linux installer");
    }
    assert!(
        !install.contains("xdg-mime default"),
        "installation must register launch targets independently of file defaults"
    );
    assert!(install.contains("artifacts.$$"), "installer must stage the manifest atomically");
    assert!(install.contains("--artifacts-only"), "upgrade must clean stale owned entries");
    assert!(install.contains("missing route for $app_id"));
    assert!(
        install.contains("route_file=\"${route%%[?#]*}\""),
        "installer must strip query strings/fragments before checking an app route file"
    );

    let uninstall = read(&root, "desktop/linux/uninstall.sh");
    for needle in [
        "desktop-artifacts.tsv",
        "--artifacts-only",
        "--desktop-uninstall-clean",
        "remove_owned_path",
        "protected path",
        "preserved",
        "update-desktop-database",
        "gtk-update-icon-cache",
        "xdg-desktop-menu forceupdate",
        "Save your work",
        "A later user choice is left untouched",
    ] {
        assert_contains(&uninstall, needle, "Linux uninstaller");
    }
    assert!(uninstall.contains("rm -f -- \"$path\""), "uninstall removes files, not shared dirs");
    let package = read(&root, "desktop/linux/package.sh");
    for needle in [
        "desktop/linux/apps.tsv",
        "desktop/linux/file-formats.tsv",
        "desktop/linux/uninstall.sh",
        "duplicate desktop app ids",
        "duplicate file format extensions",
        "route missing",
        "targets missing app",
        "desktop-apps.tsv",
        "desktop-file-formats.tsv",
    ] {
        assert_contains(&package, needle, "Linux packager");
    }
    assert!(
        package.contains("app_file=\"${app_route%%[?#]*}\""),
        "packager must strip query strings/fragments before checking an app route file"
    );
}
