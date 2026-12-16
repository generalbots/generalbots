//! Unit tests for the shared-sheet ACL projection (#3053, #4130).

use super::*;

fn row(kind: &str, grantee: &str, role: &str, principal: &str) -> PermissionRow {
    PermissionRow {
        grantee_type: kind.to_string(),
        grantee_id: grantee.to_string(),
        role: role.to_string(),
        principal_id: principal.to_string(),
    }
}

    const OWNER_ID: &str = "11111111-1111-1111-1111-111111111111";
    const CALLER_ID: &str = "22222222-2222-2222-2222-222222222222";

    #[test]
    fn an_explicit_commenter_grant_resolves_the_owner_namespace() {
        let rows = [
            row("user", "owner@example.com", "owner", OWNER_ID),
            row("user", "caller@example.com", "commenter", CALLER_ID),
        ];
        let access = project_access(&rows, CALLER_ID).expect("commenter resolves");
        assert_eq!(access.owner_id, OWNER_ID);
        assert_eq!(access.acl.get(CALLER_ID).map(String::as_str), Some("view"));
    }

    #[test]
    fn an_editor_grant_is_writable_and_a_viewer_is_not() {
        let base = row("user", "owner@example.com", "owner", OWNER_ID);
        let editor = [base.clone(), row("user", CALLER_ID, "editor", "")];
        let access = project_access(&editor, CALLER_ID).expect("editor resolves");
        assert_eq!(access.acl.get(CALLER_ID).map(String::as_str), Some("edit"));

        let viewer = [base, row("user", CALLER_ID, "viewer", "")];
        let access = project_access(&viewer, CALLER_ID).expect("viewer resolves");
        assert_eq!(access.acl.get(CALLER_ID).map(String::as_str), Some("view"));
    }

    #[test]
    fn a_missing_or_unresolved_grant_fails_closed() {
        let owner = [row("user", "owner@example.com", "owner", OWNER_ID)];
        assert!(project_access(&owner, CALLER_ID).is_none());
        assert!(project_access(&[], CALLER_ID).is_none());
        assert!(project_access(&[], "").is_none());

        let unknown = [
            row("user", "owner@example.com", "owner", OWNER_ID),
            row("user", CALLER_ID, "reader", ""),
        ];
        assert!(project_access(&unknown, CALLER_ID).is_none());
    }

    #[test]
    fn an_unresolved_owner_fails_closed() {
        let rows = [
            row("user", "owner@example.com", "owner", ""),
            row("user", CALLER_ID, "editor", ""),
        ];
        assert!(project_access(&rows, CALLER_ID).is_none());
    }

    #[test]
    fn a_group_grant_never_names_a_storage_owner() {
        let rows = [
            row("group", "team-a", "editor", ""),
            row("user", "owner@example.com", "owner", OWNER_ID),
        ];
        assert!(project_access(&rows, "team-a").is_none());
    }

    #[test]
    fn a_uuid_owner_grant_names_its_own_storage_namespace() {
        // `persist_share_grant` writes the owner row keyed by the platform user
        // id, so it never joins `users.email`; the UUID is the folder name.
        let rows = [
            row("user", OWNER_ID, "owner", ""),
            row("user", "caller@example.com", "editor", CALLER_ID),
        ];
        let access = project_access(&rows, CALLER_ID).expect("uuid owner resolves");
        assert_eq!(access.owner_id, OWNER_ID);
    }

    fn target_row(sheet_id: &str, role: &str, owner_grantee: &str, owner_principal: &str) -> SharedTargetRow {
        SharedTargetRow {
            sheet_id: sheet_id.to_string(),
            role: role.to_string(),
            owner_grantee: owner_grantee.to_string(),
            owner_principal: owner_principal.to_string(),
        }
    }

    #[test]
    fn the_shared_library_names_the_owner_and_projects_the_role() {
        let rows = [
            target_row("s1", "editor", "owner@example.com", OWNER_ID),
            target_row("s2", "commenter", "owner@example.com", OWNER_ID),
            target_row("s3", "owner", OWNER_ID, ""),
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
    fn the_shared_library_skips_the_callers_own_workbooks_and_unknown_roles() {
        let rows = [
            target_row("s1", "editor", CALLER_ID, ""),
            target_row("s2", "reader", OWNER_ID, ""),
            target_row("s3", "editor", "unresolved@example.com", ""),
        ];
        assert!(project_shared_targets(&rows, CALLER_ID).is_empty());
    }

