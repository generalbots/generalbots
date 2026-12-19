use super::*;
impl Policy {
    pub(crate) fn load() -> Self {
        let source = crate::apps_ui::batch_35::folder_root::support::read("botui/ui/suite/js/app-permissions.js");
        Self {
            registry_ids: parse_policy_registry_ids(&source),
            capabilities: parse_capabilities(),
        }
    }
    pub(crate) fn canonical_app(&self, id: &str) -> String {
        self.canonical(id)
    }
    pub(crate) fn capability_entries(&self) -> Vec<(String, Vec<String>, Vec<String>)> {
        self.capabilities
            .iter()
            .map(|(app, capability)| (app.clone(), capability.ops.clone(), capability.api.clone()))
            .collect()
    }
    fn canonical(&self, id: &str) -> String {
        ALIASES
            .iter()
            .find(|(alias, _)| *alias == id)
            .map_or_else(|| id.to_string(), |(_, target)| (*target).to_string())
    }
    fn app_rule(&self, id: &str) -> (String, Vec<String>, String, Option<String>) {
        if let Some(entry) = APP_RULES.iter().find(|entry| entry.0 == id) {
            let roles = if entry.3.is_empty() { Vec::new() } else { vec![entry.3.to_string()] };
            return (entry.1.to_string(), roles, entry.2.to_string(), entry.4.map(str::to_string));
        }
        ("authenticated".to_string(), Vec::new(), "authenticated-suite-surface".to_string(), None)
    }
    fn known_app(&self, id: &str) -> bool {
        self.registry_ids.iter().any(|known| known == id)
            || APP_RULES.iter().any(|(app, ..)| *app == id)
            || self.capabilities.contains_key(id)
    }
    fn classify_operation(&self, verb: &str) -> Option<String> {
        if verb.is_empty() {
            return None;
        }
        if matches!(verb, "finalize" | "error" | "ack" | "clear") {
            return Some("lifecycle".to_string());
        }
        if matches!(verb, "open" | "open_query" | "query") {
            return Some("read".to_string());
        }
        if matches!(verb, "download" | "export") {
            return Some("export".to_string());
        }
        if verb == "clear_rows" {
            return Some("delete".to_string());
        }
        if verb.starts_with("delete_") || verb.starts_with("clear_") || verb == "delete" {
            return Some("delete".to_string());
        }
        let add_prefixes = ["add_", "append_", "insert_", "create_", "upsert_"];
        if add_prefixes.iter().any(|prefix| verb.starts_with(*prefix))
            || matches!(verb, "set_sheet_props" | "set_rows" | "set_formula" | "set_table_rows")
        {
            return Some("add".to_string());
        }
        let edit_prefixes = [
            "update", "patch", "format", "rename", "reorder", "set_", "link", "group", "bring_to_front",
        ];
        if edit_prefixes.iter().any(|prefix| verb.starts_with(*prefix))
            || matches!(verb, "save" | "check")
        {
            return Some("edit".to_string());
        }
        None
    }
    fn operation_rule(&self, app_id: &str, operation: &str) -> Option<Rule> {
        let (disposition, roles, reason, parent) = self.app_rule(app_id);
        if disposition == "inherited" {
            return Some(Rule { disposition, roles: Vec::new(), reason, parent, source: None });
        }
        if operation == "read" {
            if READ_ROLE_APPS.contains(&app_id) {
                return Some(Rule {
                    disposition: "role".to_string(),
                    roles: vec!["admin".to_string(), "moderator".to_string()],
                    reason: "read-route-role".to_string(),
                    parent: None,
                    source: None,
                });
            }
            return Some(Rule { disposition, roles, reason, parent: None, source: None });
        }
        if matches!(operation, "add" | "edit" | "delete") {
            if disposition == "role" || WRITE_ROLE_APPS.contains(&app_id) {
                return Some(Rule {
                    disposition: "role".to_string(),
                    roles: vec!["admin".to_string()],
                    reason: "write-route-admin".to_string(),
                    parent: None,
                    source: None,
                });
            }
            return Some(Rule {
                disposition: "authenticated".to_string(),
                roles: Vec::new(),
                reason: "write-route-authenticated".to_string(),
                parent: None,
                source: None,
            });
        }
        if operation == "share" {
            return Some(if SHARE_APPS.contains(&app_id) {
                Rule { disposition: "authenticated".to_string(), roles: Vec::new(), reason: "shared-collab-surface".to_string(), parent: None, source: None }
            } else {
                Rule { disposition: "inapplicable".to_string(), roles: Vec::new(), reason: "app-declares-no-share-action".to_string(), parent: None, source: None }
            });
        }
        if operation == "bulk" {
            return Some(if BULK_APPS.contains(&app_id) {
                Rule { disposition: "authenticated".to_string(), roles: Vec::new(), reason: "shared-bulk-selection-surface".to_string(), parent: None, source: None }
            } else {
                Rule { disposition: "inapplicable".to_string(), roles: Vec::new(), reason: "app-declares-no-bulk-action".to_string(), parent: None, source: None }
            });
        }
        if operation == "export" {
            return Some(if EXPORT_APPS.contains(&app_id) {
                Rule {
                    disposition: if disposition == "role" { "role".to_string() } else { "authenticated".to_string() },
                    roles,
                    reason: "read-only-export-surface".to_string(),
                    parent: None,
                    source: None,
                }
            } else {
                Rule { disposition: "inapplicable".to_string(), roles: Vec::new(), reason: "app-declares-no-export-action".to_string(), parent: None, source: None }
            });
        }
        if operation == "ai" {
            return Some(if AI_APPS.contains(&app_id) {
                Rule { disposition: "authenticated".to_string(), roles: Vec::new(), reason: "ai-assisted-surface".to_string(), parent: None, source: None }
            } else {
                Rule { disposition: "inapplicable".to_string(), roles: Vec::new(), reason: "app-declares-no-ai-action".to_string(), parent: None, source: None }
            });
        }
        None
    }
    fn app_policy(&self, id: &str) -> Option<AppPolicy> {
        let resolved = self.canonical(id);
        if !self.known_app(&resolved) {
            return None;
        }
        let (disposition, roles, reason, parent) = self.app_rule(&resolved);
        Some(AppPolicy {
            id: resolved,
            disposition,
            roles,
            reason,
            parent,
            operations: BTreeMap::new(),
        })
    }
    pub(crate) fn mapping(&self) -> Mapping {
        let mut apps = BTreeMap::new();
        for id in &self.registry_ids {
            let Some(mut policy) = self.app_policy(id) else { continue; };
            for operation in OPERATIONS {
                if let Some(rule) = self.operation_rule(&policy.id, operation) {
                    policy.operations.insert((*operation).to_string(), Rule {
                        disposition: rule.disposition,
                        roles: rule.roles,
                        reason: rule.reason,
                        parent: rule.parent,
                        source: None,
                    });
                }
            }
            apps.insert(policy.id.clone(), policy);
        }
        let mut commands = BTreeMap::new();
        let mut unknown = Vec::new();
        for (raw_app, capability) in &self.capabilities {
            let app_id = self.canonical(raw_app);
            let mut names = Vec::new();
            for verb in &capability.ops {
                names.push(format!("{app_id}.{verb}"));
            }
            names.extend(capability.api.iter().cloned());
            for name in names {
                if commands.contains_key(&name) {
                    continue;
                }
                let operation = self.command_operation(&name);
                if operation.as_deref().map_or(true, |op| op == "lifecycle") {
                    let lifecycle = operation.as_deref() == Some("lifecycle");
                    commands.insert(name.clone(), Rule {
                        disposition: "inapplicable".to_string(),
                        roles: Vec::new(),
                        reason: if lifecycle { "lifecycle-notification-no-grant".to_string() } else { "unmapped-capability-operation".to_string() },
                        parent: None,
                        source: None,
                    });
                    if operation.is_none() {
                        unknown.push(name);
                    }
                    continue;
                }
                let rule = operation.and_then(|op| self.operation_rule(&app_id, &op));
                commands.insert(name, Rule {
                    disposition: rule.as_ref().map_or_else(|| "inapplicable".to_string(), |r| r.disposition.clone()),
                    roles: rule.as_ref().map_or_else(Vec::new, |r| r.roles.clone()),
                    reason: rule.as_ref().map_or_else(|| "unmapped-capability-operation".to_string(), |r| r.reason.clone()),
                    parent: rule.as_ref().and_then(|r| r.parent.clone()),
                    source: None,
                });
            }
        }
        Mapping { version: VERSION, apps, commands, unknown }
    }
    fn command_operation(&self, name: &str) -> Option<String> {
        let action = name.split('.').skip(1).collect::<Vec<_>>().join(".");
        if OPERATIONS.contains(&action.as_str()) {
            return Some(action);
        }
        self.classify_operation(&action)
    }
    fn signed_in(&self, opts: &GrantOptions) -> bool {
        opts.session.as_ref().is_some_and(|session| session.is_authenticated)
    }
    fn role_of(&self, opts: &GrantOptions) -> String {
        opts.session
            .as_ref()
            .map_or_else(String::new, |session| session.role.to_lowercase())
    }
    fn has_role(&self, roles: &[String], opts: &GrantOptions) -> bool {
        let mut role = self.role_of(opts);
        if role == "super_admin" || role == "superadmin" {
            role = "admin".to_string();
        }
        if roles.is_empty() {
            return true;
        }
        if roles.iter().any(|item| item == "admin") && role == "admin" {
            return true;
        }
        if roles.iter().any(|item| item == "moderator") && (role == "admin" || role == "moderator") {
            return true;
        }
        roles.iter().any(|item| *item == role)
    }
    pub(crate) fn reason(&self, id: &str, opts: &GrantOptions) -> Option<String> {
        let resolved = self.canonical(id);
        if !self.known_app(&resolved) {
            return None;
        }
        let (disposition, roles, _, parent) = self.app_rule(&resolved);
        if disposition == "public" {
            return Some(String::new());
        }
        if disposition == "inherited" {
            let parent_id = parent.map(|value| {
                if value == "caller" {
                    opts.caller_id.clone().unwrap_or_default()
                } else {
                    value
                }
            });
            if let Some(parent_id) = parent_id.filter(|value| !value.is_empty()) {
                return self.reason(&parent_id, opts);
            }
            return Some(if self.signed_in(opts) || opts.local_owner { String::new() } else { "login".to_string() });
        }
        if opts.local_owner {
            return Some(String::new());
        }
        if disposition == "role" && !self.has_role(&roles, opts) {
            return Some("admin".to_string());
        }
        if !self.signed_in(opts) && SIGNED_OUT_GATE.contains(&resolved.as_str()) {
            return Some("login".to_string());
        }
        Some(String::new())
    }
    fn catalog_command<'a>(&self, name: &str, opts: &'a GrantOptions) -> Option<&'a CatalogCommand> {
        let catalog = opts.catalog.as_ref()?;
        catalog
            .iter()
            .flat_map(|app| app.commands.iter())
            .find(|command| command.name == name)
    }
    fn server_rule(&self, name: &str, opts: &GrantOptions) -> Option<Rule> {
        let command = self.catalog_command(name, opts)?;
        if command.admin_only {
            return Some(Rule {
                disposition: "role".to_string(),
                roles: vec!["admin".to_string()],
                reason: "catalog-admin-only-command".to_string(),
                parent: None,
                source: Some("server_catalog".to_string()),
            });
        }
        let policy = &command.access_policy;
        if policy.binding.as_deref() == Some("no_static_rest_binding") {
            return Some(Rule {
                disposition: "context_required".to_string(),
                roles: Vec::new(),
                reason: "handler-enforces-no-static-route".to_string(),
                parent: None,
                source: Some("server_catalog".to_string()),
            });
        }
        let route = policy.default_route_rule.as_ref()?;
        let mut roles: Vec<String> = route
            .roles
            .iter()
            .map(|role| {
                let lower = role.to_lowercase();
                if lower == "superadmin" || lower == "super_admin" { "admin".to_string() } else { lower }
            })
            .filter(|role| role == "admin" || role == "moderator")
            .collect();
        roles.sort();
        roles.dedup();
        let (disposition, reason) = if route.public {
            ("public", "catalog-public-route")
        } else if !roles.is_empty() {
            ("role", "catalog-role-route")
        } else {
            ("authenticated", "catalog-authenticated-route")
        };
        Some(Rule {
            disposition: disposition.to_string(),
            roles,
            reason: reason.to_string(),
            parent: None,
            source: Some("server_catalog".to_string()),
        })
    }
    fn grant_from(&self, name: &str, app_id: &str, operation: Option<&str>, rule: &Rule, opts: &GrantOptions) -> Grant {
        let disposition = rule.disposition.clone();
        let applicable = disposition != "inapplicable" && disposition != "context_required";
        let allowed = if opts.local_owner {
            applicable
        } else if disposition == "public" {
            true
        } else if disposition == "authenticated" {
            self.signed_in(opts)
        } else if disposition == "role" {
            self.signed_in(opts) && self.has_role(&rule.roles, opts)
        } else {
            false
        };
        Grant {
            name: name.to_string(),
            app: app_id.to_string(),
            operation: operation.map(str::to_string),
            applicable,
            allowed,
            disposition,
            roles: rule.roles.clone(),
            reason: rule.reason.clone(),
            source: rule.source.clone().unwrap_or_else(|| "local_policy".to_string()),
            inherited_from: None,
        }
    }
    pub(crate) fn command_grant(&self, name: &str, opts: &GrantOptions) -> Grant {
        let raw_app = name.split('.').next().unwrap_or("");
        let app_id = self.canonical(raw_app);
        let operation = self.command_operation(name);
        if operation.as_deref() == Some("lifecycle") {
            return Grant {
                name: name.to_string(),
                app: app_id,
                operation,
                applicable: false,
                allowed: false,
                disposition: "inapplicable".to_string(),
                roles: Vec::new(),
                reason: "lifecycle-notification-no-grant".to_string(),
                source: "local_policy".to_string(),
                inherited_from: None,
            };
        }
        let local = operation.as_deref().and_then(|op| self.operation_rule(&app_id, op));
        let effective = self.server_rule(name, opts).or(local);
        let Some(effective) = effective else {
            return Grant {
                name: name.to_string(),
                app: app_id,
                operation: operation.clone(),
                applicable: false,
                allowed: false,
                disposition: "inapplicable".to_string(),
                roles: Vec::new(),
                reason: "unmapped-command".to_string(),
                source: "unmapped".to_string(),
                inherited_from: None,
            };
        };
        if effective.disposition == "inherited" {
            let parent = if effective.parent.as_deref() == Some("caller") {
                opts.caller_id.clone()
            } else {
                effective.parent.clone()
            };
            if let Some(parent) = parent.filter(|value| !value.is_empty()) {
                let operation_name = operation.clone().unwrap_or_default();
                let inherited = self.command_grant(&format!("{parent}.{operation_name}"), opts);
                return Grant {
                    name: name.to_string(),
                    app: app_id,
                    operation,
                    applicable: inherited.applicable,
                    allowed: inherited.allowed,
                    disposition: inherited.disposition,
                    roles: inherited.roles,
                    reason: format!("inherited-from-{parent}"),
                    source: inherited.source,
                    inherited_from: Some(parent),
                };
            }
            let fallback = if self.signed_in(opts) || opts.local_owner {
                Rule {
                    disposition: "authenticated".to_string(),
                    roles: Vec::new(),
                    reason: "inherited-caller-signed-in".to_string(),
                    parent: None,
                    source: None,
                }
            } else {
                Rule {
                    disposition: "role".to_string(),
                    roles: vec!["admin".to_string()],
                    reason: "inherited-caller-not-signed-in".to_string(),
                    parent: None,
                    source: None,
                }
            };
            return self.grant_from(name, &app_id, operation.as_deref(), &fallback, opts);
        }
        self.grant_from(name, &app_id, operation.as_deref(), &effective, opts)
    }
    pub(crate) fn operation_grant(&self, app_id: &str, operation: &str, opts: &GrantOptions) -> Grant {
        let resolved = self.canonical(app_id);
        self.command_grant(&format!("{resolved}.{operation}"), opts)
    }
}
