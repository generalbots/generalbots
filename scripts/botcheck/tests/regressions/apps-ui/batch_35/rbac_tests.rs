use crate::apps_ui::batch_35::folder_root::rbac_policy::{
    revalidate_registry_access, registry_ids_from_source, signed_out, user_session, AccessPolicy,
    CatalogApp, CatalogCommand, GrantOptions, Manager, Policy, RevalidateState, RouteRule, Storage,
    WindowRecord, DISPOSITIONS, OPERATIONS, VERSION,
};

fn route(public: bool, roles: &[&str]) -> RouteRule {
    RouteRule {
        public,
        roles: roles.iter().map(|role| (*role).to_string()).collect(),
        permission: String::new(),
        pattern: "/api/docs/export/**".to_string(),
    }
}

fn catalog_with(rule: Option<RouteRule>, admin_only: bool) -> Vec<CatalogApp> {
    vec![CatalogApp {
        id: "docs".to_string(),
        commands: vec![CatalogCommand {
            name: "docs.export".to_string(),
            admin_only,
            access_policy: AccessPolicy {
                binding: Some("rest".to_string()),
                default_route_rule: rule,
            },
        }],
    }]
}

fn catalog_without_binding() -> Vec<CatalogApp> {
    vec![CatalogApp {
        id: "docs".to_string(),
        commands: vec![CatalogCommand {
            name: "docs.export".to_string(),
            admin_only: false,
            access_policy: AccessPolicy {
                binding: Some("no_static_rest_binding".to_string()),
                default_route_rule: None,
            },
        }],
    }]
}

fn role_opts(role: &str) -> GrantOptions {
    GrantOptions { session: Some(user_session(role)), ..GrantOptions::default() }
}

fn signed_out_opts() -> GrantOptions {
    GrantOptions { session: Some(signed_out()), ..GrantOptions::default() }
}

#[test]
fn policy_version_and_registry_coverage_are_explicit() {
    let policy = Policy::load();
    let mapping = policy.mapping();
    let ids = registry_ids_from_source();
    assert_eq!(ids.len(), 71, "static registry has 71 ids");
    assert_eq!(VERSION, 1);
    assert_eq!(mapping.version, 1);
    assert_eq!(mapping.apps.len(), ids.len());
    for id in &ids {
        assert!(mapping.apps.contains_key(id), "registry id is mapped: {id}");
    }
    let mut declared = policy.registry_ids.clone();
    declared.sort();
    let mut sorted = ids;
    sorted.sort();
    assert_eq!(declared, sorted, "policy registry list equals shipped registry");
}

#[test]
fn every_capability_verb_and_api_command_is_mapped_with_reason() {
    let policy = Policy::load();
    let mapping = policy.mapping();
    assert!(mapping.unknown.is_empty(), "no unmapped operations: {:?}", mapping.unknown);
    let known = ["public", "authenticated", "role", "inherited", "inapplicable"];
    for (raw_app, ops, api) in policy.capability_entries() {
        let app = policy.canonical_app(&raw_app);
        for verb in ops {
            let name = format!("{app}.{verb}");
            let Some(entry) = mapping.commands.get(&name) else {
                assert!(false, "capability command mapped: {name}");
                return;
            };
            assert!(known.contains(&entry.disposition.as_str()), "known disposition: {name}");
            assert!(!entry.reason.is_empty(), "reason present: {name}");
        }
        for name in api {
            let Some(entry) = mapping.commands.get(&name) else {
                assert!(false, "api command mapped: {name}");
                return;
            };
            assert!(!entry.reason.is_empty(), "reason present: {name}");
        }
    }
}

#[test]
fn each_app_exposes_eight_grant_operations_with_reasoned_verdict() {
    let policy = Policy::load();
    let mapping = policy.mapping();
    for (id, app) in &mapping.apps {
        assert!(DISPOSITIONS.contains(&app.disposition.as_str()), "known app disposition: {id}");
        assert!(!app.reason.is_empty(), "app reason present: {id}");
        if app.disposition == "role" {
            assert!(!app.roles.is_empty(), "role app names its roles: {id}");
        }
        assert_eq!(app.operations.len(), 8, "eight operations: {id}");
        for operation in OPERATIONS {
            let Some(rule) = app.operations.get(*operation) else {
                assert!(false, "operation present: {id}.{operation}");
                return;
            };
            assert!(!rule.reason.is_empty(), "operation reason: {id}.{operation}");
            assert!(DISPOSITIONS.contains(&rule.disposition.as_str()), "known operation disposition: {id}.{operation}");
        }
    }
}

#[test]
fn admin_only_apps_and_signed_out_gate_differentiate_users() {
    let policy = Policy::load();
    let member = role_opts("user");
    let admin = role_opts("admin");
    assert_eq!(policy.reason("events", &admin).as_deref(), Some(""));
    assert_eq!(policy.reason("events", &member).as_deref(), Some("admin"));
    assert_eq!(policy.reason("plugins", &member).as_deref(), Some("admin"));
    assert_eq!(policy.reason("monitoring", &member).as_deref(), Some("admin"));
    let out = signed_out_opts();
    assert_eq!(policy.reason("about", &out).as_deref(), Some(""));
    assert_eq!(policy.reason("drive", &out).as_deref(), Some("login"));
    assert_eq!(policy.reason("drive", &member).as_deref(), Some(""));
    assert_eq!(policy.reason("store", &member).as_deref(), Some(""));
    assert_eq!(policy.reason("clock", &member).as_deref(), Some(""));
    assert_eq!(policy.reason("settings", &member).as_deref(), Some(""));
}

#[test]
fn host_only_surfaces_inherit_their_parent_grant() {
    let policy = Policy::load();
    let member = role_opts("user");
    let mapping = policy.mapping();
    let Some(minutes) = mapping.apps.get("minutes") else {
        assert!(false, "minutes mapped");
        return;
    };
    assert_eq!(minutes.parent.as_deref(), Some("meet"));
    assert_eq!(minutes.disposition, "inherited");
    assert_eq!(policy.reason("minutes", &member), policy.reason("meet", &member));
    let Some(preview) = mapping.apps.get("preview") else {
        assert!(false, "preview mapped");
        return;
    };
    assert_eq!(preview.parent.as_deref(), Some("caller"));
    let mut out_terminal = signed_out_opts();
    out_terminal.caller_id = Some("terminal".to_string());
    assert_eq!(policy.reason("preview", &out_terminal).as_deref(), Some("login"));
    let mut user_terminal = role_opts("user");
    user_terminal.caller_id = Some("terminal".to_string());
    assert_eq!(policy.reason("preview", &user_terminal).as_deref(), Some(""));
    let inherited = policy.command_grant("minutes.read", &member);
    assert_eq!(inherited.inherited_from.as_deref(), Some("meet"));
    assert!(inherited.allowed && inherited.roles.is_empty());
}

#[test]
fn server_catalog_rules_win_over_the_local_fallback() {
    let policy = Policy::load();
    let role_rule = route(false, &["Admin"]);
    let mut member = role_opts("user");
    member.catalog = Some(catalog_with(Some(role_rule.clone()), false));
    let denied = policy.command_grant("docs.export", &member);
    assert!(!denied.allowed && denied.disposition == "role");
    assert_eq!(denied.source, "server_catalog");
    assert_eq!(denied.name, "docs.export");
    assert_eq!(denied.app, "docs");
    assert_eq!(denied.operation.as_deref(), Some("export"));
    assert!(denied.roles.iter().any(|role| role.as_str() == "admin"));
    let Some(catalog) = member.catalog.as_ref() else {
        assert!(false, "catalog fixture");
        return;
    };
    let app = &catalog[0];
    assert_eq!(app.id.as_str(), "docs");
    let command = &app.commands[0];
    let Some(rule) = command.access_policy.default_route_rule.as_ref() else {
        assert!(false, "route rule");
        return;
    };
    assert_eq!(rule.pattern.as_str(), "/api/docs/export/**");
    assert_eq!(rule.permission.as_str(), "");
    let mut admin = role_opts("admin");
    admin.catalog = Some(catalog_with(Some(role_rule.clone()), false));
    assert!(policy.command_grant("docs.export", &admin).allowed);
    let mut public = signed_out_opts();
    public.catalog = Some(catalog_with(Some(route(true, &[])), false));
    assert!(policy.command_grant("docs.export", &public).allowed);
    let mut context_member = role_opts("user");
    context_member.catalog = Some(catalog_without_binding());
    let context_rule = policy.command_grant("docs.export", &context_member);
    assert_eq!(context_rule.disposition, "context_required");
    assert!(!context_rule.applicable && !context_rule.allowed);
    let mut admin_only = role_opts("user");
    admin_only.catalog = Some(catalog_with(Some(role_rule.clone()), true));
    let admin_only_grant = policy.command_grant("docs.export", &admin_only);
    assert!(!admin_only_grant.allowed);
    assert_eq!(admin_only_grant.reason, "catalog-admin-only-command");
    let mut super_member = role_opts("user");
    super_member.catalog = Some(catalog_with(Some(route(false, &["SuperAdmin"])), false));
    assert_eq!(policy.command_grant("docs.export", &super_member).disposition, "role");
}

#[test]
fn read_and_write_grants_follow_server_route_roles() {
    let policy = Policy::load();
    let member = role_opts("user");
    let admin = role_opts("admin");
    assert!(policy.operation_grant("billing", "read", &member).allowed);
    let edit = policy.operation_grant("billing", "edit", &member);
    assert!(!edit.allowed && edit.disposition == "role");
    assert!(policy.operation_grant("billing", "edit", &admin).allowed);
    assert_eq!(policy.operation_grant("products", "delete", &member).disposition, "role");
    assert_eq!(policy.operation_grant("people", "add", &member).disposition, "role");
    assert_eq!(policy.operation_grant("kyc", "edit", &member).disposition, "role");
    assert_eq!(policy.operation_grant("analytics", "read", &member).disposition, "role");
    assert!(policy.operation_grant("analytics", "read", &admin).allowed);
    assert_eq!(policy.operation_grant("monitoring", "read", &member).disposition, "role");
    assert!(policy.operation_grant("docs", "read", &member).allowed);
}

#[test]
fn share_bulk_export_and_ai_are_supported_or_inapplicable() {
    let policy = Policy::load();
    let member = role_opts("user");
    assert!(policy.operation_grant("docs", "share", &member).allowed);
    assert!(policy.operation_grant("xrm", "bulk", &member).allowed);
    let bulk = policy.operation_grant("billing", "bulk", &member);
    assert!(!bulk.applicable && bulk.reason == "app-declares-no-bulk-action");
    assert!(policy.operation_grant("docs", "export", &member).allowed);
    assert!(policy.operation_grant("video", "ai", &member).allowed);
    assert!(policy.operation_grant("docs", "ai", &member).allowed);
    let no_ai = policy.operation_grant("billing", "ai", &member);
    assert!(!no_ai.applicable && no_ai.reason == "app-declares-no-ai-action");
}

#[test]
fn unknown_commands_fail_closed_and_are_reported() {
    let policy = Policy::load();
    let admin = role_opts("admin");
    let grant = policy.command_grant("mystery.newop", &admin);
    assert!(!grant.allowed && !grant.applicable);
    assert_eq!(grant.reason, "unmapped-command");
    assert_eq!(grant.source, "unmapped");
    let mapping = policy.mapping();
    for (name, rule) in &mapping.commands {
        assert!(!rule.reason.is_empty(), "mapped command has reason: {name}");
    }
}

fn seeded_manager() -> Manager {
    Manager {
        open_windows: vec![
            WindowRecord { id: "events".to_string(), app_id: Some("events".to_string()), access_placeholder: false },
            WindowRecord { id: "docs".to_string(), app_id: Some("docs".to_string()), access_placeholder: false },
        ],
        closed: Vec::new(),
    }
}

#[test]
fn demotion_closes_only_stale_windows_prunes_pins_and_announces_once() {
    let policy = Policy::load();
    let mut manager = seeded_manager();
    let mut storage = Storage::new();
    storage.set("gb-pinned-launcher", r#"[{"kind":"app","appId":"events"},{"kind":"app","appId":"docs"}]"#);
    let mut state = RevalidateState::default();
    revalidate_registry_access(&policy, &mut manager, Some(user_session("admin")), &mut state, &mut storage);
    assert!(manager.closed.is_empty(), "admin keeps both windows");
    revalidate_registry_access(&policy, &mut manager, Some(user_session("user")), &mut state, &mut storage);
    assert_eq!(manager.closed, vec!["events".to_string()]);
    assert_eq!(manager.open_windows.len(), 1);
    assert_eq!(manager.open_windows[0].id, "docs");
    let raw = storage.get("gb-pinned-launcher").unwrap_or("[]");
    let parsed: serde_json::Value = serde_json::from_str(raw).unwrap_or(serde_json::Value::Null);
    let kept: Vec<&str> = parsed
        .as_array()
        .map(|items| items.iter().filter_map(|item| item.get("appId").and_then(|v| v.as_str())).collect())
        .unwrap_or_default();
    assert_eq!(kept, vec!["docs"]);
    assert_eq!(state.toasts.len(), 1);
    assert!(state.toasts[0].title.contains("Administrator only"));
    assert!(state.toasts[0].message.contains("administrator accounts only"));
    assert_eq!(state.toasts[0].kind, "info");
    revalidate_registry_access(&policy, &mut manager, Some(user_session("user")), &mut state, &mut storage);
    assert_eq!(state.toasts.len(), 1, "same demotion does not announce twice");
}

#[test]
fn fresh_sign_in_releases_signed_out_gate_without_closing_live_windows() {
    let policy = Policy::load();
    let mut manager = Manager {
        open_windows: vec![
            WindowRecord { id: "drive".to_string(), app_id: Some("drive".to_string()), access_placeholder: false },
            WindowRecord { id: "docs".to_string(), app_id: Some("docs".to_string()), access_placeholder: false },
        ],
        closed: Vec::new(),
    };
    let mut storage = Storage::new();
    let mut state = RevalidateState::default();
    revalidate_registry_access(&policy, &mut manager, None, &mut state, &mut storage);
    assert_eq!(manager.closed, vec!["drive".to_string()]);
    assert_eq!(state.toasts.len(), 1);
    assert_eq!(state.toasts[0].kind, "error");
    assert_eq!(policy.reason("drive", &GrantOptions::default()).as_deref(), Some("login"));
    revalidate_registry_access(&policy, &mut manager, Some(user_session("user")), &mut state, &mut storage);
    assert_eq!(policy.reason("drive", &role_opts("user")).as_deref(), Some(""));
    manager.open_windows.push(WindowRecord { id: "drive".to_string(), app_id: Some("drive".to_string()), access_placeholder: false });
    revalidate_registry_access(&policy, &mut manager, Some(user_session("user")), &mut state, &mut storage);
    assert_eq!(manager.closed.len(), 1, "restored drive window is not re-closed");
}

#[test]
fn source_contract_declares_version_rules_and_revalidation() {
    let source = crate::apps_ui::batch_35::folder_root::support::read("botui/ui/suite/js/app-permissions.js");
    assert!(source.contains("var VERSION = 1;"));
    assert!(source.contains("var REGISTRY_IDS = ["));
    assert!(source.contains("app-permissions") || source.contains("GBAppPermissions"));
    let session = crate::apps_ui::batch_35::folder_root::support::read("botui/ui/suite/js/app-permissions-session.js");
    assert!(session.contains("function revalidateRegistryAccess(wm, options)"));
    assert!(session.contains("gb-pinned-launcher"));
    assert!(session.contains("app-admin-only-title"));
}
