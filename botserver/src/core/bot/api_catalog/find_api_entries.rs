use super::*;

/// Catalogued-command + endpoint search, filtered by the current user's role.
pub(super) fn find_api_entries(state: &Arc<AppState>, user_id: Uuid, query: &str) -> Vec<Value> {
    let q = tokens_of(query);
    if q.is_empty() {
        return vec![find_hint("the query had no searchable words")];
    }
    let role = crate::security::user_role::resolve_user_role(&state.conn, user_id);
    let mut out: Vec<Value> = Vec::new();
    let mut scored_cmds: Vec<(i32, &AppCommand)> = commands_list()
        .iter()
        .filter_map(|cmd| {
            if !super::chat_executable::is_chat_executable(cmd.name) {
                return None;
            }
            // #3228 — the authoring command is described by its own table:
            // the catalogue row names two arguments, so answering with it hid
            // how the program reaches the command.
            #[cfg(feature = "goals")]
            if super::goals_automation::declares(cmd.name) {
                return None;
            }
            if cmd.admin_only && role != crate::security::user_role::ROLE_ADMIN {
                return None;
            }
            let hay = format!("{} {}", cmd.name.to_lowercase(), cmd.summary.to_lowercase());
            let score = score_tokens(&hay, &q);
            if score > 0 {
                Some((score, *cmd))
            } else {
                None
            }
        })
        .collect();
    scored_cmds.sort_by_key(|a| std::cmp::Reverse(a.0));
    for (_, cmd) in scored_cmds.into_iter().take(3) {
        out.push(json!({
            "kind": "command",
            "name": cmd.name,
            "summary": cmd.summary,
            "admin_only": cmd.admin_only,
            "params": cmd.params.iter().map(|(n, d)| json!({"name": n, "description": d})).collect::<Vec<_>>(),
        }));
    }
    // Harvested on-the-fly commands derived from the endpoint inventory. These
    // are proposed as `api.exec` candidates (method + path) for regular users.
    let derived = crate::core::bot::commands_derived::derived_commands();
    let mut scored_dc: Vec<(i32, &crate::core::bot::commands_derived::DerivedCommand)> = derived
        .iter()
        .filter(|c| {
            // #3104 — a platform route is described by its rich catalog entry
            // (parameters + returned JSON), so the harvested name would only
            // duplicate it with less information.
            if platform_route_known(c.method, &c.path) {
                return false;
            }
            if endpoint_status(c.method, &c.path) == EndpointStatus::NotImplemented {
                return false;
            }
            if role != crate::security::user_role::ROLE_ADMIN
                && crate::security::user_role::is_admin_only_endpoint(
                    &state.conn,
                    user_id,
                    c.method,
                    &c.path,
                )
            {
                return false;
            }
            true
        })
        .filter_map(|c| {
            let hay = format!("{} {}", c.name.to_lowercase(), c.summary.to_lowercase());
            let score = score_tokens(&hay, &q);
            if score > 0 {
                Some((score, c))
            } else {
                None
            }
        })
        .collect();
    scored_dc.sort_by_key(|a| std::cmp::Reverse(a.0));
    for (_, c) in scored_dc.into_iter().take(6) {
        out.push(json!({
            "kind": "derived",
            "name": c.name,
            "summary": c.summary,
            "method": c.method,
            "path": c.path,
            "admin_only": crate::security::user_role::is_admin_only_endpoint(&state.conn, user_id, c.method, &c.path),
        }));
    }
    let catalog: Vec<CatalogEndpoint> = all_endpoints()
        .iter()
        .chain(crate::core::bot::endpoint_inventory::all_routes())
        .map(CatalogEndpoint::from_endpoint)
        .filter(|ep| ep.is_available())
        .collect();
    let mut scored_ep: Vec<(i32, &CatalogEndpoint)> = catalog
        .iter()
        .filter_map(|ep| {
            // #3104 — the importer and the translation workspace answer from
            // their own tables below, with the parameters and the JSON shape.
            if platform_route_known(ep.method, ep.path) {
                return None;
            }
            if crate::security::user_role::is_admin_only_endpoint(
                &state.conn,
                user_id,
                ep.method,
                ep.path,
            ) {
                return None;
            }
            let hay = format!(
                "{} {} {}",
                ep.method.to_lowercase(),
                ep.path.to_lowercase(),
                ep.summary.to_lowercase()
            );
            let score = score_tokens(&hay, &q);
            if score > 0 {
                Some((score, ep))
            } else {
                None
            }
        })
        .collect();
    // first occurrence wins (curated list precedes the auto inventory)
    scored_ep.sort_by_key(|a| std::cmp::Reverse(a.0));
    let mut seen = std::collections::HashSet::new();
    for (_, ep) in scored_ep.into_iter().take(6) {
        if !seen.insert((ep.method, ep.path)) {
            continue;
        }
        out.push(json!({
            "kind": "endpoint",
            "method": ep.method,
            "path": ep.path,
            "summary": ep.summary,
            "status": ep.status,
        }));
    }
    // #3102 — the layout surface: four routes plus the two chat verbs that
    // read a document already in Drive. Declared once in `layout_verbs`, so
    // `api.find` answers with parameters and the returned JSON shape.
    out.extend(
        layout_verbs::layout_matches(state, user_id, &role, query)
            .into_iter()
            .take(6),
    );
    // #3104 — the importer's routes are mounted but not in the endpoint
    // inventory, so this table is the surface `api.find` answers from. Each
    // entry carries its parameters and the JSON it answers, and the RBAC
    // filter is the same one every other entry uses.
    out.extend(
        migration_matches(state, user_id, &role, query)
            .into_iter()
            .take(6),
    );
    // #3104 — the translation workspace, declared the same way: a conversation
    // can detect a language, create a draft, translate it, approve it and read
    // the budget without the browser.
    out.extend(
        translation_matches(state, user_id, &role, query)
            .into_iter()
            .take(6),
    );
    // #3228 — conversational AutoTask authoring: `goals.authorize_automation`
    // with the arguments that reach the authoring pipeline, and what it
    // answers. It duplicates nothing: the catalogue row for this name is
    // filtered out above.
    #[cfg(feature = "goals")]
    out.extend(super::goals_automation::matches(query).into_iter().take(3));

    if out.is_empty() {
        // An empty list is a dead end: the model repeats api.find or gives up.
        // Hand back the vocabulary that actually matches this catalog.
        out.push(find_hint(
            "no command, endpoint or derived action matched the query words",
        ));
    }
    out
}
/// Actionable guidance returned in place of an empty `api.find` result.
pub(super) fn find_hint(reason: &str) -> Value {
    json!({
        "kind": "hint",
        "reason": reason,
        "guidance": "api.find matches command names and endpoint paths by keyword, not user intent. \
                     Retry with a domain word such as 'task', 'automation', 'drive', 'invoice', 'contact' \
                     or 'report', or call a command listed in your instructions directly by name. To turn a \
                     plain-language request into a new automation, call tasks.autotask.create with the request \
                     as the intent parameter.",
    })
}
pub(super) fn normalize_drive_path(path: &str) -> Result<String, String> {
    let trimmed = path.trim().trim_start_matches('/').to_string();
    if trimmed.is_empty() || trimmed.contains("..") {
        return Err("invalid path".to_string());
    }
    Ok(trimmed)
}
