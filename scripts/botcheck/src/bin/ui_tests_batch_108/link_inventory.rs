use super::support::{count_matches, find_index, ordered, read, require_text, span};

const MOD: &str = "botserver/src/main_module/routes/collab_routes/mod.rs";
const INVENTORY: &str = "botserver/src/main_module/routes/collab_routes/link_inventory.rs";
const LINKS: &str = "botserver/src/main_module/routes/collab_routes/links.rs";
const EN_ERRORS: &str = "botlib/locales/en/errors.ftl";

#[test]
fn link_all_route_registered_before_token_and_no_request_org() {
    let module = read(MOD);
    let inv = read(INVENTORY);

    require_text(
        &module,
        "pub fn configure_collab_routes() -> Router<Arc<AppState>> {",
        "collab route table ships",
    );
    require_text(
        &inv,
        "//! #2452 — org-wide share-link inventory.",
        "inventory module doc header ships",
    );
    require_text(
        &inv,
        "pub async fn list_all_links(",
        "inventory handler ships",
    );

    let table = span(
        &module,
        r#".route("/api/collab/links", get(list_links).post(create_link))"#,
        r#""/api/collab/presence","#,
        "route table",
    );
    require_text(
        table,
        r#".route("/api/collab/links/all", get(list_all_links))"#,
        "static inventory route is registered",
    );
    require_text(
        table,
        r#".route("/api/collab/links/:token", delete(revoke_link))"#,
        "per-token revoke route is registered",
    );
    ordered(
        table,
        r#".route("/api/collab/links/all", get(list_all_links))"#,
        r#".route("/api/collab/links/:token", delete(revoke_link))"#,
        "inventory route must precede the /:token route",
    );
    require_text(
        table,
        "axum matches paths in insertion",
        "registration-order rationale is documented",
    );
    require_text(
        table,
        "the static inventory path must precede `/:token`",
        "ordering constraint is documented next to the routes",
    );

    let sig = span(
        &inv,
        "pub async fn list_all_links(",
        "    let locale = request_locale.locale();",
        "list_all_links signature",
    );
    require_text(
        sig,
        "Extension(user): Extension<AuthenticatedUser>,",
        "handler takes the authenticated principal",
    );
    require_text(
        sig,
        "request_locale: botcore::i18n::RequestLocale,",
        "handler takes only the locale extractor",
    );
    assert!(
        !sig.contains("Query<"),
        "handler must not accept a query-string org parameter"
    );
    assert!(
        !sig.contains("org_id"),
        "handler signature must not accept a client-supplied org"
    );
    assert!(
        !sig.contains("LinkBody"),
        "handler must not accept a request body"
    );

    let handler = span(
        &inv,
        "    let locale = request_locale.locale();",
        "#[cfg(test)]",
        "list_all_links handler",
    );
    require_text(
        handler,
        "let created_by = collab_user_id(&user);",
        "caller identity comes from the principal",
    );
    require_text(
        handler,
        "let is_admin = user.is_admin() || user.is_super_admin();",
        "admin flags come from the principal",
    );
    require_text(
        handler,
        "link_inventory_scope(is_admin, user.organization_id, &created_by)",
        "scope uses the authenticated org id",
    );
    assert!(
        !handler.contains("Query<"),
        "handler body must not read a query-string org"
    );
}

#[test]
fn inventory_scope_org_join_own_links_and_admin_fail_closed() {
    let inv = read(INVENTORY);
    let links = read(LINKS);
    let errors = read(EN_ERRORS);

    require_text(
        &inv,
        "pub(crate) enum LinkInventoryScope<'a> {",
        "scope enum ships",
    );
    require_text(
        &inv,
        "pub(crate) fn link_inventory_scope(",
        "pure scope projection ships",
    );
    require_text(
        &inv,
        "const ORGANIZATION_LINKS_SQL: &str =",
        "organization SQL ships",
    );
    require_text(&inv, "const OWN_LINKS_SQL: &str =", "own-links SQL ships");
    require_text(
        &inv,
        "#[derive(Debug, Clone, PartialEq, Eq)]",
        "scope enum is deterministically comparable",
    );

    let variants = span(
        &inv,
        "pub(crate) enum LinkInventoryScope<'a> {",
        "/// Pure scope projection.",
        "scope enum variants",
    );
    require_text(
        variants,
        "Organization { org_id: uuid::Uuid },",
        "organization variant ships",
    );
    require_text(
        variants,
        "Own { created_by: &'a str },",
        "own-links variant ships",
    );
    require_text(
        &inv,
        "/// The scope an inventory request is allowed to use. `None` means the caller",
        "fail-closed semantics are documented",
    );
    require_text(
        &inv,
        "the handler must fail closed with 403.",
        "403 fail-closed behaviour is documented",
    );

    let scope = span(
        &inv,
        "pub(crate) fn link_inventory_scope(",
        "/// `GET /api/collab/links/all`",
        "scope projection",
    );
    require_text(scope, "if is_admin {", "admin branch ships");
    require_text(
        scope,
        "Some(org_id) if org_id != uuid::Uuid::nil() => {",
        "admin needs a real, non-nil org",
    );
    require_text(
        scope,
        "Some(LinkInventoryScope::Organization { org_id })",
        "admin+org gets organization scope",
    );
    require_text(scope, "_ => None,", "admin without a usable org is denied");
    require_text(
        scope,
        "Some(LinkInventoryScope::Own { created_by })",
        "non-admin is restricted to own links",
    );
    ordered(
        scope,
        "if is_admin {",
        "Some(LinkInventoryScope::Organization { org_id })",
        "admin branch must grant organization scope",
    );
    ordered(
        scope,
        "Some(LinkInventoryScope::Organization { org_id })",
        "_ => None,",
        "missing org must fall through to denial",
    );

    let org_sql = span(
        &inv,
        "const ORGANIZATION_LINKS_SQL: &str =",
        "/// Ordinary scope:",
        "organization SQL",
    );
    require_text(
        org_sql,
        "EXISTS (",
        "org view uses an existence check over membership",
    );
    require_text(
        org_sql,
        "JOIN user_organizations uo ON uo.user_id = u.id",
        "org view joins user_organizations",
    );
    require_text(
        org_sql,
        "uo.org_id = $1",
        "org id is bound from the verified principal",
    );
    require_text(
        org_sql,
        "lower(btrim(l.created_by)) = lower(btrim($2))",
        "caller identity is bound from the principal",
    );
    ordered(
        org_sql,
        "JOIN user_organizations uo ON uo.user_id = u.id",
        "uo.org_id = $1",
        "membership join must precede the org predicate",
    );
    assert!(
        !org_sql.contains("$3"),
        "no third (client-supplied org) bind is allowed"
    );

    let own_sql = span(
        &inv,
        "const OWN_LINKS_SQL: &str =",
        "/// The scope an inventory request",
        "own-links SQL",
    );
    require_text(
        own_sql,
        "WHERE lower(btrim(created_by)) = lower(btrim($1)) ORDER BY created_at DESC",
        "own view filters on the caller only",
    );
    assert!(
        !own_sql.contains("user_organizations"),
        "non-admin view must not join organizations"
    );
    assert!(
        !own_sql.contains("org_id"),
        "non-admin view must not use an org predicate"
    );

    let handler = span(
        &inv,
        "pub async fn list_all_links(",
        "#[cfg(test)]",
        "list_all_links handler",
    );
    require_text(
        handler,
        "let Some(scope) = link_inventory_scope(is_admin, user.organization_id, &created_by) else {",
        "handler fails closed when the scope is absent",
    );
    require_text(handler, "StatusCode::FORBIDDEN,", "scope-less caller receives 403");
    require_text(
        handler,
        "\"error-collab-owner-only\"",
        "403 reuses the existing collab error key",
    );
    ordered(
        handler,
        "link_inventory_scope(is_admin, user.organization_id, &created_by)",
        "StatusCode::FORBIDDEN,",
        "scope projection must precede the 403",
    );
    require_text(
        &links,
        "err(\n            locale,\n            StatusCode::FORBIDDEN,\n            \"error-collab-owner-only\",",
        "the same 403 key is used by the existing collab handlers",
    );
    require_text(
        &errors,
        "error-collab-owner-only = Only the owner can do this.",
        "the 403 key is present in the English catalog",
    );
}

#[test]
fn inventory_module_ships_two_deterministic_rust_tests() {
    let inv = read(INVENTORY);
    require_text(&inv, "#[cfg(test)]", "inventory test module ships");
    let start = find_index(&inv, "#[cfg(test)]", "inventory test module");
    let tests = &inv[start..];
    assert!(!tests.is_empty(), "inventory test module span must be non-empty");

    assert_eq!(
        count_matches(tests, "#[test]"),
        2,
        "exactly two deterministic tests ship"
    );
    require_text(
        tests,
        "fn admin_scope_uses_the_authenticated_org_and_fails_closed_without_it()",
        "admin-scope fail-closed test ships",
    );
    require_text(
        tests,
        "fn ordinary_callers_only_see_links_they_minted()",
        "ordinary-caller scoping test ships",
    );

    require_text(
        tests,
        "// The org id is bound from the principal, never from a request field.",
        "test documents claim-only org provenance",
    );
    require_text(
        tests,
        "assert!(ORGANIZATION_LINKS_SQL.contains(\"uo.org_id = $1\"));",
        "test pins the org bind to the principal",
    );
    require_text(
        tests,
        "assert!(ORGANIZATION_LINKS_SQL.contains(\"lower(btrim(l.created_by)) = lower(btrim($2))\"));",
        "test pins the caller bind to the principal",
    );
    require_text(
        tests,
        "assert!(ORGANIZATION_LINKS_SQL.contains(\"JOIN user_organizations\"));",
        "test pins the membership join",
    );
    require_text(
        tests,
        "assert!(!ORGANIZATION_LINKS_SQL.contains(\"$3\"));",
        "test forbids an extra client-supplied org bind",
    );
    assert_eq!(
        count_matches(tests, "assert!(!ORGANIZATION_LINKS_SQL.contains(\"$3\"));"),
        1,
        "no-extra-bind assertion must be declared exactly once"
    );

    require_text(
        tests,
        "link_inventory_scope(true, Some(org), \"alice@example.test\"),",
        "test grants admin+org organization scope",
    );
    require_text(
        tests,
        "assert_eq!(link_inventory_scope(true, None, \"alice@example.test\"), None);",
        "test denies admin without an org",
    );
    require_text(
        tests,
        "link_inventory_scope(true, Some(uuid::Uuid::nil()), \"alice@example.test\"),",
        "test denies admin with a nil org",
    );
    require_text(
        tests,
        "assert!(OWN_LINKS_SQL.contains(\"WHERE lower(btrim(created_by)) = lower(btrim($1))\"));",
        "test pins the own-links predicate",
    );
    require_text(
        tests,
        "assert!(!OWN_LINKS_SQL.contains(\"user_organizations\"));",
        "test forbids an org join for ordinary callers",
    );
    require_text(
        tests,
        "assert!(!OWN_LINKS_SQL.contains(\"org_id\"));",
        "test forbids an org predicate for ordinary callers",
    );

    require_text(
        tests,
        "for sql in [ORGANIZATION_LINKS_SQL, OWN_LINKS_SQL] {",
        "test checks both SQL branches share the DTO shape",
    );
    require_text(
        tests,
        "\"SELECT token, role, expires_at, created_at, allow_download FROM resource_links\"",
        "both branches select the existing link columns",
    );
}
