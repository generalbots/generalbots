use super::common::{compile_regex, find_root, must_all, read_repo};
use super::refusal_carries_real_http_status_and_keeps_same::regex_matches;

#[test]
fn every_plugin_call_records_bot_function_and_outcome() {
    let root = find_root();
    let call = read_repo(&root, "botserver/crates/botbasic_system/src/keywords/plugin_call.rs");
    must_all(
        &call,
        &[
            "registry.record_call(",
            "&user.bot_id.to_string()",
            "fn_name",
            "result.strip_prefix(\"PluginError: \")",
            "let error = result.strip_prefix",
        ],
        "plugin call usage",
    );
}

#[test]
fn usage_counters_distinguish_calls_bots_functions_failures() {
    let root = find_root();
    let usage = read_repo(&root, "botserver/crates/botcorepkg/src/plugin_usage.rs");
    must_all(&usage, &["pub struct PluginCallStats"], "stats shape");
    for field in [
        "calls",
        "failures",
        "last_call_at",
        "last_success_at",
        "last_error_at",
        "last_error",
        "last_bot_id",
        "last_function",
        "bots",
        "functions",
    ] {
        let needle = format!("pub {field}:");
        let message = format!("stats field {field}");
        must_all(&usage, &[needle.as_str()], &message);
    }
    must_all(
        &usage,
        &[
            "stats.calls += 1",
            "*stats.bots.entry(bot_id.to_string()).or_insert(0) += 1;",
            "*stats.functions.entry(function.to_string()).or_insert(0) += 1;",
            "stats.failures += 1",
            "stats.last_success_at = Some(now)",
            "pub fn record_call(",
            "self.usage.record(plugin, bot_id, function, error)",
            "pub fn usage_snapshot(",
        ],
        "usage counters",
    );
}

#[test]
fn listing_reads_live_registry_not_installed_manifest() {
    let root = find_root();
    let handlers = read_repo(
        &root,
        "botserver/crates/botdesigner/src/plugin_manifest/handlers.rs",
    );
    must_all(
        &handlers,
        &[
            "botcorepkg::plugin::global_registry()",
            "registry.usage_snapshot()",
        ],
        "plugin listing",
    );
    assert!(regex_matches(r"registry\s*\n?\s*\.list\(\)", &handlers));
    assert!(handlers.contains(
        "let (registered, usage) = match botcorepkg::plugin::global_registry()"
    ));
}

#[test]
fn used_unused_unknown_are_separate_rendered_states() {
    let root = find_root();
    let render = read_repo(
        &root,
        "botserver/crates/botdesigner/src/plugin_manifest/render.rs",
    );
    must_all(
        &render,
        &[
            "data-usage-state=\"{state}\"",
            "plugins-usage-unknown",
            "Unknown — not registered in this server process",
            "plugins-usage-unused",
            "Installed and signed, no calls since this server started",
            "data-usage-state=\"used\"",
            "plugins-usage-calls",
            "plugins-usage-bots",
            "plugins-usage-functions",
            "plugins-usage-last-error",
            "fn render_runtime_registry",
            "Runtime registry",
        ],
        "usage rendering",
    );
}

#[test]
fn install_enable_disable_remove_and_denied_reach_audit_ring() {
    let root = find_root();
    let audit = read_repo(
        &root,
        "botserver/crates/botdesigner/src/plugin_manifest/audit.rs",
    );
    let handlers = read_repo(
        &root,
        "botserver/crates/botdesigner/src/plugin_manifest/handlers.rs",
    );
    must_all(
        &audit,
        &[
            "pub struct AuditEntry",
            "MAX_ENTRIES: usize = 50",
            "entries.push_front(entry)",
        ],
        "plugin audit",
    );
    must_all(
        &handlers,
        &[
            "audit::record(\"install\", &manifest.name, &manifest.version)",
            "audit::record(\"denied\", &manifest.name, \"signing not configured\")",
            "audit::record(\"denied\", &manifest.name, \"unsafe manifest name\")",
            "audit::record(\"denied\", &manifest.name, \"signing failed\")",
            "audit::record(\"denied\", &manifest.name, \"Drive write failed\")",
            "updated.enabled = !updated.enabled;",
            "sign_manifest(&mut updated, &key)",
            "let action = if updated.enabled { \"enable\" } else { \"disable\" };",
            "audit::record(action, &updated.name, &updated.version)",
            "audit::record(\"denied\", &updated.name, \"re-sign failed\")",
            "let view = handle_list_plugins(State(state.clone())).await.0;",
            "(state.delete_from_drive)(bucket, &manifest_path)",
            "audit::record(\"remove\", &manifest.name, &manifest.version)",
            "audit::record(\"denied\", &manifest.name, \"Drive delete failed\")",
        ],
        "plugin audit handlers",
    );
}

#[test]
fn manager_never_renders_error_panel_as_installed_plugin() {
    let root = find_root();
    let handlers = read_repo(
        &root,
        "botserver/crates/botdesigner/src/plugin_manifest/handlers.rs",
    );
    let render = read_repo(
        &root,
        "botserver/crates/botdesigner/src/plugin_manifest/render.rs",
    );
    let workflow = read_repo(&root, "botui/ui/suite/plugins/plugins-workflow.js");
    must_all(
        &handlers,
        &[
            "render_listing(&state, Some(\"installed\"))",
            "data-plugin-upload=\"denied\"",
        ],
        "upload handlers",
    );
    must_all(
        &render,
        &["data-plugin-upload=\"{marker}\""],
        "upload marker render",
    );
    must_all(
        &workflow,
        &[
            "if (marker === 'denied') return 'denied';",
            "if (marker === 'installed') return rootCard(root, name, version) ? 'installed' : 'denied';",
            "if (error) return 'denied';",
            "data-signing",
            "data-support",
        ],
        "plugins workflow",
    );
}

#[test]
fn manager_explains_permissions_and_runtime_registration() {
    let root = find_root();
    let render = read_repo(
        &root,
        "botserver/crates/botdesigner/src/plugin_manifest/render.rs",
    );
    let workflow = read_repo(&root, "botui/ui/suite/plugins/plugins-workflow.js");
    must_all(
        &render,
        &[
            "data-plugin-runtime=\"{runtime}\"",
            "data-plugin-permissions=\"{perms_attr}\"",
            "data-plugin-functions=\"{funcs_attr}\"",
            "hx-post=\"/api/ui/plugins/{id}/toggle\"",
            "hx-delete=\"/api/ui/plugins/{id}\"",
        ],
        "plugin card",
    );
    must_all(
        &workflow,
        &[
            "plugins-detail-permissions",
            "plugins-detail-registered",
            "plugins-detail-not-registered",
            "event.key !== 'Escape'",
            "document.activeElement",
        ],
        "plugin drawer",
    );
}

#[test]
fn installed_lifecycle_exposes_list_upload_toggle_remove() {
    let root = find_root();
    let handlers = read_repo(
        &root,
        "botserver/crates/botdesigner/src/plugin_manifest/handlers.rs",
    );
    let routes = regex_capture(r"configure_plugin_routes[\s\S]{0,900}", &handlers);
    must_all(
        &routes,
        &[
            ".route(\"/api/ui/plugins\", get(handle_list_plugins))",
            ".route(\"/api/ui/plugins/:id/toggle\", post(handle_toggle_plugin))",
            ".route(\"/api/ui/plugins/:id\", delete(handle_remove_plugin))",
            ".route(\"/api/ui/plugins/upload\", post(handle_upload_manifest))",
        ],
        "plugin routes",
    );
}

fn regex_capture(pattern: &str, text: &str) -> String {
    match compile_regex(pattern).find(text).map(|m| m.as_str().to_string()) {
        Some(capture) => capture,
        None => {
            assert!(false, "capture");
            String::new()
        }
    }
}
