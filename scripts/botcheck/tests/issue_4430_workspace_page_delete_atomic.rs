//! Offline Rust botcheck regression for #4430.
//!
//! Workspace page deletion resolves the page and delete permission inside the
//! authenticated workspace, then removes the supported dependency set in one
//! Diesel transaction. Source-only checks: no server, browser, Node or Python.

use std::fs;
use std::path::PathBuf;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
}

fn read(rel: &str) -> String {
    let path = root().join(rel);
    match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) => panic!("read {}: {error}", path.display()),
    }
}

fn contains(haystack: &str, needle: &str, label: &str) {
    assert!(haystack.contains(needle), "missing {label}: {needle}");
}

fn excludes(haystack: &str, needle: &str, label: &str) {
    assert!(!haystack.contains(needle), "unexpected {label}: {needle}");
}

fn delete_page_source(source: &str) -> &str {
    let start = source
        .find("pub(crate) async fn delete_page(")
        .unwrap_or_else(|| panic!("missing delete_page handler"));
    let rest = &source[start..];
    let end = rest
        .find("\npub(crate) async fn add_member(")
        .unwrap_or(rest.len());
    &rest[..end]
}

#[test]
fn page_delete_runs_one_transaction_and_checks_the_parent_delete() {
    let handlers = read("botserver/crates/botworkspaces/src/handlers_pages.rs");
    let delete = delete_page_source(&handlers);

    contains(delete, "conn.transaction::<Uuid, WorkspacesError, _>", "single Diesel transaction");
    contains(delete, "map_err(|e| WorkspacesError::DbError(e.to_string()))?", "propagated DB error");
    excludes(delete, "log::warn!(\"failed to delete page", "ignored dependent cleanup failure");
    excludes(delete, "if let Err(e) = diesel::delete", "swallowed delete failure");
    contains(delete, "if deleted != 1 {", "parent delete must affect exactly one row");
    contains(delete, "return Err(WorkspacesError::PageNotFound);", "stale target rolls back");
    contains(delete, "Ok(workspace.id)", "commit returns the affected workspace");
    let transaction = delete.find("conn.transaction::<Uuid").unwrap_or_default();
    let delete_comment = delete.find("aiworkspace_comments::table").unwrap_or_default();
    let delete_parent = delete.find("aiworkspace_pages::id.eq(page_id)").unwrap_or_default();
    assert!(transaction < delete_comment, "transaction opens before dependent cleanup");
    assert!(transaction < delete_parent, "transaction opens before parent delete");
}

#[test]
fn page_delete_is_authenticated_and_keeps_changes_inside_the_workspace() {
    let handlers = read("botserver/crates/botworkspaces/src/handlers_pages.rs");
    let delete = delete_page_source(&handlers);

    contains(delete, "Extension(user): Extension<AuthenticatedUser>", "authenticated user extractor");
    contains(delete, "user.roles.contains(&Role::Anonymous)", "anonymous caller refused");
    contains(delete, "scope::branch_from_jwt(&headers, conn)", "verified branch claim checked");
    contains(delete, "workspace.branch_id != claimed_branch", "workspace must match caller branch");
    contains(delete, "aiworkspace_members::user_id.eq(user.user_id)", "workspace membership resolved");
    contains(delete, "check_page_permission(&permission_page, user.user_id, role, PagePermissionType::Delete)", "delete permission required");
    contains(delete, "aiworkspace_comments::workspace_id.eq(workspace.id)", "comments scoped to workspace");
    contains(delete, "aiworkspace_page_versions::page_id.eq_any(&affected_page_ids)", "history scoped to affected pages");
    contains(delete, "aiworkspace_pages::workspace_id.eq(workspace.id)", "child and parent deletes scoped to workspace");
    contains(delete, "aiworkspace_pages::workspace_id.ne(workspace.id)", "cross-workspace children refused");
    contains(delete, "Page deletion crosses workspace boundary", "cross-workspace refusal");
    contains(delete, "aiworkspace_pages::parent_id.eq_any(&child_ids)", "nested children inspected");
    contains(delete, "Cannot delete a page with nested subpages", "nested case refused instead of broadened");
    contains(delete, "if !child_ids.is_empty()", "empty child set handled without broad delete");
}

#[test]
fn page_delete_acknowledges_completion_only_after_commit() {
    let handlers = read("botserver/crates/botworkspaces/src/handlers_pages.rs");
    let delete = delete_page_source(&handlers);
    let commit = delete.find("})?;").unwrap_or_default();
    let trigger = delete.find("\"pageDeleted\"").unwrap_or_default();
    assert!(commit < trigger, "pageDeleted trigger is emitted only after commit");
    contains(delete, "workspaceId: workspace_id", "trigger names the affected workspace");
    contains(delete, "StatusCode::NO_CONTENT", "success remains 204 No Content");

    let html = read("botui/ui/suite/workspace/workspace.html");
    contains(&html, "hx-trigger=\"load, pageCreated from:body, pageDeleted from:body\"", "page tree refreshes after confirmed delete");
    let recent = html
        .split("id=\"recent-pages\"")
        .nth(1)
        .unwrap_or_default();
    contains(&recent[..recent.find("</div>").unwrap_or(recent.len())], "pageDeleted from:body", "recent list refreshes after confirmed delete");
    let favorites = html
        .split("id=\"favorite-pages\"")
        .nth(1)
        .unwrap_or_default();
    contains(&favorites[..favorites.find("</div>").unwrap_or(favorites.len())], "pageDeleted from:body", "favorites list refreshes after confirmed delete");

    let create = read("botserver/crates/botworkspaces/src/handlers.rs");
    contains(&create, "Extension(user): Extension<AuthenticatedUser>", "workspace creation uses the authenticated user");
    contains(&create, "created_by: user_id", "workspace owner is the authenticated user");
    contains(&create, "user_id,\n        role: WorkspaceRole::Owner.as_str().to_string()", "owner membership belongs to the authenticated user");
}
