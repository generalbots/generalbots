//! Unit tests for the shared-sheet ACL projection (#3053, #4130, #3060).

use super::*;
use std::collections::HashMap;

fn row(kind: &str, grantee: &str, role: &str) -> PermissionRow {
    PermissionRow {
        grantee_type: kind.to_string(),
        grantee_id: grantee.to_string(),
        role: role.to_string(),
    }
}

const OWNER_ID: &str = "11111111-1111-1111-1111-111111111111";
const CALLER_ID: &str = "22222222-2222-2222-2222-222222222222";

fn aliases(values: &[&str]) -> Vec<String> {
    values.iter().map(|value| (*value).to_string()).collect()
}

#[test]
fn an_explicit_commenter_grant_resolves_the_owner_namespace() {
    let rows = [
        row("user", "owner@example.com", "owner"),
        row("user", "caller@example.com", "commenter"),
    ];
    let access = project_access(&rows, &aliases(&[CALLER_ID, "caller@example.com"]))
        .expect("commenter resolves");
    assert_eq!(access.owner_id, "owner@example.com");
    assert_eq!(access.acl.get(CALLER_ID).map(String::as_str), Some("view"));
}

#[test]
fn an_editor_grant_is_writable_and_a_viewer_is_not() {
    let base = row("user", "owner@example.com", "owner");
    let caller = aliases(&[CALLER_ID, "caller@example.com"]);
    let editor = [base.clone(), row("user", "caller@example.com", "editor")];
    let access = project_access(&editor, &caller).expect("editor resolves");
    assert_eq!(access.acl.get(CALLER_ID).map(String::as_str), Some("edit"));

    let viewer = [base, row("user", "caller@example.com", "viewer")];
    let access = project_access(&viewer, &caller).expect("viewer resolves");
    assert_eq!(access.acl.get(CALLER_ID).map(String::as_str), Some("view"));
}

#[test]
fn a_missing_or_unresolved_grant_fails_closed() {
    let owner = [row("user", "owner@example.com", "owner")];
    let caller = aliases(&[CALLER_ID, "caller@example.com"]);
    assert!(project_access(&owner, &caller).is_none());
    assert!(project_access(&[], &caller).is_none());
    assert!(project_access(&[], &aliases(&[""])).is_none());

    let unknown = [
        row("user", "owner@example.com", "owner"),
        row("user", "caller@example.com", "reader"),
    ];
    assert!(project_access(&unknown, &caller).is_none());
}

#[test]
fn an_owner_without_a_grantee_fails_closed() {
    let rows = [
        row("user", "", "owner"),
        row("user", "caller@example.com", "editor"),
    ];
    assert!(project_access(&rows, &aliases(&[CALLER_ID, "caller@example.com"])).is_none());
}

#[test]
fn a_group_grant_never_names_a_storage_owner() {
    let rows = [
        row("group", "team-a", "editor"),
        row("user", "owner@example.com", "owner"),
    ];
    assert!(project_access(&rows, &aliases(&["team-a"])).is_none());
}

#[test]
fn a_uuid_owner_grant_names_its_own_storage_namespace() {
    // `persist_share_grant` writes the owner row keyed by the platform user
    // id, so it never joins `users.email`; the UUID is the folder name.
    let rows = [
        row("user", OWNER_ID, "owner"),
        row("user", "caller@example.com", "editor"),
    ];
    let access = project_access(&rows, &aliases(&[CALLER_ID, "caller@example.com"]))
        .expect("uuid owner resolves");
    assert_eq!(access.owner_id, OWNER_ID);
    assert_eq!(access.owner_candidates, vec![OWNER_ID.to_string()]);
}

fn target_row(
    sheet_id: &str,
    role: &str,
    owner_grantee: &str,
    owner_principal: &str,
    owner_account: &str,
) -> SharedTargetRow {
    SharedTargetRow {
        sheet_id: sheet_id.to_string(),
        role: role.to_string(),
        owner_grantee: owner_grantee.to_string(),
        owner_principal: owner_principal.to_string(),
        owner_account: owner_account.to_string(),
    }
}

#[test]
fn the_shared_library_names_the_owner_and_projects_the_role() {
    let rows = [
        target_row("s1", "editor", "owner@example.com", OWNER_ID, ""),
        target_row("s2", "commenter", "owner@example.com", OWNER_ID, ""),
        target_row("s3", "owner", OWNER_ID, "", ""),
    ];
    let targets = project_shared_targets(&rows, CALLER_ID);
    assert_eq!(targets.len(), 2, "an ownership row is not a shared entry");
    assert_eq!(targets[0].sheet_id, "s1");
    assert_eq!(targets[0].owner_id, OWNER_ID);
    assert_eq!(targets[0].role, "edit");
    assert_eq!(targets[1].sheet_id, "s2");
    assert_eq!(targets[1].role, "view");
}

#[test]
fn shared_targets_keep_legacy_and_canonical_owner_candidates() {
    let legacy = "6b8fb250-cd9b-57c2-8d30-cb7939ba04a5";
    let canonical = "50f36b7a-a15f-5c1a-a34e-85258af4d548";
    let rows = [target_row("s1", "editor", "owner@example.com", legacy, canonical)];
    let targets = project_shared_targets(&rows, CALLER_ID);
    assert_eq!(targets.len(), 1);
    assert_eq!(
        targets[0].owner_candidates,
        vec![legacy.to_string(), canonical.to_string()]
    );
}

#[test]
fn the_shared_library_skips_the_callers_own_workbooks_and_unknown_roles() {
    let rows = [
        target_row("s1", "editor", CALLER_ID, "", ""),
        target_row("s2", "reader", OWNER_ID, "", ""),
        target_row("s3", "editor", "unresolved@example.com", "", ""),
    ];
    assert!(project_shared_targets(&rows, CALLER_ID).is_empty());
}

#[test]
fn cached_shared_access_keeps_the_workbook_owner() {
    let owner = "50f36b7a-a15f-5c1a-a34e-85258af4d548";
    let mut sheet = crate::types::Spreadsheet {
        id: "s1".to_string(),
        name: "Shared".to_string(),
        owner_id: owner.to_string(),
        worksheets: Vec::new(),
        created_at: chrono::Utc::now(),
        updated_at: chrono::Utc::now(),
        named_ranges: None,
        external_links: None,
        source_bucket: None,
        source_path: None,
        source_bytes: None,
        acl: HashMap::new(),
    };
    let access = SharedSheetAccess {
        owner_id: "6b8fb250-cd9b-57c2-8d30-cb7939ba04a5".to_string(),
        owner_candidates: vec![owner.to_string()],
        acl: HashMap::from([(CALLER_ID.to_string(), "edit".to_string())]),
    };
    apply_shared_access_to_cached(&mut sheet, CALLER_ID, &access);
    assert_eq!(sheet.owner_id, owner, "cache reuse must preserve the real owner id");
    assert_eq!(
        sheet.acl.get(CALLER_ID).map(String::as_str),
        Some("edit"),
        "cache reuse still projects the caller's live role"
    );
}
