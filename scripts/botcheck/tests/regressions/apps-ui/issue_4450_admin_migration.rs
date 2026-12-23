//! Offline regressions for the #4450 R60 observed gaps:
//! admin-only consoles denied by a stale `user` shell role, and the Migration
//! shell launch falling back to a missing partial instead of its real route.

use std::fs;
use std::path::PathBuf;

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
}

fn read(rel: &str) -> String {
    let path = repo_root().join(rel);
    fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()))
}

fn between<'a>(src: &'a str, start: &str, end: &str) -> &'a str {
    let start_at = src.find(start).unwrap_or_else(|| panic!("missing start: {start}"));
    let tail = &src[start_at..];
    let end_at = tail.find(end).unwrap_or_else(|| panic!("missing end: {end}"));
    &tail[..end_at]
}

#[test]
fn migration_is_compiled_and_keeps_its_real_shell_route() {
    let app_plan = read("botserver/src/apps/agent_plan_handler.rs");
    let compiled = between(&app_plan, "pub(super) fn is_app_compiled", "_ => false,");
    assert!(
        compiled.contains("\"migration\""),
        "migration must be compiled unconditionally so /api/apps/catalog does not mark it not_compiled"
    );

    let entries = read("botserver/src/apps/registry/entries_extra.rs");
    let migration_entry = between(&entries, "id: \"migration\"", "}),");
    assert!(
        migration_entry.contains("url: \"/suite/migration/migration.html\""),
        "migration registry entry keeps its real page route"
    );

    let registry = read("botui/ui/suite/js/window-manager/01_registry.js");
    assert!(
        registry.contains("id: \"migration\", title: \"Migration\", category: \"system\", color: \"#64748b\", hxGet: \"/suite/migration/migration.html\""),
        "embedded suite registry resolves migration to /suite/migration/migration.html"
    );
    assert!(
        !registry.contains("/suite/partials/migration.html"),
        "suite shell must not request a missing migration partial"
    );
    assert!(
        repo_root().join("botui/ui/suite/migration/migration.html").is_file(),
        "the direct migration page shipped by the server must exist"
    );
}

#[test]
fn admin_role_resolution_honors_canonical_flag_and_tenant_admin() {
    let roles = read("botserver/src/security/user_role.rs");

    let global = between(
        &roles,
        "pub fn resolve_user_role(pool: &DbPool, user_id: Uuid) -> String {",
        "/// Resolves the role a caller may claim",
    );
    assert!(
        global.contains("FROM users") && global.contains("COALESCE(is_admin, FALSE) AS is_admin"),
        "global role resolution must honor the canonical users.is_admin flag like login does"
    );

    let bot_scoped = between(
        &roles,
        "pub fn resolve_user_role_for_bot(",
        "/// Resolves the effective role for an authenticated user",
    );
    assert!(
        !bot_scoped.contains("if resolve_user_role(pool, user_id) != ROLE_ADMIN"),
        "bot-scoped resolution must not reject a tenant owner/admin before checking user_organizations"
    );
    assert!(
        bot_scoped.contains("Platform admin: any membership in the reserved root organisation"),
        "root-org platform admin follows membership, matching platform_admin.rs"
    );
    let root_branch = between(
        bot_scoped,
        "if let Some(root) = root_org {",
        "if let Some(org) = target_org {",
    );
    assert!(
        root_branch.contains("is_org_member(&mut conn, root)"),
        "root-org platform admin accepts any organisation membership"
    );
    assert!(
        !root_branch.contains("is_tenant_admin"),
        "root-org platform admin must not require an owner/admin role"
    );
    assert!(
        bot_scoped.contains("lower(role) IN ('owner', 'admin')"),
        "target-org resolution keeps the owner/admin membership rule"
    );
    assert!(
        bot_scoped.contains("return ROLE_ADMIN.to_string();"),
        "a root-org member or target-org owner/admin resolves to admin"
    );

    let auth = read("botserver/src/main_module/routes/anonymous_auth.rs");
    assert!(
        auth.contains("crate::security::user_role::resolve_user_role_for_bot("),
        "/api/auth reports the bot-scoped role from the shared resolver"
    );
    assert!(
        auth.contains("\"role\": role,"),
        "/api/auth keeps publishing the resolved role to the shell session"
    );

    let tokens = read("botui/ui/suite/js/security-bootstrap/01_tokens.js");
    assert!(
        tokens.contains("role: auth.role || \"\""),
        "the shell session mirrors the server-reported role"
    );
    let registry = read("botui/ui/suite/js/window-manager/01_registry.js");
    assert!(
        registry.contains("session.role === \"admin\""),
        "admin-only app access follows the resolved shell role"
    );
}
