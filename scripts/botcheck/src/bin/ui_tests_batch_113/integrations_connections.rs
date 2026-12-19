use super::support::{count_matches, find_after, find_index, read, require_text};

const RBAC: &str =
    "botserver/crates/botsecurity-auth/src/rbac_middleware/routes_user/rest_routes.rs";
const RENDER: &str = "botui/ui/suite/integrations/modules/02_render.js";

#[test]
fn integration_connections_get_is_roleless_authenticated_route() {
    let text = read(RBAC);
    let base_rule =
        r#"RoutePermission::new("/api/bots/{id}/integration-connections", "GET", "")"#;
    let nested_rule =
        r#"RoutePermission::new("/api/bots/{id}/integration-connections/**", "GET", "")"#;
    require_text(
        &text,
        base_rule,
        "the base GET catalogue entry exists",
    );
    require_text(
        &text,
        nested_rule,
        "the nested GET catalogue entry exists",
    );
    let base = find_index(&text, base_rule, "base GET rule");
    let catch_all = find_index(
        &text,
        r#"RoutePermission::new("/api/bots/{id}/**", "GET", "")"#,
        "broad bots catch-all",
    );
    assert!(
        base < catch_all,
        "explicit GET rules precede the broad bots catch-all"
    );
}

#[test]
fn every_integration_classlist_access_is_behind_a_null_guard() {
    let text = read(RENDER);
    assert_eq!(
        count_matches(&text, "classList"),
        5,
        "the five known classList accesses are unchanged"
    );
    assert_eq!(
        count_matches(&text, r#"query(root, "[data-catalog-health]").classList"#),
        0,
        "no direct query result is dereferenced"
    );
    let health = find_index(
        &text,
        "namespace.renderCatalogHealth = function (root) {",
        "catalog health renderer",
    );
    let guard = find_after(
        &text,
        health,
        "if (!health || !healthText) return;",
        "health renderer guard",
    );
    let first_use = find_after(
        &text,
        health,
        "health.classList.remove",
        "health renderer first classList use",
    );
    assert!(
        guard < first_use,
        "the renderer guards before classList use"
    );

    let unavailable = find_index(
        &text,
        "namespace.renderCatalogUnavailable = function (root, failure) {",
        "catalog unavailable renderer",
    );
    let unavailable_guard = find_after(
        &text,
        unavailable,
        "if (health && healthText) {",
        "unavailable renderer guard",
    );
    let unavailable_use = find_after(
        &text,
        unavailable,
        "health.classList.remove(\"is-ready\");",
        "unavailable renderer first classList use",
    );
    assert!(
        unavailable_guard < unavailable_use,
        "the failure renderer guards before classList use"
    );
}
