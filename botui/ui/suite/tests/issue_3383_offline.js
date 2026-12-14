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
const WORKFLOW = repo("botui/ui/suite/plugins/plugins-workflow.js");
const REGISTRY = repo("botui/ui/suite/js/window-manager/01_registry.js");

const checks = [];
function check(name, run) {
    run();
    checks.push(name);
    console.log("PASS: " + name);
}

check("every PLUGIN_CALL records the bot, function and outcome", () => {
    must(CALL, "registry.record_call(", "the keyword must report usage");
    must(CALL, "&call_user.bot_id.to_string()", "the calling bot id is recorded");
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

// Residuals the committed code still does not cover. These are reported, not
// asserted: the test must stay green while the gaps are tracked on the issue.
const residuals = [];
if (!/reload/i.test(HANDLERS) && !/reload/i.test(WORKFLOW)) {
    residuals.push("no reload route/action: only a full page reload re-reads the installed plugin");
}
const pluginsEntry = /id: "plugins"[^\n]*/.exec(REGISTRY);
if (!pluginsEntry || !/\badmin:\s*true\b/.test(pluginsEntry[0])) {
    residuals.push("launcher entry /suite/plugins is not admin-gated (no admin: true)");
}
if (!/data-support/.test(HANDLERS) && !/data-support/.test(RENDER)) {
    residuals.push("the server never emits data-support; only the client marks an unsupported response");
}
if (!/StatusCode|IntoResponse with status|status\(StatusCode/.test(HANDLERS)) {
    residuals.push("denied uploads return HTTP 200 with data-plugin-upload=denied instead of a real error status");
}
if (!/\bplugin_call\b/.test(WORKFLOW) && !/\bPLUGIN_CALL\b/.test(WORKFLOW)) {
    residuals.push("no end-to-end runtime-adoption test executes PLUGIN_CALL; this file pins the source chain only");
}

console.log(`\nissue #3383 offline: PASS (${checks.length} checks)`);
for (const residual of residuals) console.log("RESIDUAL: " + residual);
