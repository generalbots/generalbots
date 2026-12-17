use super::support::{
    count_matches, exists, find_index, line_containing, list_dir_paths, list_html_files, read,
    read_path, repo_root, require_text,
};

const INDEX: &str = "botui/ui/suite/settings/index.html";
const REGISTRY: &str = "botui/ui/suite/js/window-manager/01_registry.js";
const SETTINGS_DIR: &str = "botui/ui/suite/settings";
const PARTIAL_DIR: &str = "botui/ui/suite/settings/partials/";
const UI_ROUTER: &str = "botui/src/ui_server/mod.rs";
const PROXY: &str = "botui/src/ui_server/proxy.rs";
const AXUM: &str = "botserver/src/main_module/server/run_axum_server.rs";
const LINUX_PKG: &str = "desktop/linux/package.sh";
const RELEASE: &str = ".github/workflows/release.yml";
const RUNNER: &str = "botui/ui/suite/tests/webtest-office-fidelity.js";
const GUARD: &str = "botui/ui/suite/tests/webtest-office-fidelity/77_settings_partials_route.js";

const TEN: &[&str] = &[
    "01_profile_security.html",
    "06_dialogs.html",
    "07_os.html",
    "08_shared_links.html",
    "10_system.html",
    "12_model.html",
    "13_instructions.html",
    "14_shortcuts.html",
    "15_os_appliance.html",
    "16_protection.html",
    "17_limits.html",
    "18_agent_runtime.html",
    "19_licenses.html",
    "00_sidebar.html",
    "20_sandbox.html",
];

fn partial_refs(src: &str) -> Vec<String> {
    let marker = "hx-get=\"/suite/settings/partials/";
    let mut refs = Vec::new();
    let mut at = 0usize;
    loop {
        let start = match src[at..].find(marker) {
            Some(offset) => at + offset,
            None => break,
        };
        let body_start = start + marker.len();
        let end = match src[body_start..].find('"') {
            Some(offset) => body_start + offset,
            None => {
                assert!(false, "unterminated partial hx-get at offset {start}");
                break;
            }
        };
        refs.push(format!("/suite/settings/partials/{}", &src[body_start..end]));
        at = end + 1;
    }
    refs
}

#[test]
fn settings_partials_from_host_console_ship_as_non_trivial_html() {
    assert_eq!(
        TEN.len(),
        15,
        "ten issue partials plus limits, agent runtime, licenses, sidebar and sandbox"
    );
    for name in TEN {
        let rel = format!("{PARTIAL_DIR}{name}");
        assert!(exists(&rel), "missing shipped partial <{rel}>");
        let src = read(&rel);
        assert!(
            src.len() > 500,
            "{rel} must be a non-trivial HTML fragment"
        );
        assert!(
            src.contains('<') && src.contains('>'),
            "{rel} must contain HTML markup"
        );
    }
    let partial_dir = repo_root().join(PARTIAL_DIR);
    let html_count = list_dir_paths(&partial_dir)
        .iter()
        .filter(|path| {
            match path.file_name().and_then(|name| name.to_str()) {
                Some(name) => name.ends_with(".html"),
                None => false,
            }
        })
        .count();
    assert!(
        html_count >= TEN.len(),
        "partial directory must hold at least the ten issue files"
    );
}

#[test]
fn settings_boot_document_references_every_partial_url() {
    let index = read(INDEX);
    let refs = partial_refs(&index);
    // GAP: the boot document now requests 17 partials (adds 22_sample.html
    // and 23_file_associations.html); the old exact-15 count is stale.
    assert_eq!(
        refs.len(),
        17,
        "boot document issues exactly seventeen partial requests"
    );
    let mut unique: Vec<String> = Vec::new();
    for url in &refs {
        if !unique.contains(url) {
            unique.push(url.clone());
        }
    }
    assert_eq!(unique.len(), 17, "each partial requested once");
    let expected: Vec<String> = TEN
        .iter()
        .map(|name| format!("/suite/settings/partials/{name}"))
        .collect();
    for url in &expected {
        assert!(
            refs.contains(url),
            "boot document lost partial <{url}>"
        );
    }
    for url in &refs {
        assert!(
            url.starts_with("/suite/settings/partials/"),
            "boot partial outside settings dir <{url}>"
        );
        assert!(!url.contains('?'), "no ?v= cache-buster on partial URL: <{url}>");
        let name = match url.strip_prefix("/suite/settings/partials/") {
            Some(name) => name,
            None => "",
        };
        assert!(
            exists(&format!("{PARTIAL_DIR}{name}")),
            "stale or renamed boot partial <{url}>"
        );
    }

    let registry = read(REGISTRY);
    let entry = line_containing(&registry, "id: \"settings\"", "settings app registry entry");
    require_text(
        entry,
        "hxGet: \"/suite/settings/index.html\"",
        "settings deep link fetches the boot document",
    );

    let settings_dir = repo_root().join(SETTINGS_DIR);
    let files = list_html_files(&settings_dir);
    assert!(
        files.len() > TEN.len(),
        "nested Settings partials must be present"
    );
    for file in files {
        let src = read_path(&file);
        for url in partial_refs(&src) {
            assert!(
                !url.contains('?'),
                "no query string on <{url}> in {}",
                file.display()
            );
            let name = match url.strip_prefix("/suite/settings/partials/") {
                Some(name) => name,
                None => "",
            };
            let target = repo_root().join(PARTIAL_DIR).join(name);
            assert!(
                target.exists(),
                "unresolved partial <{url}> referenced by {}",
                file.display()
            );
        }
    }
}

#[test]
fn settings_partials_proxy_to_botserver_serving_from_botui_path() {
    let ui = read(UI_ROUTER);
    let generic_partial_route = ".route(\"/suite/:dir/partials/*path\", any(proxy_api))";
    // GAP: the generic :dir form now exists only in the embed-ui branch; the
    // non-embed branch enumerates SUITE_DIRS with explicit static routes.
    assert_eq!(
        count_matches(&ui, generic_partial_route),
        1,
        "generic partials proxy route exists in embed branch"
    );
    require_text(
        &ui,
        "for dir in SUITE_DIRS",
        "static suite dirs enumerated for explicit proxy routes",
    );
    require_text(
        &ui,
        ".route(&format!(\"/suite/{dir}/partials/*path\"), any(proxy_api))",
        "SUITE_DIRS-specific partials proxy route is registered",
    );
    require_text(
        &ui,
        "matchit ranks static segments",
        "proxy-vs-ServeDir precedence documented",
    );

    let proxy = read(PROXY);
    require_text(&proxy, "pub async fn proxy_api(", "botui forwards requests to backend");
    require_text(
        &proxy,
        "state.client.base_url()",
        "proxy target is botserver base URL",
    );

    let axum = read(AXUM);
    require_text(
        &axum,
        "pub(super) fn build_base_router(",
        "botserver static router builder ships",
    );
    require_text(
        &axum,
        "std::env::var(\"BOTUI_PATH\")",
        "effective static root comes from BOTUI_PATH",
    );
    require_text(
        &axum,
        "let ui_path_exists",
        "static serving conditional on path existing",
    );
    // GAP: the mount now wraps ServeDir with the UTF-8 charset adapter:
    // `.nest("/suite", utf8_router(ServeDir::new(&ui_path)))`.
    require_text(
        &axum,
        ".nest(\"/suite\", utf8_router(ServeDir::new(&ui_path)))",
        "proxied /suite/* request served from BOTUI_PATH",
    );
    require_text(
        &axum,
        "Serving UI from external folder",
        "effective root logged for diagnosis",
    );
    let check_at = find_index(&axum, "let ui_path_exists", "ui path existence check");
    let mount_at = find_index(
        &axum,
        ".nest(\"/suite\", utf8_router(ServeDir::new(&ui_path)))",
        "suite mount",
    );
    assert!(
        check_at < mount_at,
        "existence check must gate the ServeDir mount"
    );
}

#[test]
fn linux_and_windows_release_packaging_copy_whole_suite_and_ci_sets_botui_path() {
    let pkg = read(LINUX_PKG);
    let linux_line = line_containing(pkg, "\"$ROOT/botui/ui/suite\"", "Linux suite copy line");
    assert!(
        linux_line.contains("cp -a") && linux_line.contains("\"$DEST/ui/suite\""),
        "Linux packaging must recursively copy entire suite tree: <{}>",
        linux_line.trim()
    );

    let release = read(RELEASE);
    let linux = line_containing(
        &release,
        "cp -a botui/ui/suite  dist/payload/ui/suite",
        "Linux release suite copy",
    );
    assert!(
        linux.contains("dist/payload/ui/suite"),
        "Linux payload must contain full suite tree"
    );
    let windows = line_containing(
        &release,
        "Copy-Item -Recurse botui/ui/suite  dist/payload/ui/suite",
        "Windows release suite copy",
    );
    assert!(
        windows.contains("-Recurse"),
        "Windows payload must recursively copy full suite tree"
    );
    require_text(
        &release,
        "BOTUI_PATH=\"$PWD/ui/suite\"",
        "CI smoke test starts botserver against packaged suite root",
    );
}

#[test]
fn settings_partials_guard_is_wired_and_small() {
    let src = read(GUARD);
    assert!(src.len() > 4000, "guard must be a non-trivial assertion set");
    assert!(
        super::support::line_count(&src) < 450,
        "guard must stay under 450 lines"
    );
    let runner = read(RUNNER);
    require_text(
        &runner,
        "require(\"./webtest-office-fidelity/77_settings_partials_route\")",
        "guard registered in webtest-office-fidelity.js to run in CI",
    );}
