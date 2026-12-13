//! #3383 — HTML renderers for the Plugin Manager list.
//!
//! Kept apart from the handlers so `handlers.rs` stays a routing/Drive module.
//! Every user-facing string is a `data-i18n` key; the catalogue carries all ten
//! locales.

use std::collections::{HashMap, HashSet};

use botcorepkg::plugin::PluginCallStats;

use super::audit::{self, AuditEntry};
use super::{html_escape, ExposedFunction, PluginManifest, PluginStateEntry};

pub(super) struct ListContext<'a> {
    pub signing_configured: bool,
    pub usage: &'a HashMap<String, PluginCallStats>,
    pub registered: &'a HashSet<String>,
}

/// `upload` marks the result of a POST /upload so the frontend can tell an
/// accepted manifest from an error panel that also carries `id="plugin-list"`.
pub(super) fn render_list(
    plugins: &[PluginStateEntry],
    ctx: &ListContext<'_>,
    upload: Option<&str>,
) -> String {
    let mut html = String::new();
    html.push_str(r#"<div id="plugin-list""#);
    if let Some(marker) = upload {
        html.push_str(&format!(r#" data-plugin-upload="{marker}""#));
    }
    html.push_str(r#" data-signing=""#);
    html.push_str(if ctx.signing_configured { "configured" } else { "missing" });
    html.push_str(r#"">"#);

    if !ctx.signing_configured {
        html.push_str(&signing_banner());
    }

    for entry in plugins {
        html.push_str(&render_card(&entry.manifest, ctx));
    }

    if plugins.is_empty() {
        html.push_str(r##"<div class="empty-state">"##);
        html.push_str(r##"<h3 data-i18n="plugins-state-empty-title">No plugins installed</h3>"##);
        html.push_str(r##"<p data-i18n="plugins-state-empty-desc">A plugin adds tools and channels to this bot. Upload a manifest to install one.</p>"##);
        html.push_str(r##"</div>"##);
    }

    html.push_str(&render_audit(6));
    html.push_str(&render_runtime_registry(ctx));
    html.push_str("</div>");
    html
}

/// #3383 — the runtime registry is the only place `PLUGIN_CALL` can reach.
/// Show it even when a manifest lives in a different schema than the manager
/// writes, so usage proof does not depend on the manager's own records.
fn render_runtime_registry(ctx: &ListContext<'_>) -> String {
    if ctx.registered.is_empty() && ctx.usage.is_empty() {
        return String::new();
    }
    let mut names: Vec<&String> = ctx.registered.iter().collect();
    for name in ctx.usage.keys() {
        if !ctx.registered.contains(name) {
            names.push(name);
        }
    }
    names.sort();
    let mut rows = String::new();
    for name in names {
        let stats = ctx.usage.get(name);
        let calls = stats.map(|value| value.calls).unwrap_or(0);
        let bots = stats
            .map(|value| join_counts(&value.bots))
            .unwrap_or_default();
        let functions = stats
            .map(|value| join_counts(&value.functions))
            .unwrap_or_default();
        let error = stats
            .and_then(|value| value.last_error.as_deref())
            .map(|value| {
                format!(
                    r#" · <span data-i18n="plugins-usage-last-error">Last error</span>: <code>{}</code>"#,
                    html_escape(value)
                )
            })
            .unwrap_or_default();
        rows.push_str(&format!(
            concat!(
                r##"<li><strong>{name}</strong>"##,
                r##" · <span data-i18n="plugins-usage-calls">Calls since start</span>: {calls}"##,
                r##" · <span data-i18n="plugins-usage-bots">Bots</span>: {bots}"##,
                r##" · <span data-i18n="plugins-usage-functions">Functions called</span>: {functions}"##,
                "{error}</li>"##,
            ),
            name = html_escape(name),
        ));
    }
    format!(
        concat!(
            r##"<details class="plugin-runtime">"##,
            r##"<summary data-i18n="plugins-runtime-title">Runtime registry</summary>"##,
            r##"<ul class="runtime-list">{rows}</ul>"##,
            r##"</details>"##,
        ),
        rows = rows
    )
}

fn render_card(manifest: &PluginManifest, ctx: &ListContext<'_>) -> String {
    let enabled = manifest.enabled;
    let status = if enabled { "active" } else { "inactive" };
    let status_key = if enabled {
        "plugins-status-enabled"
    } else {
        "plugins-status-disabled"
    };
    let status_label = if enabled { "Enabled" } else { "Disabled" };
    let toggle_key = if enabled {
        "plugins-action-disable"
    } else {
        "plugins-action-enable"
    };
    let toggle_label = if enabled { "Disable" } else { "Enable" };
    let toggle_disabled = if ctx.signing_configured { "" } else { " disabled" };
    let enabled_state = if enabled { "enabled" } else { "disabled" };
    let usage = render_usage(manifest, ctx);
    let permissions_attr = manifest.permissions.join(", ");
    let functions_attr = manifest
        .functions
        .iter()
        .map(|function| function.name.as_str())
        .collect::<Vec<_>>()
        .join(", ");
    let runtime = if ctx.registered.contains(&manifest.name) {
        "registered"
    } else {
        "unknown"
    };

    format!(
        concat!(
            r##"<div class="plugin-card {status}" data-plugin-name="{name}" data-plugin-version="{version}" data-plugin-status="{enabled_state}" data-plugin-installed="signed" data-plugin-runtime="{runtime}" data-plugin-permissions="{perms_attr}" data-plugin-functions="{funcs_attr}">"##,
            r##"<div class="plugin-header">"##,
            r##"<div class="plugin-info">"##,
            r##"<h3 class="plugin-name">{name}</h3>"##,
            r##"<span class="plugin-version">v{version}</span>"##,
            r##"</div>"##,
            r##"<div class="plugin-status {status} {status_key}"><span data-i18n="{status_key}">{status_label}</span></div>"##,
            r##"</div>"##,
            r##"<p class="plugin-desc">{desc}</p>"##,
            r##"<div class="plugin-meta">"##,
            r##"<span class="meta-item"><span data-i18n="plugins-meta-auth">Auth</span>: {auth}</span>"##,
            r##"<span class="meta-item"><span data-i18n="plugins-meta-functions">Functions</span>: {funcs}</span>"##,
            r##"<span class="meta-item"><span data-i18n="plugins-meta-permissions">Permissions</span>: {perms}</span>"##,
            r##"</div>"##,
            "{usage}",
            "{funcs_html}",
            r##"<div class="plugin-actions">"##,
            r##"<button class="btn btn-sm btn-outline" type="button" data-plugin-details>"##,
            r##"<span data-i18n="plugins-action-details">Details</span></button>"##,
            r##"<button class="btn btn-sm btn-outline" type="button""##,
            r##" hx-post="/api/ui/plugins/{id}/toggle""##,
            r##" hx-target="#plugin-list" hx-swap="outerHTML"{toggle_disabled}>"##,
            r##"<span data-i18n="{toggle_key}">{toggle_label}</span></button>"##,
            r##"<button class="btn btn-sm btn-danger" type="button""##,
            r##" hx-delete="/api/ui/plugins/{id}""##,
            r##" hx-target="#plugin-list" hx-swap="outerHTML""##,
            r##" hx-confirm="Remove this plugin?"><span data-i18n="plugins-action-remove">Remove</span></button>"##,
            r##"</div>"##,
            r##"</div>"##,
        ),
        status = status,
        name = html_escape(&manifest.name),
        version = html_escape(&manifest.version),
        status_key = status_key,
        status_label = status_label,
        enabled_state = enabled_state,
        desc = html_escape(&manifest.description),
        auth = html_escape(manifest.auth_type.as_str()),
        funcs = manifest.functions.len(),
        perms = manifest.permissions.len(),
        perms_attr = html_escape(&permissions_attr),
        funcs_attr = html_escape(&functions_attr),
        runtime = runtime,
        usage = usage,
        funcs_html = render_functions(&manifest.functions),
        id = manifest.id,
        toggle_disabled = toggle_disabled,
        toggle_key = toggle_key,
        toggle_label = toggle_label,
    )
}

fn render_usage(manifest: &PluginManifest, ctx: &ListContext<'_>) -> String {
    if !ctx.registered.contains(&manifest.name) {
        return usage_block(
            "unknown",
            "plugins-usage-unknown",
            "Unknown — not registered in this server process",
        );
    }
    let Some(stats) = ctx.usage.get(&manifest.name) else {
        return usage_block(
            "unused",
            "plugins-usage-unused",
            "Installed and signed, no calls since this server started",
        );
    };
    if stats.calls == 0 {
        return usage_block(
            "unused",
            "plugins-usage-unused",
            "Installed and signed, no calls since this server started",
        );
    }

    let mut items = vec![format!(
        r#"<span class="usage-item"><span data-i18n="plugins-usage-calls">Calls since start</span>: {calls}</span>"#,
        calls = stats.calls
    )];
    if let Some(at) = stats.last_call_at.as_deref() {
        items.push(format!(
            r#"<span class="usage-item"><span data-i18n="plugins-usage-last-call">Last call</span>: <time datetime="{raw}">{short}</time></span>"#,
            raw = html_escape(at),
            short = html_escape(&short_time(at)),
        ));
    }
    if let Some(at) = stats.last_success_at.as_deref() {
        items.push(format!(
            r#"<span class="usage-item"><span data-i18n="plugins-usage-last-success">Last success</span>: <time datetime="{raw}">{short}</time></span>"#,
            raw = html_escape(at),
            short = html_escape(&short_time(at)),
        ));
    }
    if !stats.bots.is_empty() {
        items.push(format!(
            r#"<span class="usage-item"><span data-i18n="plugins-usage-bots">Bots</span>: {bots}</span>"#,
            bots = html_escape(&join_counts(&stats.bots)),
        ));
    }
    if !stats.functions.is_empty() {
        items.push(format!(
            r#"<span class="usage-item"><span data-i18n="plugins-usage-functions">Functions called</span>: {functions}</span>"#,
            functions = html_escape(&join_counts(&stats.functions)),
        ));
    }
    if let Some(error) = stats.last_error.as_deref() {
        items.push(format!(
            r#"<span class="usage-item usage-error"><span data-i18n="plugins-usage-last-error">Last error</span>: <code>{error}</code></span>"#,
            error = html_escape(error),
        ));
    }

    format!(
        r#"<div class="plugin-usage" data-usage-state="used"><span class="usage-title" data-i18n="plugins-usage-title">Runtime usage</span>{items}</div>"#,
        items = items.join("")
    )
}

fn usage_block(state: &str, key: &str, fallback: &str) -> String {
    format!(
        r#"<div class="plugin-usage" data-usage-state="{state}"><span class="usage-title" data-i18n="plugins-usage-title">Runtime usage</span><span class="usage-note" data-i18n="{key}">{fallback}</span></div>"#
    )
}

fn join_counts(map: &std::collections::BTreeMap<String, u64>) -> String {
    map.iter()
        .map(|(name, count)| format!("{name}={count}"))
        .collect::<Vec<_>>()
        .join(", ")
}

fn short_time(value: &str) -> String {
    chrono::DateTime::parse_from_rfc3339(value)
        .map(|parsed| {
            parsed
                .with_timezone(&chrono::Local)
                .format("%H:%M:%S")
                .to_string()
        })
        .unwrap_or_else(|_| value.to_string())
}

fn render_functions(functions: &[ExposedFunction]) -> String {
    if functions.is_empty() {
        return String::new();
    }

    let mut html = String::from(
        r##"<div class="plugin-functions"><h4 data-i18n="plugins-functions-title">Exposed Functions</h4>"##,
    );

    for function in functions {
        let params_str = function
            .params
            .iter()
            .map(|param| {
                let requirement = if param.required {
                    "required"
                } else {
                    "optional"
                };
                format!(
                    "{}:{} ({})",
                    html_escape(&param.name),
                    html_escape(&param.param_type),
                    requirement
                )
            })
            .collect::<Vec<_>>()
            .join(", ");

        html.push_str(r##"<div class="func-item">"##);
        html.push_str(&format!(
            r##"<span class="func-name">{name}</span>"##,
            name = html_escape(&function.name),
        ));
        html.push_str(&format!(
            r##"<span class="func-desc">{desc}</span>"##,
            desc = html_escape(&function.description),
        ));
        if !params_str.is_empty() {
            html.push_str(&format!(
                r##"<span class="func-params">({params})</span>"##,
                params = html_escape(&params_str),
            ));
        }
        html.push_str("</div>");
    }

    html.push_str("</div>");
    html
}

fn signing_banner() -> String {
    String::from(concat!(
        r##"<div class="alert alert-warning plugin-signing-missing" role="alert">"##,
        r##"<strong data-i18n="plugins-signing-missing-title">Plugin signing is not configured</strong>"##,
        r##"<p data-i18n="plugins-signing-missing-desc">Uploads and enable/disable changes stay blocked until the server has a signing key. Generate one locally and set it before starting botserver:</p>"##,
        r##"<code>./scripts/gen-plugin-signing-key.sh</code>"##,
        r##"<code>export GB_PLUGIN_SIGNING_KEY=$(cat /tmp/gb-plugin-signing-key)</code>"##,
        r##"<p data-i18n="plugins-signing-missing-note">Keep the key in the environment or a secrets store. Never commit it.</p>"##,
        r##"</div>"##,
    ))
}

/// Full replacement for the list region when an upload arrives while the
/// server has no signing key: show the reason and the setup steps, not only a
/// one-line error (#3383).
pub(super) fn signing_missing_panel(message: &str) -> String {
    format!(
        r##"<div id="plugin-list" data-plugin-upload="denied" data-signing="missing"><div class="alert alert-error" role="alert">{message}</div>{banner}</div>"##,
        message = html_escape(message),
        banner = signing_banner(),
    )
}

fn render_audit(limit: usize) -> String {
    let entries = audit::recent(limit);
    if entries.is_empty() {
        return String::new();
    }
    let mut rows = String::new();
    for entry in &entries {
        rows.push_str(&audit_row(entry));
    }
    format!(
        concat!(
            r##"<details class="plugin-audit">"##,
            r##"<summary data-i18n="plugins-audit-title">Recent operations</summary>"##,
            r##"<ul class="audit-list">{rows}</ul>"##,
            r##"</details>"##,
        ),
        rows = rows
    )
}

fn audit_row(entry: &AuditEntry) -> String {
    format!(
        r##"<li><time datetime="{at}">{short}</time> <strong>{action}</strong> <span>{plugin}</span> <span class="audit-detail">{detail}</span></li>"##,
        at = html_escape(&entry.at),
        short = html_escape(&short_time(&entry.at)),
        action = html_escape(&entry.action),
        plugin = html_escape(&entry.plugin),
        detail = html_escape(&entry.detail),
    )
}

/// Out-of-band status region update attached to a toggle/remove response.
pub(super) fn oob_status(key: &str, level: &str, fallback: &str) -> String {
    format!(
        r##"<div id="plugins-status" class="plugins-status" role="status" aria-live="polite" hx-swap-oob="innerHTML"><div class="alert alert-{level}"><span data-i18n="{key}">{fallback}</span></div></div>"##
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plugin_manifest::{AuthType, ExposedFunction, FunctionParam};
    use std::collections::HashMap;
    use uuid::Uuid;

    fn entry(enabled: bool) -> PluginStateEntry {
        PluginStateEntry {
            manifest: PluginManifest {
                id: Uuid::nil(),
                name: "sample".to_string(),
                version: "1.0.0".to_string(),
                description: "sample".to_string(),
                base_url: "https://api.example.com".to_string(),
                permissions: vec!["plugin:call".to_string()],
                auth_type: AuthType::None,
                auth_vault_path: None,
                functions: vec![ExposedFunction {
                    name: "ping".to_string(),
                    description: "ping the service".to_string(),
                    params: vec![FunctionParam {
                        name: "text".to_string(),
                        param_type: "string".to_string(),
                        description: "payload".to_string(),
                        required: false,
                    }],
                    return_type: "string".to_string(),
                }],
                enabled,
                signature: None,
            },
            source_bucket: "bot".to_string(),
            last_loaded: "2026-01-01T00:00:00Z".to_string(),
        }
    }

    #[test]
    fn list_marks_signing_and_upload_outcome() {
        let usage = HashMap::new();
        let registered = HashSet::new();
        let plugins = vec![entry(false)];
        let missing = render_list(
            &plugins,
            &ListContext {
                signing_configured: false,
                usage: &usage,
                registered: &registered,
            },
            None,
        );
        assert!(missing.contains(r#"data-signing="missing""#));
        assert!(!missing.contains("data-plugin-upload"));

        let installed = render_list(
            &plugins,
            &ListContext {
                signing_configured: true,
                usage: &usage,
                registered: &registered,
            },
            Some("installed"),
        );
        assert!(installed.contains(r#"data-plugin-upload="installed""#));
        assert!(installed.contains(r#"data-signing="configured""#));
    }

    #[test]
    fn card_exposes_verifiable_capabilities() {
        let usage = HashMap::new();
        let mut registered = HashSet::new();
        registered.insert("sample".to_string());
        let html = render_list(
            &[entry(false)],
            &ListContext {
                signing_configured: true,
                usage: &usage,
                registered: &registered,
            },
            None,
        );
        assert!(html.contains(r#"data-plugin-installed="signed""#));
        assert!(html.contains(r#"data-plugin-runtime="registered""#));
        assert!(html.contains(r#"data-plugin-status="disabled""#));
        assert!(html.contains(r#"data-plugin-functions="ping""#));
        assert!(html.contains(r#"data-plugin-permissions="plugin:call""#));
    }

    #[test]
    fn signing_missing_panel_is_marked_denied() {
        let panel = signing_missing_panel("blocked");
        assert!(panel.contains(r#"data-plugin-upload="denied""#));
        assert!(panel.contains(r#"data-signing="missing""#));
        assert!(panel.contains("Plugin signing is not configured"));
    }
}
