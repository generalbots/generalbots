//! Offline Rust botcheck regression for #4430.
//!
//! Workspace page deletion resolves the page and delete permission inside the
//! authenticated workspace, then removes the supported dependency set in one
//! Diesel transaction. Source checks plus a deterministic in-memory fixture of
//! the same transaction contract: no server, browser, Node or Python.

use std::fs;
use std::path::PathBuf;

#[path = "../apps-ui/shared_support/issue_4430_page_delete_fixture.rs"]
mod fixture;

use fixture::{
    sample_store, DeleteFailure, Fault, PageRow, ANONYMOUS, FOREIGN_OWNER, OWNER, VIEWER,
    WRONG_BRANCH,
};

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

    contains(delete, ".transaction::<Uuid, WorkspacesError, _>", "single Diesel transaction");
    contains(delete, "map_err(|e| WorkspacesError::DbError(e.to_string()))?", "propagated DB error");
    excludes(delete, "log::warn!(\"failed to delete page", "ignored dependent cleanup failure");
    excludes(delete, "if let Err(e) = diesel::delete", "swallowed delete failure");
    contains(delete, "if deleted != 1 {", "parent delete must affect exactly one row");
    contains(delete, "return Err(WorkspacesError::PageNotFound);", "stale target rolls back");
    contains(delete, "Ok(workspace.id)", "commit returns the affected workspace");
    let transaction = delete.find(".transaction::<Uuid").unwrap_or_default();
    let lock = delete.find(".for_update()").unwrap_or_default();
    let delete_comment = delete.find("aiworkspace_comments::table").unwrap_or_default();
    let delete_parent = delete.find("aiworkspace_pages::id.eq(page_id)").unwrap_or_default();
    assert!(transaction < delete_comment, "transaction opens before dependent cleanup");
    assert!(transaction < delete_parent, "transaction opens before parent delete");
    assert!(lock > transaction && lock < delete_comment, "target row is locked before dependent cleanup");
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
    contains(delete, "\"workspaceId\": workspace_id", "trigger names the affected workspace");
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

#[test]
fn fixture_rolls_back_dependent_cleanup_on_failure() {
    for (fault, expected) in [
        (Fault::FailAfterDependents, DeleteFailure::DbError),
        (Fault::StaleParent, DeleteFailure::PageNotFound),
    ] {
        let mut store = sample_store();
        let before = store.clone();
        assert_eq!(store.delete_page("target-parent", OWNER, fault), Err(expected));
        assert_eq!(
            store, before,
            "failed delete must leave parent, child, comments and versions unchanged after reload"
        );
        for page_id in ["target-parent", "target-child"] {
            assert!(
                store.pages.iter().any(|page| page.id == page_id),
                "{page_id} must survive rollback"
            );
        }
        for comment_id in ["c-parent", "c-child"] {
            assert!(
                store.comments.iter().any(|comment| comment.id == comment_id),
                "{comment_id} must survive rollback"
            );
        }
        for version_id in ["v-parent", "v-child"] {
            assert!(
                store.versions.iter().any(|version| version.id == version_id),
                "{version_id} must survive rollback"
            );
        }
    }
}

#[test]
fn fixture_delete_removes_supported_set_once_and_preserves_siblings_and_other_workspace() {
    let mut store = sample_store();
    assert_eq!(
        store.delete_page("target-parent", OWNER, Fault::None),
        Ok("ws-1")
    );
    assert_eq!(
        store.pages.iter().map(|page| page.id).collect::<Vec<_>>(),
        vec!["sibling", "other-parent", "other-child"],
        "only the parent and its direct child are removed"
    );
    assert_eq!(
        store.comments.iter().map(|comment| comment.id).collect::<Vec<_>>(),
        vec!["c-sibling", "c-other"],
        "sibling and other-workspace comments survive"
    );
    assert_eq!(
        store.versions.iter().map(|version| version.id).collect::<Vec<_>>(),
        vec!["v-sibling", "v-other"],
        "sibling and other-workspace history survive"
    );

    let after_first = store.clone();
    assert_eq!(
        store.delete_page("target-parent", OWNER, Fault::None),
        Err(DeleteFailure::PageNotFound),
        "a retry after successful deletion is a missing page"
    );
    assert_eq!(store, after_first, "retry removes nothing else");
}

#[test]
fn fixture_missing_unauthorized_and_concurrent_removal_leave_no_partial_cleanup() {
    let before = sample_store();

    let mut missing = before.clone();
    assert_eq!(
        missing.delete_page("does-not-exist", OWNER, Fault::None),
        Err(DeleteFailure::PageNotFound)
    );
    assert_eq!(missing, before);

    let mut anonymous = before.clone();
    assert_eq!(
        anonymous.delete_page("target-parent", ANONYMOUS, Fault::None),
        Err(DeleteFailure::PermissionDenied)
    );
    assert_eq!(anonymous, before);

    let mut viewer = before.clone();
    assert_eq!(
        viewer.delete_page("target-parent", VIEWER, Fault::None),
        Err(DeleteFailure::PermissionDenied)
    );
    assert_eq!(viewer, before);

    let mut foreign = before.clone();
    assert_eq!(
        foreign.delete_page("target-parent", FOREIGN_OWNER, Fault::None),
        Err(DeleteFailure::PermissionDenied)
    );
    assert_eq!(foreign, before);

    let mut wrong_branch = before.clone();
    assert_eq!(
        wrong_branch.delete_page("target-parent", WRONG_BRANCH, Fault::None),
        Err(DeleteFailure::PermissionDenied)
    );
    assert_eq!(wrong_branch, before);

    let mut orphaned = before.clone();
    orphaned.workspaces.retain(|workspace| workspace.id != "ws-1");
    let orphaned_before = orphaned.clone();
    assert_eq!(
        orphaned.delete_page("target-parent", OWNER, Fault::None),
        Err(DeleteFailure::WorkspaceNotFound)
    );
    assert_eq!(orphaned, orphaned_before);

    let mut concurrent = before.clone();
    assert_eq!(
        concurrent.delete_page("target-parent", OWNER, Fault::StaleParent),
        Err(DeleteFailure::PageNotFound),
        "losing concurrent delete must not report success"
    );
    assert_eq!(concurrent, before, "losing concurrent delete rolls back dependents");

    assert_eq!(
        concurrent.delete_page("target-parent", OWNER, Fault::None),
        Ok("ws-1"),
        "winning concurrent delete commits once"
    );
    let committed = concurrent.clone();
    assert_eq!(
        concurrent.delete_page("target-parent", OWNER, Fault::None),
        Err(DeleteFailure::PageNotFound)
    );
    assert_eq!(concurrent, committed, "safe retry cannot remove an unrelated page");
    for page_id in ["sibling", "other-parent", "other-child"] {
        assert!(concurrent.pages.iter().any(|page| page.id == page_id));
    }
    assert!(concurrent.comments.iter().any(|comment| comment.id == "c-sibling"));
    assert!(concurrent.versions.iter().any(|version| version.id == "v-sibling"));
}

#[test]
fn fixture_refuses_nested_and_cross_workspace_children_without_broadening_delete() {
    let mut nested = sample_store();
    nested.pages.push(PageRow {
        id: "target-grandchild",
        workspace_id: "ws-1",
        parent_id: Some("target-child"),
    });
    let before_nested = nested.clone();
    assert_eq!(
        nested.delete_page("target-parent", OWNER, Fault::None),
        Err(DeleteFailure::InvalidOperation(
            "Cannot delete a page with nested subpages"
        ))
    );
    assert_eq!(nested, before_nested);

    let mut crossing = sample_store();
    crossing.pages.push(PageRow {
        id: "foreign-child",
        workspace_id: "ws-2",
        parent_id: Some("target-parent"),
    });
    let before_crossing = crossing.clone();
    assert_eq!(
        crossing.delete_page("target-parent", OWNER, Fault::None),
        Err(DeleteFailure::InvalidOperation(
            "Page deletion crosses workspace boundary"
        ))
    );
    assert_eq!(crossing, before_crossing);
}
