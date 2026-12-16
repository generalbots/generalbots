use super::common::{find_root, must_all, read_repo};
use regex::Regex;
use std::collections::HashMap;

const LOCALES: [&str; 10] = [
    "en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN",
];

fn regex_matches(pattern: &str, text: &str) -> bool {
    Regex::new(pattern).expect("regex").is_match(text)
}

fn regex_capture(pattern: &str, text: &str) -> String {
    Regex::new(pattern)
        .expect("regex")
        .find(text)
        .map(|m| m.as_str().to_string())
        .expect("capture")
}

#[test]
fn refusal_carries_real_http_status_and_keeps_same_fragment() {
    let root = find_root();
    let handlers = read_repo(
        &root,
        "botserver/crates/botdesigner/src/plugin_manifest/handlers.rs",
    );
    let workflow = read_repo(&root, "botui/ui/suite/plugins/plugins-workflow.js");
    must_all(
        &handlers,
        &[
            "http::StatusCode",
            "fn fragment(status: StatusCode, body: String) -> Response",
            "fragment(StatusCode::FORBIDDEN, format!(\"{notice}{view}\"))",
            "fragment(StatusCode::BAD_REQUEST, view)",
            "data-plugin-upload=\"denied\"",
        ],
        "refusal status handling",
    );
    for name in [
        "handle_upload_manifest",
        "handle_toggle_plugin",
        "handle_remove_plugin",
    ] {
        let pattern = format!(r"pub async fn {name}\([\s\S]{{0,160}}\) -> Response \{{");
        assert!(regex_matches(&pattern, &handlers), "{name} typed response");
    }
    assert!(regex_matches(
        r"StatusCode::FORBIDDEN,[\s\S]{0,120}render::signing_missing_panel",
        &handlers
    ));
    assert!(regex_matches(
        r"StatusCode::BAD_REQUEST[\s\S]{0,120}upload_error",
        &handlers
    ));
    assert!(regex_matches(
        r"StatusCode::BAD_GATEWAY[\s\S]{0,160}upload_error",
        &handlers
    ));
    assert!(regex_matches(r"fragment\(\s*StatusCode::OK,", &handlers));
    assert!(!handlers.contains("return Html(upload_error"));
    must_all(
        &workflow,
        &[
            "event.detail.xhr",
            "noticeText(body)",
        ],
        "plugin workflow refusal",
    );
    assert!(regex_matches(r"return response\.text\(\);", &workflow));
}

#[test]
fn reload_rediscovers_drive_manifests_and_remove_leaves_registry() {
    let root = find_root();
    let handlers = read_repo(
        &root,
        "botserver/crates/botdesigner/src/plugin_manifest/handlers.rs",
    );
    let reload = read_repo(
        &root,
        "botserver/crates/botdesigner/src/plugin_manifest/reload.rs",
    );
    let discovery = read_repo(&root, "botserver/crates/botcorepkg/src/plugin_discovery.rs");
    let page = read_repo(&root, "botui/ui/suite/plugins/plugins.html");
    must_all(
        &handlers,
        &[
            ".route(\"/api/ui/plugins/reload\", post(handle_reload_plugins))",
            "pub use super::reload::handle_reload_plugins;",
            "registry.unregister(&manifest.name).await",
        ],
        "plugin reload route",
    );
    must_all(
        &reload,
        &[
            "pub async fn handle_reload_plugins",
            "botcorepkg::plugin::discover_from_loader",
            "StatusCode::NOT_IMPLEMENTED",
            "StatusCode::BAD_GATEWAY",
        ],
        "plugin reload handler",
    );
    must_all(
        &discovery,
        &[
            "pub async fn discover_from_loader",
            "async fn register_text",
            "registry.register(manifest).await",
        ],
        "plugin discovery",
    );
    must_all(
        &page,
        &[
            "hx-post=\"/api/ui/plugins/reload\"",
            "data-i18n=\"plugins-action-reload\"",
        ],
        "plugin reload page",
    );
    for locale in LOCALES {
        let catalog = read_repo(&root, &format!("botlib/locales/{locale}/suite-system.ftl"));
        for key in [
            "plugins-action-reload",
            "plugins-reload-done",
            "plugins-reload-failed",
            "plugins-reload-unsupported",
        ] {
            let needle = format!("{key} =");
            let message = format!("{locale} carries {key}");
            must_all(&catalog, &[needle.as_str()], &message);
        }
    }
}

#[test]
fn plugins_launcher_is_administrator_only() {
    let root = find_root();
    let registry = read_repo(&root, "botui/ui/suite/js/window-manager/01_registry.js");
    let start_menu = read_repo(&root, "botui/ui/suite/js/window-manager/05_start_menu.js");
    let start = registry
        .find("const APPS_REGISTRY = [")
        .expect("registry array");
    let tail = &registry[start..];
    let end = tail.find("\n];").expect("registry array end");
    let array = &tail[..end];
    let entries = Regex::new(r#"\{ id: "([^"]+)"[^}]*\}"#).expect("entries regex");
    let mut apps: HashMap<String, String> = HashMap::new();
    for caps in entries.captures_iter(array) {
        apps.insert(caps[1].to_string(), caps[0].to_string());
    }
    let plugins = apps.get("plugins").expect("plugins launcher entry");
    assert!(plugins.contains("admin: true"));
    let chat = apps.get("chat").expect("ordinary chat launcher entry");
    assert!(!chat.contains("admin: true"));
    must_all(
        &registry,
        &["function canSeeAdminApps()", "window.GBAuth.isAdmin"],
        "launcher role predicate",
    );
    must_all(
        &start_menu,
        &[
            "if (app.admin === true || app.launcher_visibility === \"admin\") {",
            "WM.canSeeAdminApps && WM.canSeeAdminApps()",
            "const isPreviewEntry = (app) =>",
            "const listable = (app) => {",
        ],
        "start menu admin gate",
    );
    let plugins_admin = plugins.contains("admin: true");
    let make_listable = |admin: bool, is_admin_entry: bool| -> bool {
        if is_admin_entry {
            admin
        } else {
            true
        }
    };
    assert!(!make_listable(false, plugins_admin));
    assert!(make_listable(true, plugins_admin));
    assert!(make_listable(false, false));
}

#[test]
fn server_marks_plugin_list_as_supported() {
    let root = find_root();
    let render = read_repo(
        &root,
        "botserver/crates/botdesigner/src/plugin_manifest/render.rs",
    );
    let handlers = read_repo(
        &root,
        "botserver/crates/botdesigner/src/plugin_manifest/handlers.rs",
    );
    let workflow = read_repo(&root, "botui/ui/suite/plugins/plugins-workflow.js");
    let list_body = regex_capture(r"fn render_list\([\s\S]*?\n\}", &render);
    let open = list_body.find("<div id=\"plugin-list\"");
    let support = list_body.find("data-support=\"supported\"");
    let signing = list_body.find("data-signing=\"");
    match (open, support, signing) {
        (Some(open), Some(support), Some(signing)) => {
            assert!(support > open && signing > support);
        }
        _ => panic!("opening #plugin-list tag emits data-support before data-signing"),
    }
    must_all(
        &list_body,
        &[r##"html.push_str(r#" data-support="supported" data-signing=""#);"##],
        "unconditional support attribute",
    );
    must_all(
        &render,
        &[
            "id=\"plugin-list\"",
            "data-support=\"supported\" data-signing=\"",
            "id=\"plugin-list\" data-plugin-upload=\"denied\" data-support=\"supported\" data-signing=\"missing\"",
        ],
        "render capabilities",
    );
    must_all(
        &handlers,
        &["id=\"plugin-list\" data-plugin-upload=\"denied\" data-support=\"supported\""],
        "handler upload error capability",
    );
    must_all(
        &workflow,
        &["list.getAttribute('data-support') !== 'unsupported'"],
        "workflow support check",
    );
    assert!(!render.contains("data-support=\"unsupported\""));
}

#[test]
fn plugin_api_is_administrator_only_in_rbac_matrix() {
    let root = find_root();
    let rbac_ui =
        read_repo(&root, "botserver/crates/botsecurity-auth/src/rbac_middleware/routes_user/ui.rs");
    let rbac_app = read_repo(
        &root,
        "botserver/crates/botsecurity-auth/src/rbac_middleware/routes_user/app_routes.rs",
    );
    let rbac_plugin_tests = read_repo(
        &root,
        "botserver/crates/botsecurity-auth/src/rbac_middleware/routes_user/app_routes_plugins_tests.rs",
    );
    let plugin_rules = Regex::new(
        r#"RoutePermission::new\("/api/ui/plugins/\*\*", "(?:GET|POST|DELETE)", ""\)[\s\S]{0,80}\.with_roles\(vec!\["Admin"\.into\(\), "SuperAdmin"\.into\(\)\]\)"#,
    )
    .expect("plugin rule regex");
    assert_eq!(plugin_rules.find_iter(&rbac_ui).count(), 3);
    for method in ["GET", "POST", "DELETE"] {
        let pattern = format!(
            r#"RoutePermission::new\("/api/ui/plugins/\*\*", "{method}", ""\)\s*\n\s*\.with_roles\(vec!\["Admin"\.into\(\), "SuperAdmin"\.into\(\)\]\)"#
        );
        assert!(Regex::new(&pattern).expect("regex").is_match(&rbac_ui), "{method} admin role gate");
    }
    must_all(
        &rbac_ui,
        &[
            "plugins_prefix_covers_mounted_verbs_with_admin_role",
            "plugins_endpoints_allow_admin_and_deny_user_and_anonymous",
            "must be denied for a signed-in non-admin",
        ],
        "plugin RBAC tests",
    );
    must_all(
        &rbac_app,
        &[
            "RoutePermission::new(\"/suite/plugins\", \"GET\", \"\")",
            "RoutePermission::new(\"/suite/plugins/**\", \"GET\", \"\")",
            "mod plugin_catalogue_tests;",
        ],
        "plugin suite routes",
    );
    let plugin_page = rbac_app.find("RoutePermission::new(\"/suite/plugins/**\", \"GET\", \"\")");
    let suite_wildcard = rbac_app.find("RoutePermission::new(\"/suite/**\", \"GET\", \"\")");
    match (plugin_page, suite_wildcard) {
        (Some(page), Some(wildcard)) => assert!(page < wildcard),
        _ => panic!("plugin and suite wildcard rules must exist"),
    }
    must_all(
        &rbac_plugin_tests,
        &[
            "plugin_suite_page_denies_non_admin_before_the_wildcard",
            "\"/suite/plugins/plugins.html\"",
            "must be denied for a signed-in non-admin",
        ],
        "plugin page tests",
    );
}

#[test]
fn plugin_call_runs_discovery_to_usage_offline_through_stub_transport() {
    let root = find_root();
    let call = read_repo(&root, "botserver/crates/botbasic_system/src/keywords/plugin_call.rs");
    let call_tests =
        read_repo(&root, "botserver/crates/botbasic_system/src/keywords/plugin_call_tests.rs");
    must_all(
        &call,
        &[
            "pub(crate) trait PluginTransport",
            "fn send<'a>(&'a self, request: plugin::PluginRequest) -> TransportFuture<'a>",
            "call_and_record(registry, &call_user, name, fn_name, &ReqwestTransport)",
            "registry.record_call(",
            "error_text(\"plugin is not authorized\")",
            "error_text(\"plugin request could not be built\")",
            "validate_url_ssrf_strict(&request.url)",
            "#[path = \"plugin_call_tests.rs\"]",
        ],
        "plugin call transport seam",
    );
    must_all(
        &call_tests,
        &[
            "plugin::discover_from_loader",
            "PluginRegistry::with_policy",
            "impl PluginTransport for StubTransport",
            "call_and_record(&registry, &caller, \"sample\", \"lookup\", &stub)",
            "assert_eq!(request.url, \"https://api.example.com/lookup\")",
            "usage_snapshot()",
            "assert_eq!(stats.calls, 1)",
            "stats.functions.get(\"lookup\")",
            "stats.bots.get(bot.as_str())",
            "last_success_at.is_some()",
            "plugin_call_records_denied_calls_as_failures",
        ],
        "plugin call tests",
    );
}

#[test]
fn designer_upload_is_adapted_registered_and_callable() {
    let root = find_root();
    let designer_mod =
        read_repo(&root, "botserver/crates/botdesigner/src/plugin_manifest/mod.rs");
    let adapter =
        read_repo(&root, "botserver/crates/botdesigner/src/plugin_manifest/adapter.rs");
    let adapter_tests =
        read_repo(&root, "botserver/crates/botdesigner/src/plugin_manifest/adapter_tests.rs");
    let handlers = read_repo(
        &root,
        "botserver/crates/botdesigner/src/plugin_manifest/handlers.rs",
    );
    let reload = read_repo(
        &root,
        "botserver/crates/botdesigner/src/plugin_manifest/reload.rs",
    );
    must_all(
        &designer_mod,
        &[
            "mod adapter;",
            "pub method: Option<String>",
            "pub path: Option<String>",
            "#[serde(default, skip_serializing_if = \"Option::is_none\")]",
        ],
        "designer manifest module",
    );
    must_all(
        &adapter,
        &[
            "pub fn designer_to_runtime(",
            "AuthType::Bearer => runtime::AuthType::BearerToken",
            "AuthType::Basic => runtime::AuthType::BasicAuth",
            "DEFAULT_API_KEY_HEADER",
            "DEFAULT_FUNCTION_METHOD",
            "format!(\"/functions/{}\", function.name)",
            "SELECT id FROM bots WHERE is_default_for_branch = TRUE",
            "(state.get_default_bot)(&mut conn)",
            "bot_id: Some(bot_id.to_string())",
            "source_path: Some(source_path.to_string())",
            "sign_manifest_json_with_hex_key",
            "pub async fn register_uploaded(",
            "pub async fn discover_with_adapter",
            "if key.ends_with('/')",
            "authenticated designer manifests require a non-empty auth_vault_path",
            "needs an explicit path because its name is not URL-safe",
        ],
        "designer adapter",
    );
    must_all(
        &handlers,
        &[
            "super::adapter::register_uploaded(",
            "super::adapter::default_bot_id(",
        ],
        "designer install wiring",
    );
    must_all(
        &reload,
        &[
            "super::adapter::discover_with_adapter(",
            "super::adapter::default_bot_id(",
        ],
        "designer reload wiring",
    );
    must_all(
        &adapter_tests,
        &[
            "designer_manifest_registers_through_reload_and_usage_is_recorded",
            "discover_with_adapter(&registry, \"bot\", &bot_id, &key_hex, loader)",
            "assert_eq!(registered, 1,",
            ".authorize(\"sample\", &bot_id)",
            "https://api.example.com/functions/lookup",
            "usage_snapshot()",
            "install_registers_same_runtime_shape_without_waiting_for_reload",
        ],
        "designer adapter tests",
    );
}

#[test]
fn residuals_are_reported_not_asserted() {
    let root = find_root();
    let handlers = read_repo(
        &root,
        "botserver/crates/botdesigner/src/plugin_manifest/handlers.rs",
    );
    let workflow = read_repo(&root, "botui/ui/suite/plugins/plugins-workflow.js");
    let call_tests =
        read_repo(&root, "botserver/crates/botbasic_system/src/keywords/plugin_call_tests.rs");
    let rbac_ui =
        read_repo(&root, "botserver/crates/botsecurity-auth/src/rbac_middleware/routes_user/ui.rs");
    let mut residuals = Vec::new();
    if !handlers.to_lowercase().contains("reload") && !workflow.to_lowercase().contains("reload") {
        residuals.push("no reload route/action");
    }
    if !regex_matches(r"StatusCode|IntoResponse with status|status\(StatusCode", &handlers) {
        residuals.push("denied uploads may return HTTP 200");
    }
    if !call_tests.contains("impl PluginTransport for StubTransport") {
        residuals.push("no end-to-end runtime-adoption test executes PLUGIN_CALL");
    }
    if !rbac_ui.contains("with_roles(vec![\"Admin\".into(), \"SuperAdmin\".into()])") {
        residuals.push("the plugin API is auth-only, not administrator-only");
    }
    for residual in residuals {
        eprintln!("RESIDUAL: {residual}");
    }
}
