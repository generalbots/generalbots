use super::*;

pub(crate) fn catalog_state_view(
    mark: &str,
    title: &str,
    copy: &str,
    action: &str,
    action_label: &str,
    is_error: bool,
) -> String {
    let mut html = format!(
        "<div class=\"integrations-state{}\"><span class=\"integrations-state-mark\" aria-hidden=\"true\">{}</span><h3>{}</h3><p>{}</p>",
        if is_error { " is-error" } else { "" },
        mark,
        escape_html(title),
        escape_html(copy)
    );
    if !action.is_empty() {
        html.push_str(&format!(
            "<button class=\"integrations-button\" type=\"button\" data-action=\"{}\">{}</button>",
            action,
            escape_html(action_label)
        ));
    }
    html.push_str("</div>");
    html
}

pub(crate) fn catalog_matches_provider(provider: &CatalogProvider, state: &CatalogState) -> bool {
    let query_text = state.search.to_lowercase();
    let action_text = provider
        .actions
        .iter()
        .map(|action| {
            format!(
                "{} {} {} {}",
                action.name, action.label, action.verb, action.summary
            )
        })
        .collect::<Vec<_>>()
        .join(" ");
    let haystack = format!(
        "{} {} {} {} {} {}",
        provider.name,
        provider.id,
        provider.category,
        provider.module,
        provider.strategy,
        action_text
    )
    .to_lowercase();
    let category_match = state.category == "all"
        || provider.category.to_lowercase() == state.category.to_lowercase();
    let priority = provider.priority.to_lowercase();
    let status = provider.status.to_lowercase();
    let status_match = state.status_filter == "all"
        || (state.status_filter == "must" && (priority == "must" || status == "must"))
        || (state.status_filter == "available"
            && (provider.llm_available
                || ["available", "ready", "implemented", "active"].contains(&status.as_str())))
        || (state.status_filter == "connected"
            && state
                .connectors
                .iter()
                .any(|row| row.provider_slug == provider.id && row.status != "revoked"));
    (!query_text.is_empty() || true)
        && (query_text.is_empty() || haystack.contains(query_text.as_str()))
        && category_match
        && status_match
}

pub(crate) fn catalog_status_filter_label(value: &str) -> &'static str {
    match value {
        "must" => "production-ready",
        "available" => "available",
        "connected" => "connected",
        _ => "all",
    }
}

pub(crate) fn catalog_render_health(root: &mut CatalogRoot, state: &CatalogState) {
    let text = if state.catalog_status == "ready" {
        let actions: u64 = state.providers.iter().map(|provider| provider.action_count).sum();
        format!("{} providers / {} actions", state.providers.len(), actions)
    } else if state.catalog_status == "error" {
        "Catalog unavailable".to_string()
    } else {
        "Loading catalog".to_string()
    };
    root.node_mut("[data-catalog-health-text]").text_content = text;
}

pub(crate) fn catalog_render_explore(root: &mut CatalogRoot, state: &CatalogState) {
    let filtered: Vec<&CatalogProvider> = state
        .providers
        .iter()
        .filter(|provider| catalog_matches_provider(provider, state))
        .collect();
    let active_label = if state.category == "all" {
        "All".to_string()
    } else {
        state
            .categories
            .iter()
            .find(|category| category.value.to_lowercase() == state.category.to_lowercase())
            .map(|category| category.label.clone())
            .unwrap_or_else(|| title_case(&state.category, &state.category))
    };
    root.node_mut("[data-result-status]").text_content = format!(
        "{} of {} providers · {} · {}",
        filtered.len(),
        state.providers.len(),
        active_label,
        catalog_status_filter_label(&state.status_filter)
    );
    let html = if state.providers.is_empty() {
        catalog_state_view(
            "0",
            "The catalog is empty",
            "The provider service answered but returned no providers. Refresh to try again; if this build ships without the connector catalog, configure one on the server.",
            "retry-catalog",
            "Refresh catalog",
            false,
        )
    } else if filtered.is_empty() && state.status_filter != "all" && state.search.is_empty() {
        catalog_state_view(
            "0",
            "No providers in this filter",
            &format!(
                "All {} providers are hidden by the \"{}\" availability filter.",
                state.providers.len(),
                catalog_status_filter_label(&state.status_filter)
            ),
            "show-all-providers",
            &format!("Show all {} providers", state.providers.len()),
            false,
        )
    } else if filtered.is_empty() {
        catalog_state_view(
            "0",
            "No matching integrations",
            "Try a broader search or clear the category and availability filters.",
            "clear-filters",
            "Clear filters",
            false,
        )
    } else {
        let cards: String = filtered
            .iter()
            .map(|provider| {
                format!(
                    "<button class=\"integrations-provider-card\" type=\"button\" data-provider-id=\"{}\"><span class=\"integrations-card-title\">{}</span><span class=\"integrations-card-description\">{}</span></button>",
                    escape_html(&provider.id),
                    escape_html(&provider.name),
                    escape_html(&provider.strategy)
                )
            })
            .collect();
        format!(
            "<div class=\"integrations-catalog-grid{}\">{}</div>",
            if state.view == "list" { " is-list" } else { "" },
            cards
        )
    };
    root.node_mut("[data-catalog-view]").inner_html = html;
    catalog_render_health(root, state);
}

pub(crate) fn catalog_render_error(root: &mut CatalogRoot, status: Option<u16>) {
    let detail = match status {
        Some(code) => format!(" The request answered HTTP {code}."),
        None => String::new(),
    };
    let html = match status {
        Some(401) | Some(403) => catalog_state_view(
            "!",
            "Sign in to view the catalog",
            "Integration catalogs are tenant-scoped and require an authenticated session.",
            "goto-login",
            "Sign in",
            false,
        ),
        Some(404) => catalog_state_view(
            "!",
            "This build does not expose the catalog API",
            &format!(
                "The Integrations app called /api/apps/integrations/catalog and the server has no such route.{} This is a build/profile problem, not an empty catalog: rebuild with the integrations feature and reload the app.",
                detail
            ),
            "retry-catalog",
            "Try again",
            true,
        ),
        Some(code) if code >= 500 => catalog_state_view(
            "!",
            "We could not load the catalog",
            &format!(
                "The provider service returned an error.{} Connected services remain independent and may still be available.",
                detail
            ),
            "retry-catalog",
            "Try again",
            true,
        ),
        _ => catalog_state_view(
            "!",
            "The provider service is unreachable",
            &format!(
                "The Integrations app could not reach /api/apps/integrations/catalog.{} This is a backend/network failure, not an empty catalog. Connected services remain independent and may still be available.",
                detail
            ),
            "retry-catalog",
            "Try again",
            true,
        ),
    };
    root.node_mut("[data-catalog-view]").inner_html = html;
    root.node_mut("[data-result-status]").text_content =
        "Provider catalog unavailable".to_string();
}

pub(crate) fn catalog_render_unavailable(root: &mut CatalogRoot, reason: &str) {
    root.node_mut("[data-result-status]").text_content =
        "Integrations could not start".to_string();
    root.node_mut("[data-catalog-view]").inner_html = catalog_state_view(
        "!",
        "Integrations could not start",
        &format!(
            "The app failed to initialize ({}). Reload the app; if the problem persists, the shipped module bundle is inconsistent.",
            reason
        ),
        "retry-catalog",
        "Reload catalog",
        true,
    );
    root.node_mut("[data-catalog-health-text]").text_content =
        "Integrations unavailable".to_string();
}

pub(crate) fn catalog_render_connected_no_context(root: &mut CatalogRoot) {
    root.node_mut("[data-connected-status]").text_content =
        "No active bot/workspace context".to_string();
    root.node_mut("[data-connected-view]").inner_html = catalog_state_view(
        "0",
        "No active bot/workspace context",
        "Connections belong to a bot. This installation has no active bot yet, so there is nothing to list; the provider catalog in Explore is still available.",
        "retry-connected",
        "Check again",
        false,
    );
}

