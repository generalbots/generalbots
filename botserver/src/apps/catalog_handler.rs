use super::*;
use crate::security::rbac_middleware::{build_default_route_permissions, RoutePermission};

static DEFAULT_ROUTE_RULES: OnceLock<Vec<RoutePermission>> = OnceLock::new();
type RouteRegistrationIndex = HashMap<(&'static str, &'static str), &'static str>;
static ROUTE_REGISTRATIONS: OnceLock<RouteRegistrationIndex> = OnceLock::new();

/// Catalog metadata describes the default middleware contract. Runtime grants,
/// product overrides and object checks remain with the server.
fn route_policy(method: &str, path: &str) -> serde_json::Value {
    let rules = DEFAULT_ROUTE_RULES.get_or_init(build_default_route_permissions);
    let rule = rules.iter().find(|rule| {
        (rule.method == "*" || rule.method.eq_ignore_ascii_case(method))
            && rule.matches_path(path)
    });
    let registrations = ROUTE_REGISTRATIONS.get_or_init(|| {
        crate::core::bot::endpoint_inventory::all_routes()
            .map(|route| ((route.method, route.path), route.summary))
            .collect()
    });
    json!({
        "binding": "rest",
        "method": method,
        "path": path,
        "registration": registrations.get(&(method, path)),
        "default_route_rule": rule.map(|rule| json!({
            "pattern": rule.path_pattern,
            "permission": rule.required_permission,
            "roles": rule.required_roles,
            "public": rule.allow_anonymous,
        })),
    })
}

pub async fn catalog_handler(headers: axum::http::HeaderMap) -> Json<serde_json::Value> {
    let bearer = headers
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .map(|s| s.to_string());
    let apps = registry::all_apps();

    // #1811 — `.product` still decides what a deployment enables (`apps`) and
    // withholds (`hidden_apps`). #2097 moved the always/preview launcher split
    // into the registry: every entry declares `launcher_visibility`, so the
    // `preview_apps` list is no longer needed to classify an app (it stays in
    // the product file and `/api/product` for compatibility).
    let (enabled, mut hidden): (
        std::collections::HashSet<String>,
        std::collections::HashSet<String>,
    ) = botcore::product::PRODUCT_CONFIG
        .read()
        .map(|c| {
            let hidden: std::collections::HashSet<String> =
                c.get_hidden_apps().into_iter().collect();
            let enabled = normalize_email_app_alias(c.get_enabled_apps().into_iter().collect())
                .into_iter()
                .filter(|id| !hidden.contains(id))
                .collect();
            (enabled, hidden)
        })
        .unwrap_or(Default::default());

    // #2450 — the General Bots OS image ships no console, so an app that runs
    // host commands is not a "preview" nice-to-have: it is refused, exactly
    // like a `hidden_apps` entry. Listing it in the product file is not enough
    // because the terminal is reachable through Preview mode there. A new
    // host-executing app must be added to this list.
    const HOST_EXECUTING_APPS: &[&str] = &["terminal"];
    let os_edition = botcore::product::PRODUCT_CONFIG
        .read()
        .map(|config| config.edition.as_deref() == Some("os"))
        .unwrap_or(false);
    if os_edition {
        for app in HOST_EXECUTING_APPS {
            hidden.insert((*app).to_string());
        }
    }

    // #2479 — an image provisions a fixed component set, so an app whose
    // service is absent must not be advertised: its pane cannot ever fill and
    // the appliance has no terminal to explain that. Other deployments keep the
    // app and only publish the requirement, because a component is installed on
    // demand there.
    let provisioned: Option<std::collections::HashSet<&str>> = if os_edition {
        Some(
            crate::main_module::wizard_provision::planned_component_ids()
                .into_iter()
                .collect(),
        )
    } else {
        None
    };

    let derived: Vec<crate::core::bot::commands_derived::DerivedCommand> =
        crate::core::bot::commands_derived::derived_commands();

    // #1386c — Vibe-first launcher: the catalog carries EVERY app, each one
    // flagged with `launcher_default`. The launcher surfaces (start menu,
    // sidebar apps rail) show only the flagged ones (Vibe, plus the dynamic
    // bot/published-app tiles) because every other native surface is a
    // toolwindow pane of the Vibe workbench instead of a desktop app — but
    // they must stay in the catalog, since the workbench opens them
    // programmatically (`Vibe → Chat/Terminal/Browser/Database`) and the
    // command palette and agent-control resolve them by id. Dynamic tiles
    // follow below unchanged.
    let items: Vec<serde_json::Value> = apps
        .iter()
        .map(|a| {
            let id = a.id.as_str();
            // #1811 — compiled answers "does this binary ship the app?" and is
            // independent of the product profile. #2097 — the launcher split
            // now comes from the registry flag, not from `.product`: an
            // always-visible app is enabled even when `apps=` forgets it, and
            // every other registry app is preview-only.
            let core = CORE_APPS.contains(&id);
            let compiled = core || is_app_compiled(id);
            let available = registry::is_available(a.requires, provisioned.as_ref());
            // #3541 — one launch verdict for the launcher and the App Store:
            // whether a window can actually load this app, and the first reason
            // it cannot (a missing build, a missing component or no route).
            let open_blocker = registry::launch_blocker(compiled, available, &a.url);
            let is_hidden = hidden.contains(id) || !available;
            let always = a.is_always_visible();
            // #3377/#3378/#3436 — internal and admin entries stay enabled (a
            // deep link must open them) but are never pinned by a launcher;
            // the admin gate itself is enforced client-side per account.
            let is_internal_or_admin = !a.is_discoverable();
            let is_enabled = !is_hidden && (core || always || enabled.contains(id));
            let is_preview =
                !core && !is_hidden && !is_enabled && !is_internal_or_admin;
            // Merge curated commands with the harvested on-the-fly surface.
            let app_derived: Vec<serde_json::Value> = derived
                .iter()
                .filter(|c| c.name.starts_with(&format!("{id}.")))
                .take(40)
                .map(|c| {
                    json!({
                        "name": c.name,
                        "method": c.method,
                        "path": c.path,
                        "summary": c.summary,
                        "derived": true,
                        "admin_only": commands::admin_only_verb_binding(c.method, &c.path),
                        "access_policy": route_policy(c.method, &c.path),
                    })
                })
                .collect();
            let mut commands: Vec<serde_json::Value> = commands::commands_for_app(id)
                .iter()
                .map(|c| {
                    // #3785 — a template alone is not a palette action: write
                    // verbs also carry one for after execution. Only reviewed
                    // open/list rows expose it so Enter opens the app with the
                    // chosen record instead of drafting a Chat prompt.
                    let navigation = commands::palette_navigation(c.name);
                    json!({
                        "name": c.name,
                        "label": c.label,
                        "summary": c.summary,
                        "derived": false,
                        "admin_only": c.admin_only,
                        "access_policy": commands::verb_endpoint(c.name)
                            .map(|binding| route_policy(binding.method, binding.path))
                            .unwrap_or_else(|| json!({"binding": "no_static_rest_binding"})),
                        "navigation": navigation,
                        "deep_link": if navigation { c.deep_link } else { None },
                    })
                })
                .collect();
            commands.extend(app_derived);
            json!({
                "id": a.id,
                "title": a.title,
                "category": a.category,
                "color": a.color,
                "url": a.url,
                "description": a.description,
                "keywords": a.keywords,
                "icon": a.icon,
                "kind": a.kind,
                "widget": a.widget,
                // #2097 — the launcher split, straight from the registry.
                "launcher_visibility": a.launcher_visibility,
                // #3555 — one discoverability verdict for the launcher,
                // search, restored sessions and the App Store. Internal and
                // admin-only entries keep their route (deep links must still
                // open them) but are not advertised as applications.
                "discoverable": a.is_discoverable(),
                // Core surfaces stay pinned so about/admin/settings are
                // reachable even though they are not in `apps=`. An app the
                // registry marks always visible (or the product lists under
                // `apps=`) is a standalone app the owner wants reachable by
                // hand, so it is launcher-visible too: the start menu and the
                // sidebar rail hide `launcher_default: false` entries.
                // Preview-only apps keep the registry default (hidden) until
                // Preview mode turns them on.
                "launcher_default": !is_internal_or_admin
                    && (core || always || enabled.contains(id) || a.launcher_default),
                "enabled": is_enabled,
                "preview": is_preview,
                "hidden": is_hidden,
                "compiled": compiled,
                // #2479 — what the app needs, and why it is withheld here.
                "requires": a.requires,
                "available": available,
                "unavailable_reason": a
                    .requires
                    .filter(|_| !available)
                    .map(registry::unavailable_reason),
                // #3541 — previewing an app must say whether opening it will
                // work, not only whether it is installable. `open_blocker` is
                // machine-readable so the UI translates it.
                "openable": open_blocker.is_none(),
                "open_blocker": open_blocker.map(registry::OpenBlocker::code),
                "commands": commands,
                "deep_link_params": commands::deep_link_params_for_app(id),
            })
        })
        .collect();

    let _derived_count = derived.len();
    // #1289/#1291 — append user bots after the static registry so they always
    // surface in the launcher (frontend merges by id; static wins nothing
    // since bot ids are namespaced `bot-`).
    let mut all_items = items;
    all_items.extend(bot_launcher_apps(bearer.as_deref()));
    all_items.extend(published_app_launcher_apps(bearer.as_deref()));
    Json(json!({
        "apps": all_items,
        "categories": registry::CATEGORIES
            .iter()
            .map(|(k, l)| json!({"id": k, "label": l}))
            .collect::<Vec<_>>(),
        "labels": registry::category_labels(),
        "surface": json!({
            "curated_commands": commands::all_commands().len(),
            "harvested_endpoints": _derived_count,
            "access_policy_version": 1,
        }),
    }))
}
