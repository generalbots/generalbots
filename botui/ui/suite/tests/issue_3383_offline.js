#!/usr/bin/env node
"use strict";

// #3383 — offline contract for the Plugin Manager.
//
// Installation is not usage. This pins the committed chain that turns a real
// `PLUGIN_CALL` into an auditable usage sample and distinguishes used /
// unused / unknown in the manager, plus the install, enable, disable, remove
// and denied paths with their audit entries. It is a source contract: the
// Rust side is not compiled here (no cargo/rustc), so this test fails if the
// documented chain is removed or renamed, not if a route behaves differently
// in a running server.
//
// It also pins the #3383 gaps closed here: a refusal answers with a real
// HTTP status while keeping the same fragment; install/remove have a reload
// path that re-discovers Drive manifests and leaves the runtime registry on
// removal; the plugin API and suite page are administrator-only; `PLUGIN_CALL`
// runs offline through a stub transport; and a designer-schema upload is
// adapted to the runtime schema so it can actually register.
//
// Run: node botui/ui/suite/tests/issue_3383_offline.js
//
// The UI upload/preview contract itself is covered by issue_3525_offline.js.

const assert = require("assert");
const fs = require("fs");
const path = require("path");

const ROOT = path.resolve(__dirname, "../../../..");
function repo(relative) { return fs.readFileSync(path.join(ROOT, relative), "utf8"); }
function must(text, needle, message) {
    assert(text.indexOf(needle) !== -1, message + ": missing " + JSON.stringify(needle));
}

const CALL = repo("botserver/crates/botbasic_system/src/keywords/plugin_call.rs");
const USAGE = repo("botserver/crates/botcorepkg/src/plugin_usage.rs");
const HANDLERS = repo("botserver/crates/botdesigner/src/plugin_manifest/handlers.rs");
const RENDER = repo("botserver/crates/botdesigner/src/plugin_manifest/render.rs");
const AUDIT = repo("botserver/crates/botdesigner/src/plugin_manifest/audit.rs");
const DISCOVERY = repo("botserver/crates/botcorepkg/src/plugin_discovery.rs");
const RELOAD = repo("botserver/crates/botdesigner/src/plugin_manifest/reload.rs");
const RBAC_UI = repo("botserver/crates/botsecurity-auth/src/rbac_middleware/routes_user/ui.rs");
const RBAC_APP = repo("botserver/crates/botsecurity-auth/src/rbac_middleware/routes_user/app_routes.rs");
const RBAC_PLUGIN_TESTS = repo("botserver/crates/botsecurity-auth/src/rbac_middleware/routes_user/app_routes_plugins_tests.rs");
const CALL_TESTS = repo("botserver/crates/botbasic_system/src/keywords/plugin_call_tests.rs");
const ADAPTER = repo("botserver/crates/botdesigner/src/plugin_manifest/adapter.rs");
const ADAPTER_TESTS = repo("botserver/crates/botdesigner/src/plugin_manifest/adapter_tests.rs");
const DESIGNER_MOD = repo("botserver/crates/botdesigner/src/plugin_manifest/mod.rs");
const WORKFLOW = repo("botui/ui/suite/plugins/plugins-workflow.js");
const PAGE = repo("botui/ui/suite/plugins/plugins.html");
const REGISTRY = repo("botui/ui/suite/js/window-manager/01_registry.js");
const START_MENU = repo("botui/ui/suite/js/window-manager/05_start_menu.js");
const LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];

const checks = [];
function check(name, run) {
    run();
    checks.push(name);
    console.log("PASS: " + name);
}

check("every PLUGIN_CALL records the bot, function and outcome", () => {
    must(CALL, "registry.record_call(", "the keyword must report usage");
    must(CALL, "&user.bot_id.to_string()", "the calling bot id is recorded");
    must(CALL, "fn_name", "the exposed function is recorded");
    must(CALL, "result.strip_prefix(\"PluginError: \")", "denials are recorded as errors");
    must(CALL, "let error = result.strip_prefix", "the outcome is classified before recording");
});

check("usage counters distinguish calls, bots, functions and failures", () => {
    must(USAGE, "pub struct PluginCallStats", "the stats shape is public");
    for (const field of ["calls", "failures", "last_call_at", "last_success_at",
        "last_error_at", "last_error", "last_bot_id", "last_function", "bots", "functions"]) {
        must(USAGE, "pub " + field + ":", "stats carry " + field);
    }
    must(USAGE, "stats.calls += 1", "each sample increments calls");
    must(USAGE, "*stats.bots.entry(bot_id.to_string()).or_insert(0) += 1;", "bots are counted");
    must(USAGE, "*stats.functions.entry(function.to_string()).or_insert(0) += 1;", "functions are counted");
    must(USAGE, "stats.failures += 1", "failures are counted");
    must(USAGE, "stats.last_success_at = Some(now)", "successes have a timestamp");
    must(USAGE, "pub fn record_call(", "the registry exposes record_call");
    must(USAGE, "self.usage.record(plugin, bot_id, function, error)", "record_call forwards the sample");
    must(USAGE, "pub fn usage_snapshot(", "the manager reads a snapshot");
});

check("the listing reads the live registry, not the installed manifest", () => {
    must(HANDLERS, "botcorepkg::plugin::global_registry()", "the runtime registry is consulted");
    assert(/registry\s*\n?\s*\.list\(\)/.test(HANDLERS), "registered names come from the registry");
    must(HANDLERS, "registry.usage_snapshot()", "usage comes from the registry");
    assert(/let \(registered, usage\) = match botcorepkg::plugin::global_registry\(\)/.test(HANDLERS),
        "the listing builds both sets together");
});

check("used, unused and unknown are separate rendered states", () => {
    must(RENDER, "data-usage-state=\"{state}\"", "usage state is machine-readable");
    must(RENDER, "plugins-usage-unknown", "unknown has its own catalogue key");
    must(RENDER, "Unknown — not registered in this server process", "unknown says why");
    must(RENDER, "plugins-usage-unused", "unused has its own catalogue key");
    must(RENDER, "Installed and signed, no calls since this server started", "unused is not treated as used");
    must(RENDER, "data-usage-state=\"used\"", "a called plugin renders a used block");
    must(RENDER, "plugins-usage-calls", "the used block reports calls");
    must(RENDER, "plugins-usage-bots", "the used block reports bots");
    must(RENDER, "plugins-usage-functions", "the used block reports functions");
    must(RENDER, "plugins-usage-last-error", "the used block reports the last error");
    must(RENDER, "fn render_runtime_registry", "the registry itself is listed");
    must(RENDER, "Runtime registry", "the registry list is labelled");
});

check("install, enable, disable, remove and denied all reach the audit ring", () => {
    must(AUDIT, "pub struct AuditEntry", "audit entries are structured");
    must(AUDIT, "MAX_ENTRIES: usize = 50", "the audit ring is bounded");
    must(AUDIT, "entries.push_front(entry)", "newest audit entry comes first");

    must(HANDLERS, 'audit::record("install", &manifest.name, &manifest.version)', "install is audited");
    must(HANDLERS, 'audit::record("denied", &manifest.name, "signing not configured")', "missing signing is audited");
    must(HANDLERS, 'audit::record("denied", &manifest.name, "unsafe manifest name")', "unsafe names are audited");
    must(HANDLERS, 'audit::record("denied", &manifest.name, "signing failed")', "sign failures are audited");
    must(HANDLERS, 'audit::record("denied", &manifest.name, "Drive write failed")', "write failures are audited");

    must(HANDLERS, "updated.enabled = !updated.enabled;", "toggle flips activation");
    must(HANDLERS, "sign_manifest(&mut updated, &key)", "toggle re-signs the changed payload");
    must(HANDLERS, 'let action = if updated.enabled { "enable" } else { "disable" };', "activation is audited by outcome");
    must(HANDLERS, "audit::record(action, &updated.name, &updated.version)", "enable/disable is audited");
    must(HANDLERS, 'audit::record("denied", &updated.name, "re-sign failed")', "a refused toggle is audited");
    must(HANDLERS, "let view = handle_list_plugins(State(state.clone())).await.0;", "a failed toggle keeps the listing");

    must(HANDLERS, '(state.delete_from_drive)(bucket, &manifest_path)', "remove deletes only the manifest");
    must(HANDLERS, 'audit::record("remove", &manifest.name, &manifest.version)', "remove is audited");
    must(HANDLERS, 'audit::record("denied", &manifest.name, "Drive delete failed")', "a failed remove is audited");
    must(HANDLERS, "let view = handle_list_plugins(State(state.clone())).await.0;", "a failed remove keeps the listing");
});

check("the manager never renders an error panel as an installed plugin", () => {
    must(HANDLERS, 'render_listing(&state, Some("installed"))', "only the accepted upload is marked installed");
    must(HANDLERS, 'data-plugin-upload="denied"', "rejected uploads carry a denied marker");
    must(RENDER, 'data-plugin-upload="{marker}"', "the upload outcome is rendered as a marker");
    must(WORKFLOW, "if (marker === 'denied') return 'denied';", "the client honours the denied marker");
    must(WORKFLOW, "if (marker === 'installed') return rootCard(root, name, version) ? 'installed' : 'denied';",
        "the client needs the resulting card, not just a 200");
    must(WORKFLOW, "if (error) return 'denied';", "an error panel is a denial");
    must(WORKFLOW, "data-signing", "the client reads the signing capability");
    must(WORKFLOW, "data-support", "the client reads the support capability");
});

check("the manager can explain permissions and runtime registration", () => {
    must(RENDER, "data-plugin-runtime=\"{runtime}\"", "runtime registration is on the card");
    must(RENDER, "data-plugin-permissions=\"{perms_attr}\"", "permissions are on the card");
    must(RENDER, "data-plugin-functions=\"{funcs_attr}\"", "functions are on the card");
    must(RENDER, 'hx-post="/api/ui/plugins/{id}/toggle"', "activation is an explicit action");
    must(RENDER, 'hx-delete="/api/ui/plugins/{id}"', "removal is an explicit action");
    must(WORKFLOW, "plugins-detail-permissions", "the drawer names permissions");
    must(WORKFLOW, "plugins-detail-registered", "the drawer distinguishes registration");
    must(WORKFLOW, "plugins-detail-not-registered", "the drawer distinguishes unknown registration");
    must(WORKFLOW, "event.key !== 'Escape'", "the drawer/preview close from the keyboard");
    must(WORKFLOW, "document.activeElement", "the last focused control is restored");
});

const routes = /configure_plugin_routes[\s\S]{0,900}/.exec(HANDLERS);
assert(routes, "the plugin routes are declared");
must(routes[0], '.route("/api/ui/plugins", get(handle_list_plugins))', "the list route exists");
must(routes[0], '.route("/api/ui/plugins/:id/toggle", post(handle_toggle_plugin))', "the toggle route exists");
must(routes[0], '.route("/api/ui/plugins/:id", delete(handle_remove_plugin))', "the remove route exists");
must(routes[0], '.route("/api/ui/plugins/upload", post(handle_upload_manifest))', "the upload route exists");
checks.push("the installed lifecycle exposes list, upload, toggle and remove");
console.log("PASS: the installed lifecycle exposes list, upload, toggle and remove");

check("a refusal carries a real HTTP status and keeps the same fragment", () => {
    must(HANDLERS, "http::StatusCode", "the handlers import the status type");
    must(HANDLERS, "fn fragment(status: StatusCode, body: String) -> Response",
        "one helper maps a status onto the existing fragment");
    assert(/pub async fn handle_upload_manifest\([\s\S]{0,160}\) -> Response \{/.test(HANDLERS),
        "upload answers with a typed response");
    assert(/pub async fn handle_toggle_plugin\([\s\S]{0,160}\) -> Response \{/.test(HANDLERS),
        "toggle answers with a typed response");
    assert(/pub async fn handle_remove_plugin\([\s\S]{0,160}\) -> Response \{/.test(HANDLERS),
        "remove answers with a typed response");

    must(HANDLERS, 'fragment(StatusCode::FORBIDDEN, format!("{notice}{view}"))',
        "a refused toggle is 403");
    must(HANDLERS, "fragment(StatusCode::BAD_REQUEST, view)",
        "a toggle with an unsafe name is 400");
    assert(/StatusCode::FORBIDDEN,[\s\S]{0,120}render::signing_missing_panel/.test(HANDLERS),
        "an unsigned upload is 403 with the signing panel");
    assert(/StatusCode::BAD_REQUEST[\s\S]{0,120}upload_error/.test(HANDLERS),
        "a malformed upload is 400 with the error fragment");
    assert(/StatusCode::BAD_GATEWAY[\s\S]{0,160}upload_error/.test(HANDLERS),
        "a Drive write failure is 502, not a success");
    assert(/fragment\(\s*StatusCode::OK,/.test(HANDLERS), "success stays 200");
    assert(!/return Html\(upload_error/.test(HANDLERS),
        "no refusal returns a bare Html 200");
    must(HANDLERS, 'data-plugin-upload="denied"', "refusals keep the denied marker");

    must(WORKFLOW, "event.detail.xhr", "the client reads the real error body");
    must(WORKFLOW, "noticeText(body)", "the client surfaces the server notice");
    assert(/return response\.text\(\);/.test(WORKFLOW),
        "the upload parses the refusal fragment instead of throwing on !ok");
});

check("reload re-discovers Drive manifests and remove leaves the registry", () => {
    must(HANDLERS, '.route("/api/ui/plugins/reload", post(handle_reload_plugins))',
        "the reload route exists");
    must(HANDLERS, "pub use super::reload::handle_reload_plugins;",
        "the routing module re-exports the reload handler");
    must(RELOAD, "pub async fn handle_reload_plugins",
        "the reload handler is its own module");
    must(RELOAD, "botcorepkg::plugin::discover_from_loader",
        "reload uses the shared discovery step");
    must(RELOAD, "StatusCode::NOT_IMPLEMENTED", "a build without a registry answers 501");
    must(RELOAD, "StatusCode::BAD_GATEWAY", "an unreadable Drive scan answers 502");
    must(HANDLERS, "registry.unregister(&manifest.name).await",
        "remove drops the runtime registry entry");
    must(DISCOVERY, "pub async fn discover_from_loader", "discovery offers a loader entry point");
    must(DISCOVERY, "async fn register_text", "both scans share the same gates");
    must(DISCOVERY, "registry.register(manifest).await", "reload still passes the registry gates");
    must(PAGE, 'hx-post="/api/ui/plugins/reload"', "the manager exposes the reload action");
    must(PAGE, 'data-i18n="plugins-action-reload"', "the reload action is translated");
    for (const locale of LOCALES) {
        const catalog = repo(`botlib/locales/${locale}/suite-system.ftl`);
        for (const key of ["plugins-action-reload", "plugins-reload-done",
            "plugins-reload-failed", "plugins-reload-unsupported"]) {
            must(catalog, key + " =", `${locale} carries ${key}`);
        }
    }
});

check("the Plugins launcher is administrator-only", () => {
    // Read the shipped registry array, not a copy of the entry.
    const arraySource = /const APPS_REGISTRY = (\[[\s\S]*?\n\]);/.exec(REGISTRY);
    assert(arraySource, "the launcher registry is a literal array");
    const apps = new Function("return " + arraySource[1] + ";")();
    const plugins = apps.filter((app) => app.id === "plugins");
    assert.strictEqual(plugins.length, 1, "there is exactly one Plugins launcher entry");
    assert.strictEqual(plugins[0].admin, true, "the Plugins entry carries admin: true");

    // The role check itself: the shipped start-menu predicate must hide an
    // admin entry for a non-admin and show it for an admin. Evaluate the real
    // `isPreviewEntry`/`listable` closures with WM.canSeeAdminApps mocked.
    must(REGISTRY, "function canSeeAdminApps()", "the launcher exposes the role predicate");
    must(REGISTRY, "window.GBAuth.isAdmin", "the role predicate reads the auth probe");
    must(START_MENU, 'if (app.admin === true || app.launcher_visibility === "admin") {',
        "the start menu checks the admin flag");
    must(START_MENU, "WM.canSeeAdminApps && WM.canSeeAdminApps()",
        "the start menu asks the launcher role predicate");

    const previewSource = /const isPreviewEntry = \(app\) =>[\s\S]*?;\n/.exec(START_MENU);
    const listableSource = /const listable = \(app\) => \{[\s\S]*?\n    \};/.exec(START_MENU);
    assert(previewSource, "the start-menu preview predicate is present");
    assert(listableSource, "the start-menu listable predicate is present");
    const makeListable = (admin) => new Function(
        "WM", "window", "previewAllowed", "previewOn",
        previewSource[0] + "\n" + listableSource[0] + "\nreturn listable;",
    )(
        { canSeeAdminApps: () => admin, isPreviewId: () => false },
        { isAppHidden: () => false, GBPreviewMode: { isOn: () => false } },
        new Set(),
        false,
    );

    assert.strictEqual(makeListable(false)(plugins[0]), false,
        "a non-admin start menu hides Plugins");
    assert.strictEqual(makeListable(true)(plugins[0]), true,
        "an admin start menu shows Plugins");
    const ordinary = apps.filter((app) => app.id === "chat")[0];
    assert(ordinary, "the registry still has an ordinary launcher entry");
    assert.strictEqual(makeListable(false)(ordinary), true,
        "the admin gate does not hide ordinary apps");
});

check("the server marks #plugin-list as supported", () => {
    must(RENDER, 'id="plugin-list"', "the list fragment has its documented id");
    const listBody = /fn render_list\([\s\S]*?\n\}/.exec(RENDER);
    assert(listBody, "render_list is present");
    const open = listBody[0].indexOf('<div id="plugin-list"');
    const support = listBody[0].indexOf('data-support="supported"');
    const signing = listBody[0].indexOf('data-signing="');
    assert(open !== -1 && support > open && signing > support,
        "the opening #plugin-list tag emits data-support before data-signing");
    must(listBody[0], 'html.push_str(r#" data-support="supported" data-signing=""#);',
        "support is emitted unconditionally on the same tag");
    must(RENDER, 'data-support="supported" data-signing="', "support and signing are distinct capabilities");
    must(RENDER, 'id="plugin-list" data-plugin-upload="denied" data-support="supported" data-signing="missing"',
        "the signing-missing panel keeps the capability");
    must(HANDLERS, 'id="plugin-list" data-plugin-upload="denied" data-support="supported"',
        "the upload error fragment keeps the capability");
    must(WORKFLOW, "list.getAttribute('data-support') !== 'unsupported'",
        "the client treats unsupported as the only negative value");
    assert(!/data-support="unsupported"/.test(RENDER),
        "this build does not ship the unsupported state");
});

check("the plugin API is administrator-only in the RBAC matrix", () => {
    // #3383 — the launcher already hides Plugins from non-admins, but the
    // server must enforce it too. The route table is the first gate; a
    // signed-in ordinary user is denied with "Insufficient role" (HTTP 403)
    // before any handler runs.
    const pluginRules = /RoutePermission::new\("\/api\/ui\/plugins\/\*\*", "(?:GET|POST|DELETE)", ""\)[\s\S]{0,80}\.with_roles\(vec!\["Admin"\.into\(\), "SuperAdmin"\.into\(\)\]\)/g;
    const matches = RBAC_UI.match(pluginRules) || [];
    assert.strictEqual(matches.length, 3,
        "GET, POST and DELETE /api/ui/plugins/** must each require Admin and SuperAdmin");
    for (const method of ["GET", "POST", "DELETE"]) {
        const rule = new RegExp(
            'RoutePermission::new\\("/api/ui/plugins/\\*\\*", "' + method +
            '", ""\\)\\s*\\n\\s*\\.with_roles\\(vec!\\["Admin"\\.into\\(\\), "SuperAdmin"\\.into\\(\\)\\]\\)',
        );
        assert(rule.test(RBAC_UI), method + " /api/ui/plugins/** must carry the admin role gate");
    }
    must(RBAC_UI, "plugins_prefix_covers_mounted_verbs_with_admin_role",
        "the catalogue test pins the admin role requirement");
    must(RBAC_UI, "plugins_endpoints_allow_admin_and_deny_user_and_anonymous",
        "the decision table denies a signed-in non-admin");
    must(RBAC_UI, "must be denied for a signed-in non-admin",
        "the Rust test asserts the 403 path");

    // The suite page shell and legacy page live behind /suite/plugins, whose
    // specific rules must precede the broad /suite/** grant (first match wins).
    must(RBAC_APP, 'RoutePermission::new("/suite/plugins", "GET", "")',
        "the legacy plugin page is gated");
    must(RBAC_APP, 'RoutePermission::new("/suite/plugins/**", "GET", "")',
        "the plugin page shell is gated");
    const pluginPage = RBAC_APP.indexOf('RoutePermission::new("/suite/plugins/**", "GET", "")');
    const suiteWildcard = RBAC_APP.indexOf('RoutePermission::new("/suite/**", "GET", "")');
    assert(pluginPage !== -1 && suiteWildcard !== -1 && pluginPage < suiteWildcard,
        "the plugin rule must be declared before the /suite/** wildcard");
    must(RBAC_APP, 'mod plugin_catalogue_tests;', "the plugin page test module is wired");
    must(RBAC_PLUGIN_TESTS, "plugin_suite_page_denies_non_admin_before_the_wildcard",
        "the Rust test exercises the real route table");
    must(RBAC_PLUGIN_TESTS, '"/suite/plugins/plugins.html"',
        "the Rust test covers the shipped page shell");
    must(RBAC_PLUGIN_TESTS, "must be denied for a signed-in non-admin",
        "the suite page is denied to a non-admin");
});

check("PLUGIN_CALL runs discovery to usage offline through a stub transport", () => {
    // #3383 residual: a source-only chain does not prove the handler can run.
    // The keyword now sends through a transport seam; the Rust test drives the
    // same `call_and_record` entry point with a stub, so discovery, authorize,
    // request building, invocation and telemetry are exercised without a
    // network, TLS certificate or allowlisted public host.
    must(CALL, "pub(crate) trait PluginTransport", "the network send is behind a seam");
    must(CALL, "fn send<'a>(&'a self, request: plugin::PluginRequest) -> TransportFuture<'a>",
        "the transport receives the built request");
    must(CALL, "call_and_record(registry, &call_user, name, fn_name, &ReqwestTransport)",
        "the registered Rhai keyword enters the tested entry point");
    must(CALL, "registry.record_call(", "the shared entry point records usage");
    must(CALL, 'error_text("plugin is not authorized")', "authorize failures are reported");
    must(CALL, 'error_text("plugin request could not be built")', "lookup failures are reported");
    must(CALL, "validate_url_ssrf_strict(&request.url)", "the SSRF gate stays in the shared path");
    must(CALL, '#[path = "plugin_call_tests.rs"]', "the offline test module is wired");

    must(CALL_TESTS, "plugin::discover_from_loader", "the test starts at discovery");
    must(CALL_TESTS, "PluginRegistry::with_policy", "the test uses a fail-closed registry");
    must(CALL_TESTS, "impl PluginTransport for StubTransport", "the stub replaces the network");
    must(CALL_TESTS, 'call_and_record(&registry, &caller, "sample", "lookup", &stub)',
        "the test invokes the keyword path");
    must(CALL_TESTS, 'assert_eq!(request.url, "https://api.example.com/lookup")',
        "the built request is checked");
    must(CALL_TESTS, "usage_snapshot()", "usage telemetry is read back");
    must(CALL_TESTS, "assert_eq!(stats.calls, 1)", "one call is recorded");
    must(CALL_TESTS, 'stats.functions.get("lookup")', "the function is recorded");
    must(CALL_TESTS, "stats.bots.get(bot.as_str())", "the calling bot is recorded");
    must(CALL_TESTS, "last_success_at.is_some()", "success has a timestamp");
    must(CALL_TESTS, "plugin_call_records_denied_calls_as_failures",
        "denied calls are recorded as failures too");
});

check("a designer upload is adapted, registered and callable", () => {
    // #3383 — the designer schema (`auth_type`, `functions[].params`) can never
    // pass the runtime gates (`authentication`, `bot_id`, `source_path`,
    // `functions[].method/path`). Install and reload adapt it in memory and
    // re-sign the derived runtime manifest; Drive keeps the designer JSON the
    // manager lists and toggles.
    must(DESIGNER_MOD, "mod adapter;", "the adapter module is wired");
    must(DESIGNER_MOD, "pub method: Option<String>", "an explicit method is accepted");
    must(DESIGNER_MOD, "pub path: Option<String>", "an explicit path is accepted");
    must(DESIGNER_MOD, "#[serde(default, skip_serializing_if = \"Option::is_none\")]",
        "the new optional fields keep old signed manifests canonical");

    must(ADAPTER, "pub fn designer_to_runtime(", "the schema mapping is a named unit");
    must(ADAPTER, "AuthType::Bearer => runtime::AuthType::BearerToken",
        "bearer auth is mapped");
    must(ADAPTER, "AuthType::Basic => runtime::AuthType::BasicAuth",
        "basic auth is mapped");
    must(ADAPTER, "DEFAULT_API_KEY_HEADER", "api-key auth picks a real header");
    must(ADAPTER, "DEFAULT_FUNCTION_METHOD", "a function method is synthesized");
    must(ADAPTER, 'format!("/functions/{}", function.name)',
        "a default path is synthesized");
    must(ADAPTER, "SELECT id FROM bots WHERE is_default_for_branch = TRUE",
        "the bot scope is the real default bot, not a client value");
    must(ADAPTER, "(state.get_default_bot)(&mut conn)",
        "the adapter falls back to the state's server-owned resolver");
    must(ADAPTER, "bot_id: Some(bot_id.to_string())",
        "the bot scope comes from server-owned context");
    must(ADAPTER, "source_path: Some(source_path.to_string())",
        "the Drive source path is derived, not client-supplied");
    must(ADAPTER, "sign_manifest_json_with_hex_key", "the runtime shape is re-signed");
    must(ADAPTER, "pub async fn register_uploaded(", "install can register immediately");
    must(ADAPTER, "pub async fn discover_with_adapter", "reload shares the same adapter");
    must(ADAPTER, "if key.ends_with('/')", "a directory listing is not adapted");
    must(ADAPTER, "authenticated designer manifests require a non-empty auth_vault_path",
        "authenticated manifests still need a Vault path");
    must(ADAPTER, "needs an explicit path because its name is not URL-safe",
        "synthesized paths are validated");

    must(HANDLERS, "super::adapter::register_uploaded(", "install reaches the registry");
    must(HANDLERS, "super::adapter::default_bot_id(", "install uses server-owned scope");
    must(RELOAD, "super::adapter::discover_with_adapter(",
        "reload adapts designer manifests");
    must(RELOAD, "super::adapter::default_bot_id(", "reload uses server-owned scope");

    must(ADAPTER_TESTS, "designer_manifest_registers_through_reload_and_usage_is_recorded",
        "the Rust test installs, reloads and reads usage");
    must(ADAPTER_TESTS, "discover_with_adapter(&registry, \"bot\", &bot_id, &key_hex, loader)",
        "the test drives the reload entry point");
    must(ADAPTER_TESTS, "assert_eq!(registered, 1,", "the designer manifest registers");
    must(ADAPTER_TESTS, '.authorize("sample", &bot_id)',
        "PLUGIN_CALL's lookup now resolves the upload");
    must(ADAPTER_TESTS, "https://api.example.com/functions/lookup",
        "the synthesized request is callable");
    must(ADAPTER_TESTS, "usage_snapshot()", "usage telemetry is read back");
    must(ADAPTER_TESTS, "install_registers_same_runtime_shape_without_waiting_for_reload",
        "install is covered separately from reload");
});

// Residuals the committed code still does not cover. These are reported, not
// asserted: the test must stay green while the gaps are tracked on the issue.
const residuals = [];
if (!/reload/i.test(HANDLERS) && !/reload/i.test(WORKFLOW)) {
    residuals.push("no reload route/action: only a full page reload re-reads the installed plugin");
}
if (!/StatusCode|IntoResponse with status|status\(StatusCode/.test(HANDLERS)) {
    residuals.push("denied uploads return HTTP 200 with data-plugin-upload=denied instead of a real error status");
}
if (!/impl PluginTransport for StubTransport/.test(CALL_TESTS)) {
    residuals.push("no end-to-end runtime-adoption test executes PLUGIN_CALL; this file pins the source chain only");
}
if (!/with_roles\(vec!\["Admin"\.into\(\), "SuperAdmin"\.into\(\)\]\)/.test(RBAC_UI)) {
    residuals.push("the plugin API is auth-only, not administrator-only");
}

console.log(`\nissue #3383 offline: PASS (${checks.length} checks)`);
for (const residual of residuals) console.log("RESIDUAL: " + residual);
