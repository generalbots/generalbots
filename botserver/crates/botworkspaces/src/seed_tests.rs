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

#[test]
fn product_ids_match_the_common_workspace_seed() {
    let s = scope(0x7000_0000_0000_0000_0000_0000_0000_0003);
    let (workspaces, pages, ..) = fixture_plan(&s);
    assert_eq!(
        [workspaces[0].id, pages[0].id, pages[1].id],
        [
            Uuid::from_u128(0xa0d535d8_7451_53f5_b0b1_f6ba308b7438),
            Uuid::from_u128(0xa8840b12_6d74_58d6_936b_80385c9942cd),
            Uuid::from_u128(0x012728fa_4590_5447_97d6_562f0bf3f842),
        ]
    );
}

#[test]
fn team_editor_and_comment_author_are_the_same_seeded_account() {
    let s = scope(0x7000_0000_0000_0000_0000_0000_0000_0003);
    let alice = Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0011);
    let (workspaces, _, members, _, comments, ..) = fixture_plan(&s);
    let team = workspaces[1].id;
    assert_ne!(s.user_id, alice);
    assert!(members.iter().any(|m| {
        m.workspace_id == team && m.role == "editor" && m.user_id == alice
            && m.id == seed_id(s.branch_id, "member:team:collaborator")
    }));
    assert!(comments.iter().any(|c| c.workspace_id == team && c.author_id == alice));

    let mut foreign_org = s;
    foreign_org.org_id = Uuid::from_u128(42);
    for other in [scope(42), foreign_org] {
        let (_, _, members, _, comments, ..) = fixture_plan(&other);
        assert!(members.iter().all(|m| m.user_id != alice));
        assert!(comments.iter().all(|c| c.author_id != alice));
    }
}

#[test]
fn missing_sample_editor_keeps_the_fixture_owner_only() {
    let s = scope(0x7000_0000_0000_0000_0000_0000_0000_0003);
    let full = fixture_plan(&s);
    let (workspaces, pages, members, versions, comments, templates, permissions) =
        fixture_plan_for_editor(&s, None);

    assert_eq!(workspaces.len(), 2);
    assert_eq!(members.len(), 2);
    for workspace in &workspaces {
        assert!(members.iter().any(|m| {
            m.workspace_id == workspace.id && m.role == "owner" && m.user_id == s.user_id
        }));
    }
    assert_eq!(pages.len(), 5);
    assert_eq!(pages[3].parent_id, Some(pages[2].id));
    assert_eq!(pages[4].parent_id, Some(pages[3].id));
    assert_eq!(versions[0].id, full.3[0].id);
    assert_eq!(templates[0].id, full.5[0].id);
    assert_eq!(comments.len(), 1);
    assert_eq!(comments[0].id, full.4[0].id);
    assert_eq!(comments[0].author_id, s.user_id);
    assert_eq!(permissions.len(), 1);
    assert_eq!(permissions[0].page_id, pages[2].id);
    assert_eq!(permissions[0].role, "owner");
    assert_eq!(permissions[0].permission, "edit");
    assert_eq!(full.6[0].role, "editor");
    assert_ne!(permissions[0].id, full.6[0].id);
    let rerun = fixture_plan_for_editor(&s, None);
    assert_eq!(permissions[0].id, rerun.6[0].id);
}
