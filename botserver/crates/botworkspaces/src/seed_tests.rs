//! Offline contract for the Workspace MVP fixture (#4790).
use super::*;

fn scope(branch: u128) -> WorkspaceSeedScope {
    WorkspaceSeedScope {
        org_id: Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0002),
        branch_id: Uuid::from_u128(branch),
        bot_id: Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0004),
        user_id: Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0010),
    }
}

#[test]
fn ids_are_deterministic_for_a_branch_and_differ_across_branches() {
    let first = seed_id(Uuid::from_u128(0x100), "workspace:team");
    let again = seed_id(Uuid::from_u128(0x100), "workspace:team");
    let other = seed_id(Uuid::from_u128(0x200), "workspace:team");
    assert_eq!(first, again);
    assert_ne!(first, other);
    assert!(!first.is_nil());
}

#[test]
fn fixture_has_two_workspaces_nested_pages_blocks_and_collaboration_rows() {
    let s = scope(0x7000_0000_0000_0000_0000_0000_0000_0003);
    let (workspaces, pages, members, versions, comments, templates, permissions) =
        fixture_plan(&s);

    assert_eq!(workspaces.len(), 2);
    assert!(workspaces.iter().any(|w| w.name == "Product Workspace"));
    assert!(workspaces.iter().any(|w| w.name == "Team Workspace"));

    let home = pages
        .iter()
        .find(|p| p.title == "Home" && p.workspace_id == workspaces[0].id)
        .expect("welcome Home page exists");
    assert!(home.content.as_array().is_some_and(|b| !b.is_empty()));
    assert_eq!(home.properties.get("welcome"), Some(&serde_json::json!(true)));

    let plan = pages
        .iter()
        .find(|p| p.title == "Release Plan")
        .expect("root team page");
    let checklist = pages
        .iter()
        .find(|p| p.title == "Launch Checklist")
        .expect("nested child page");
    let notes = pages
        .iter()
        .find(|p| p.title == "Launch Notes")
        .expect("nested grandchild page");
    assert_eq!(plan.parent_id, None);
    assert_eq!(checklist.parent_id, Some(plan.id));
    assert_eq!(notes.parent_id, Some(checklist.id));
    for page in [plan, checklist, notes] {
        assert!(page.content.as_array().is_some_and(|b| !b.is_empty()));
    }

    assert!(members.iter().any(|m| m.role == "owner" && m.workspace_id == workspaces[0].id));
    assert!(members.iter().any(|m| m.role == "editor" && m.workspace_id == workspaces[1].id));
    assert!(versions.iter().any(|v| v.version_number == 1 && v.page_id == plan.id));
    assert!(comments.iter().any(|c| c.page_id == plan.id && !c.content.is_empty()));
    assert!(templates.iter().any(|t| t.name == "Meeting Notes"
        && t.content.as_array().is_some_and(|b| !b.is_empty())));
    assert!(permissions.iter().any(|p| p.page_id == plan.id && p.permission == "edit"));
}

#[test]
fn fixture_is_stable_and_contains_no_pointer_to_the_nil_scope() {
    let s = scope(0x7000_0000_0000_0000_0000_0000_0000_0003);
    let (workspaces, pages, members, versions, comments, templates, permissions) =
        fixture_plan(&s);
    let (workspaces2, pages2, members2, versions2, comments2, templates2, permissions2) =
        fixture_plan(&s);
    assert_eq!(workspaces[1].id, workspaces2[1].id);
    assert_eq!(pages[2].id, pages2[2].id);
    assert_eq!(members[2].id, members2[2].id);
    assert_eq!(versions[0].id, versions2[0].id);
    assert_eq!(comments[0].id, comments2[0].id);
    assert_eq!(templates[0].id, templates2[0].id);
    assert_eq!(permissions[0].id, permissions2[0].id);

    for id in [
        workspaces[0].id,
        workspaces[1].id,
        pages[0].id,
        pages[2].id,
        members[0].id,
        versions[0].id,
        comments[0].id,
        templates[0].id,
        permissions[0].id,
    ] {
        assert!(!id.is_nil());
    }
}
