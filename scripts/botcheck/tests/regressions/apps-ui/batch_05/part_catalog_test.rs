use super::*;

#[test]
pub(crate) fn integrations_catalog_fixtures_and_source_contracts() {
    let mut c = Checker::new();

    let preview_off = Some(false);
    let preview_on = Some(true);

    c.check(
        catalog_preferred_status_filter(&[catalog_base_provider("gmail")], preview_off) == "must",
        "preview OFF keeps the production-ready default when the payload carries priorities",
    );
    let mut cursor = catalog_base_provider("cursor");
    cursor.priority = "nice".to_string();
    c.check(
        catalog_preferred_status_filter(&[cursor.clone()], preview_off) == "all",
        "preview OFF falls back to all when no provider is priority=must",
    );
    let no_priority = json!({"id": "gmail", "name": "GMAIL", "category": "productivity", "strategy": "integrate", "status": "partial", "auth": {"method": "api_key"}, "actions": [], "action_count": 0, "llm_available": true});
    let normalized = catalog_normalize_provider(&no_priority);
    c.check(
        normalized.priority == "standard",
        "a payload without priority normalizes to standard (the field can be absent)",
    );
    c.check(
        catalog_preferred_status_filter(&[normalized], preview_off) == "all",
        "a catalog without priorities never narrows to must",
    );
    c.check(
        catalog_preferred_status_filter(&[cursor], preview_on) == "all",
        "preview ON keeps the full catalog",
    );

    let mut root = CatalogRoot::default();
    let mut state = catalog_create_state(&mut root);
    let mut nice_cursor = catalog_base_provider("cursor");
    nice_cursor.priority = "nice".to_string();
    state.providers = vec![nice_cursor.clone()];
    state.categories = vec![CatalogCategory {
        value: "productivity".to_string(),
        label: "Productivity".to_string(),
        count: 1,
    }];
    state.status_filter = "must".to_string();
    catalog_render_explore(&mut root, &state);
    let filtered_out = root.html("[data-catalog-view]");
    c.check(
        filtered_out.contains("No providers in this filter"),
        "an availability filter that hides every provider is named",
    );
    c.check(
        filtered_out.contains("data-action=\"show-all-providers\""),
        "the hidden-catalog state offers Show all",
    );
    c.check(
        filtered_out.contains("1 providers"),
        "the Show all action states how many providers it reveals",
    );
    c.check(
        root.text("[data-result-status]").contains("production-ready"),
        "the count names the active availability filter",
    );

    let mut root = CatalogRoot::default();
    let mut state = catalog_create_state(&mut root);
    state.providers = Vec::new();
    state.categories = Vec::new();
    catalog_render_explore(&mut root, &state);
    let empty = root.html("[data-catalog-view]");
    c.check(
        empty.contains("The catalog is empty"),
        "an empty payload says the catalog is empty",
    );
    c.check(
        empty.contains("data-action=\"retry-catalog\""),
        "an empty payload offers a refresh",
    );

    let mut root = CatalogRoot::default();
    let _state = catalog_create_state(&mut root);
    catalog_render_error(&mut root, Some(404));
    let not_found = root.html("[data-catalog-view]");
    c.check(
        not_found.contains("does not expose the catalog API"),
        "a 404 names the missing route instead of reporting an empty catalog",
    );
    c.check(
        not_found.contains("/api/apps/integrations/catalog"),
        "the failing endpoint is shown",
    );
    c.check(
        not_found.contains("data-action=\"retry-catalog\""),
        "the 404 state offers a retry",
    );
    c.check(
        !not_found.contains("no providers"),
        "the 404 state never claims the catalog has no providers",
    );

    let mut root = CatalogRoot::default();
    let _state = catalog_create_state(&mut root);
    catalog_render_error(&mut root, None);
    c.check(
        root.html("[data-catalog-view]").contains("unreachable"),
        "a network failure reports an unreachable service",
    );

    let mut root = CatalogRoot::default();
    let _state = catalog_create_state(&mut root);
    catalog_render_error(&mut root, Some(503));
    c.check(
        root.html("[data-catalog-view]").contains("HTTP 503"),
        "a server failure shows the HTTP status",
    );

    let mut root = CatalogRoot::default();
    let _state = catalog_create_state(&mut root);
    catalog_render_connected_no_context(&mut root);
    c.check(
        root.text("[data-connected-status]").contains("No active bot"),
        "a missing workspace context is reported as such",
    );
    c.check(
        root.html("[data-connected-view]")
            .contains("No active bot/workspace context"),
        "the no-context card explains itself",
    );
    c.check(
        !root.html("[data-connected-view]").contains("Status unavailable"),
        "the no-context card is not presented as a failure",
    );

    let mut root = CatalogRoot::default();
    let _state = catalog_create_state(&mut root);
    catalog_render_unavailable(&mut root, "GBIntegrationsCatalog is undefined");
    let crashed = root.html("[data-catalog-view]");
    c.check(
        crashed.contains("Integrations could not start"),
        "an init failure is reported",
    );
    c.check(
        crashed.contains("GBIntegrationsCatalog is undefined"),
        "the init failure names its cause",
    );
    c.check(
        crashed.contains("data-action=\"retry-catalog\""),
        "the init failure offers a reload",
    );
    c.check(
        root.text("[data-catalog-health-text]").contains("unavailable"),
        "the health badge stops claiming the catalog is loading",
    );

    let state_src = read_repo("botui/ui/suite/integrations/modules/01_state.js");
    let render_src = format!(
        "{}\n{}",
        read_repo("botui/ui/suite/integrations/modules/02_render.js"),
        read_repo("botui/ui/suite/integrations/modules/02_render_connected.js"),
    );
    for marker in [
        "namespace.preferredStatusFilter = function",
        "namespace.hasMustProviders = function",
        "window.GBPreviewMode && !window.GBPreviewMode.isOn()",
        "namespace.normalizeProvider = function",
        "priority: namespace.text(source.priority, \"standard\")",
        "namespace.createState = function",
        "namespace.catalogUrl = \"/api/apps/integrations/catalog\"",
    ] {
        c.contains(&state_src, marker, &format!("01_state.js exposes {marker}"));
    }
    for marker in [
        "namespace.renderExplore = function",
        "namespace.renderCatalogError = function",
        "namespace.renderCatalogUnavailable = function",
        "namespace.renderConnectedNoContext = function",
        "No providers in this filter",
        "\"show-all-providers\", \"Show all \"",
        "Show all \" + state.providers.length + \" providers\"",
        "production-ready",
        "The catalog is empty",
        "does not expose the catalog API",
        "namespace.catalogUrl",
        "unreachable",
        "HTTP \" + status",
        "No active bot/workspace context",
        "Integrations could not start",
        "Integrations unavailable",
    ] {
        c.contains(
            &render_src,
            marker,
            &format!("02_render.js keeps {marker}"),
        );
    }

    c.finish();
}

