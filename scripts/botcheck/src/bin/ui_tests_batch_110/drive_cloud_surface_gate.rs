use regex::Regex;

use super::support::{
    count_matches, exists, find_index, forbid_text, list_dir_paths, read, read_path,
    require_match, require_text, span,
};

const HTML: &str = "botui/ui/suite/drive/drive.html";
const INIT: &str = "botui/ui/suite/drive/modules/99_init.js";
const REMOVABLE: &str = "botui/ui/suite/drive/modules/12_removable.js";
const EXTERNAL: &str = "botui/ui/suite/drive/modules/11_external.js";
const UTILS: &str = "botui/ui/suite/drive/modules/03_utils.js";
const RUNNER: &str = "botui/ui/suite/tests/webtest-office-fidelity.js";

fn guarded_before(body: &str, call: &str, label: &str) {
    let pos = find_index(body, call, label);
    let before = &body[..pos];
    require_text(
        before,
        "if (!isDesktopLocal()) return;",
        &format!("{label} <{call}> is not capability-gated"),
    );
}

fn tab_tag(html: &str, tab_id: &str) -> String {
    let pattern = format!(r#"<button[^>]*id="tab-{}"[^>]*>"#, tab_id);
    let rx = match Regex::new(&pattern) {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "bad regex {pattern}: {error}");
            return String::new();
        }
    };
    let tag = match rx.find(html) {
        Some(found) => found.as_str().to_string(),
        None => {
            assert!(false, "tab button <{tab_id}> missing from drive.html");
            return String::new();
        }
    };
    assert!(
        tag.len() > 40,
        "non-vacuity: tab <{tab_id}> markup is trivial"
    );
    tag
}

#[test]
fn home_and_connected_tabs_ship_hidden_before_first_paint() {
    let html = read(HTML);
    assert!(
        html.len() > 5000,
        "non-vacuity: drive.html must be substantial"
    );
    for tab_id in ["home", "external"] {
        let tag = tab_tag(&html, tab_id);
        if !tag.contains("display:none") {
            require_match(
                &tag,
                r"\shidden(\s|>)",
                &format!("desktop-only tab not hidden in markup :: {tag}"),
            );
        }
    }
    forbid_text(&html, "/api/os/", "drive.html must not probe OS endpoints");
}

#[test]
fn capability_gate_is_product_based_not_host_heuristic() {
    let src = read(UTILS);
    let func = span(
        &src,
        "function isDesktopLocal() {",
        "\n}",
        "isDesktopLocal body",
    );
    assert!(
        func.len() > 100,
        "non-vacuity: isDesktopLocal() body must be substantial"
    );
    require_text(func, "window.productConfig", "capability comes from product config");
    require_text(func, "shell_mode", "shell_mode capability missing");
    require_text(func, "no_security", "no_security capability missing");
    for heuristic in [
        "location.host",
        "location.hostname",
        "location.port",
        "location.origin",
        "location.href",
        "__BOT_IS_PUBLIC__",
    ] {
        forbid_text(func, heuristic, "non-capability flag in gate");
    }
}

#[test]
fn init_reveals_desktop_tabs_only_under_gate_and_keeps_bindings() {
    let src = read(INIT);
    assert!(
        src.len() > 4000,
        "non-vacuity: 99_init.js must be substantial"
    );
    let gate = span(
        &src,
        "function applyDesktopOnlyTabs() {",
        "\n}",
        "tab gate body",
    );
    require_text(gate, "isDesktopLocal()", "tab gate consults capability");
    require_text(gate, "\"tab-home\"", "Home tab covered by gate");
    require_text(gate, "\"tab-external\"", "Connected tab covered by gate");
    require_text(gate, "style.display", "tab gate changes visibility");
    require_text(
        &src,
        "document.addEventListener(\"gb-product-config\", applyDesktopOnlyTabs);",
        "late product config re-applies the tab gate",
    );
    // GAP: init() now delegates tab/list bindings to bindDriveControls(),
    // which applies the desktop gate before bindTopTabs().
    let controls = span(
        &src,
        "function bindDriveControls() {",
        "bindTopTabs();",
        "drive controls binder",
    );
    require_text(
        controls,
        "applyDesktopOnlyTabs();",
        "init path applies the gate",
    );
    let init_start = span(
        &src,
        "async function init() {",
        "bindDriveControls();",
        "init start",
    );
    require_text(
        init_start,
        "if (liveRoot !== driveControlsRoot)",
        "init invokes the gated control binder",
    );
    require_text(
        &src,
        "if (window.DriveExternal && DriveExternal.bind) DriveExternal.bind();",
        "desktop shell binding preserved",
    );
    // GAP: the saved-tab reset now compares against the TAB_BRANCHDRIVE
    // constant and the legacy external list literal is `["bots", ...]`.
    require_text(
        &src,
        "\"bots\", \"root\", \"desktop\", \"external\"",
        "saved-tab reset for legacy external tab preserved",
    );
    require_text(
        &src,
        "savedTab = TAB_BRANCHDRIVE;",
        "legacy external tab resets to branchdrive",
    );
}

#[test]
fn removable_panel_is_never_created_or_polled_on_cloud() {
    let src = read(REMOVABLE);
    assert!(
        src.len() > 2000,
        "non-vacuity: 12_removable.js must be substantial"
    );
    let load_fn = span(&src, "function load() {", "function init() {", "removable load");
    guarded_before(load_fn, "fetch(\"/api/os/removable\"", "removable poll");
    let eject_fn = span(
        &src,
        "function eject(device) {",
        "function load() {",
        "removable eject",
    );
    guarded_before(
        eject_fn,
        "fetch(\"/api/os/removable/eject\"",
        "removable eject",
    );
    // GAP: the old `// #2925` comment marker before init() was stripped; the
    // initializer span now ends at the product-config listener instead.
    let init_fn = span(
        &src,
        "function init() {",
        "document.addEventListener(\"gb-product-config\", init);",
        "removable init",
    );
    let pos = find_index(init_fn, "panel();", "panel() creation");
    let before = &init_fn[..pos];
    require_text(
        before,
        "if (!isDesktopLocal()) return;",
        "removable panel created without capability gate",
    );
    require_text(
        &src,
        "document.addEventListener(\"gb-product-config\", init);",
        "late product config retries removable panel on desktop",
    );
    require_text(
        &src,
        "window.DriveRemovable = { load: load, eject: eject };",
        "desktop removable API export preserved",
    );
}

#[test]
fn external_loader_never_requests_connections_on_cloud() {
    let src = read(EXTERNAL);
    assert!(
        src.len() > 5000,
        "non-vacuity: 11_external.js must be substantial"
    );
    let load_fn = span(
        &src,
        "async function loadExternalTab() {",
        "async function browseExternalProvider(",
        "external loader",
    );
    guarded_before(
        load_fn,
        "extApiRequest(\"/connections\")",
        "connector listing",
    );
    for literal in [
        "showConnectorConsent",
        "requested_scopes",
        "scope_descriptions",
        "Granted scopes",
        "Visibility:",
        "consented_at",
    ] {
        require_text(
            &src,
            literal,
            &format!("desktop connector literal removed: {literal}"),
        );
    }
    require_text(
        &src,
        "window.DriveExternal = {",
        "desktop external API export preserved",
    );
    require_text(
        &src,
        "load: loadExternalTab",
        "desktop external loader export preserved",
    );
    require_text(
        &src,
        "bind: bindExternalEvents",
        "desktop external binding export preserved",
    );
}

#[test]
fn no_drive_module_issues_lan_exposure_or_unguarded_os_probes() {
    let modules_dir = super::support::repo_root().join("botui/ui/suite/drive/modules");
    assert!(
        modules_dir.is_dir(),
        "drive modules directory missing: {}",
        modules_dir.display()
    );
    let mut files: Vec<(String, std::path::PathBuf)> = Vec::new();
    for path in list_dir_paths(&modules_dir) {
        let name = match path.file_name().and_then(|part| part.to_str()) {
            Some(name) => name.to_string(),
            None => continue,
        };
        if name.ends_with(".js") {
            files.push((name, path));
        }
    }
    assert!(
        files.len() >= 25,
        "non-vacuity: drive module set must be complete (got {})",
        files.len()
    );
    for (name, path) in files {
        let src = read_path(&path);
        forbid_text(&src, "lan-exposure", &format!("{name} must not probe LAN exposure"));
        forbid_text(
            &src,
            "/api/external-drives/connections",
            &format!("{name} must not probe connectors directly"),
        );
        if let Some(at) = src.find("fetch(\"/api/os/removable\"") {
            assert_eq!(name, "12_removable.js", "unexpected OS removable probe in {name}");
            let before = &src[..at];
            require_text(
                before,
                "if (!isDesktopLocal()) return;",
                &format!("{name} has an unguarded OS removable probe"),
            );
        }
    }
    require_text(
        &read(RUNNER),
        "require(\"./webtest-office-fidelity/73_drive_cloud_surface_gate\")",
        "guard is still required by the runner",
    );
}

#[test]
fn lan_exposure_requests_are_admin_gated_on_every_page() {
    let src = read("botui/ui/suite/js/network-security.js");
    require_text(&src, "function adminSurface()", "shared admin predicate ships");
    let gates = count_matches(&src, "if (!adminSurface()) return;");
    assert!(
        gates >= 2,
        "both LAN-exposure fetches must be admin-gated (got {gates})"
    );
    require_text(
        &src,
        "gb:auth:login",
        "admin signing in late re-reads the flag",
    );
    assert!(exists("botui/ui/suite/js/network-security.js"));
}
