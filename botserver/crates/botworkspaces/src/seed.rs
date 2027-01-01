//! Deterministic, branch-scoped Workspace MVP fixture (#4790).
//!
//! The seed is safe to rerun: identities are UUIDv5 values derived from the
//! branch id, inserts are conflict-guarded, and existing user edits are kept.
//! It writes only rows under the supplied sample scope (org/branch/bot/user).

use super::*;

const FIXTURE_NAMESPACE: Uuid = Uuid::from_u128(0x4790_0000_0000_4000_8000_0000_0000_0001);

#[derive(Debug, Clone, Copy)]
pub struct WorkspaceSeedScope {
    pub org_id: Uuid,
    pub branch_id: Uuid,
    pub bot_id: Uuid,
    pub user_id: Uuid,
}

#[derive(Debug, Clone)]
pub struct SeedWorkspace {
    pub id: Uuid,
    pub name: &'static str,
    pub description: &'static str,
    pub icon: &'static str,
}

#[derive(Debug, Clone)]
pub struct SeedPage {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub parent_id: Option<Uuid>,
    pub title: &'static str,
    pub icon: &'static str,
    pub position: i32,
    pub content: serde_json::Value,
    pub properties: serde_json::Value,
    pub is_public: bool,
    pub public_edit: bool,
}

#[derive(Debug, Clone)]
pub struct SeedMember {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub user_id: Uuid,
    pub role: &'static str,
}

#[derive(Debug, Clone)]
pub struct SeedVersion {
    pub id: Uuid,
    pub page_id: Uuid,
    pub version_number: i32,
    pub title: &'static str,
    pub content: serde_json::Value,
    pub summary: &'static str,
}

#[derive(Debug, Clone)]
pub struct SeedComment {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub page_id: Uuid,
    pub author_id: Uuid,
    pub content: &'static str,
}

#[derive(Debug, Clone)]
pub struct SeedTemplate {
    pub id: Uuid,
    pub name: &'static str,
    pub description: &'static str,
    pub category: &'static str,
    pub icon: &'static str,
    pub content: serde_json::Value,
}

#[derive(Debug, Clone)]
pub struct SeedPermission {
    pub id: Uuid,
    pub page_id: Uuid,
    pub role: &'static str,
    pub permission: &'static str,
}

pub fn seed_id(branch_id: Uuid, key: &str) -> Uuid {
    Uuid::new_v5(&FIXTURE_NAMESPACE, format!("{branch_id}:{key}").as_bytes())
}

// botsampledata::sample may provision Alice when the account quota permits.
// Never attach that account to an unrelated branch or organization.
const SAMPLE_ORG: Uuid = Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0002);

pub(crate) fn sample_editor(scope: &WorkspaceSeedScope) -> Option<Uuid> {
    let sample_branch = Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0003);
    let alice = Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0011);
    (scope.org_id == SAMPLE_ORG && scope.branch_id == sample_branch && scope.user_id != alice)
        .then_some(alice)
}

fn rich_blocks() -> serde_json::Value {
    serde_json::json!([
        {"type": "heading1", "content": "Release Plan"},
        {"type": "callout", "content": "Align product, engineering and support on the release scope and dates."},
        {"type": "heading2", "content": "Milestones"},
        {"type": "bullet", "content": "Freeze scope and confirm owners."},
        {"type": "bullet", "content": "Verify the launch checklist with support."},
        {"type": "checklist", "content": {"type": "checklist", "items": [
            {"id": "11111111-1111-4111-8111-111111111111", "text": "Draft release notes", "checked": true},
            {"id": "11111111-1111-4111-8111-111111111112", "text": "Schedule enablement session", "checked": false}
        ]}}
    ])
}

fn child_blocks() -> serde_json::Value {
    serde_json::json!([
        {"type": "heading2", "content": "Launch Checklist"},
        {"type": "text", "content": "Confirm each item before announcing the release."},
        {"type": "checklist", "content": {"type": "checklist", "items": [
            {"id": "22222222-2222-4222-8222-222222222221", "text": "Support macros updated", "checked": true},
            {"id": "22222222-2222-4222-8222-222222222222", "text": "Monitoring dashboard reviewed", "checked": false}
        ]}},
        {"type": "quote", "content": "Keep the checklist short and actionable."}
    ])
}

fn notes_blocks() -> serde_json::Value {
    serde_json::json!([
        {"type": "heading2", "content": "Launch Notes"},
        {"type": "text", "content": "Capture decisions and follow-ups while the launch runs."},
        {"type": "code", "content": {"type": "code", "code": "status: ready\nowner: product", "language": "text"}}
    ])
}

fn roadmap_blocks() -> serde_json::Value {
    serde_json::json!([
        {"type": "heading1", "content": "Roadmap"},
        {"type": "callout", "content": "Now, next and later for the shared product workspace."},
        {"type": "heading2", "content": "Now"},
        {"type": "bullet", "content": "Workspace pages, comments, templates and versions."},
        {"type": "heading2", "content": "Next"},
        {"type": "bullet", "content": "Team launch checklist and release notes."}
    ])
}

pub(crate) fn welcome_blocks() -> serde_json::Value {
    serde_json::json!([
        {"type": "heading1", "content": "Organization Home"},
        {"type": "callout", "content": "Pinned apps, policies, knowledge search, recent XRM intelligence and quick actions in one editable Workspace page."},
        {"type": "heading2", "content": "Pinned apps"},
        {"type": "bullet", "content": "XRM — customer records, deals and historical intelligence"},
        {"type": "bullet", "content": "People — directory, teams and profiles"},
        {"type": "bullet", "content": "Campaigns — audiences, templates and approvals"},
        {"type": "bullet", "content": "Products — catalog and services"},
        {"type": "bullet", "content": "Tasks / Projects — deadlines, assignments and delivery plans"},
        {"type": "bullet", "content": "Docs — collaborative policies and handbooks, with versions and review"},
        {"type": "bullet", "content": "KB / Research — cited answers and research findings"},
        {"type": "bullet", "content": "Mail, Calendar and Settings — communication and workspace administration"},
        {"type": "heading2", "content": "Policies & handbook"},
        {"type": "bullet", "content": "Security policy — open in Docs"},
        {"type": "bullet", "content": "Privacy policy — open in Docs"},
        {"type": "bullet", "content": "People handbook — open in Docs / KB"},
        {"type": "heading2", "content": "Knowledge search"},
        {"type": "text", "content": "Search KB, FAQs and Research from the Workspace home. Results show citations and remain permission-aware; confidential content is never returned."},
        {"type": "heading2", "content": "Recent XRM intelligence"},
        {"type": "text", "content": "Recent XRM activities and deals appear on the Workspace home only for users allowed to open XRM."},
        {"type": "heading2", "content": "Quick actions"},
        {"type": "bullet", "content": "New lead — open XRM"},
        {"type": "bullet", "content": "Create campaign — open Campaigns"},
        {"type": "bullet", "content": "Latest reports — open Analytics"},
        {"type": "heading2", "content": "Pinned folders"},
        {"type": "bullet", "content": "Proposals archive, Contracts, Policies and Templates — open in Drive"}
    ])
}

pub(crate) fn welcome_properties() -> serde_json::Value {
    serde_json::json!({"layout": "magazine", "welcome": true, "org_home": true, "show_on_desktop": true})
}

fn template_blocks() -> serde_json::Value {
    serde_json::json!([
        {"type": "heading1", "content": "Meeting notes"},
        {"type": "text", "content": "Date and attendees"},
        {"type": "heading2", "content": "Agenda"},
        {"type": "bullet", "content": ""},
        {"type": "heading2", "content": "Decisions"},
        {"type": "bullet", "content": ""},
        {"type": "heading2", "content": "Action items"},
        {"type": "checklist", "content": {"type": "checklist", "items": []}}
    ])
}

pub type WorkspaceFixturePlan = (
    Vec<SeedWorkspace>,
    Vec<SeedPage>,
    Vec<SeedMember>,
    Vec<SeedVersion>,
    Vec<SeedComment>,
    Vec<SeedTemplate>,
    Vec<SeedPermission>,
);

/// Full fixture for offline planning. The database writer checks availability first.
pub fn fixture_plan(scope: &WorkspaceSeedScope) -> WorkspaceFixturePlan {
    fixture_plan_for_editor(scope, sample_editor(scope))
}

pub(crate) fn fixture_plan_for_editor(
    scope: &WorkspaceSeedScope,
    editor: Option<Uuid>,
) -> WorkspaceFixturePlan {
    let branch = scope.branch_id;
    let product_id = seed_id(branch, "workspace:product");
    let team_id = seed_id(branch, "workspace:team");
    let home_id = seed_id(branch, "page:product:home");
    let roadmap_id = seed_id(branch, "page:product:roadmap");
    let plan_id = seed_id(branch, "page:team:release-plan");
    let checklist_id = seed_id(branch, "page:team:launch-checklist");
    let notes_id = seed_id(branch, "page:team:launch-notes");
    let collaborator = if scope.org_id == SAMPLE_ORG {
        sample_editor(scope).filter(|id| Some(*id) == editor)
    } else {
        Some(seed_id(branch, "member:collaborator"))
    };

    let workspaces = vec![
        SeedWorkspace {
            id: product_id,
            name: "Product Workspace",
            description: "Shared product documentation and welcome home",
            icon: "🚀",
        },
        SeedWorkspace {
            id: team_id,
            name: "Team Workspace",
            description: "Release planning, checklists and meeting notes",
            icon: "🧭",
        },
    ];

    let pages = vec![
        SeedPage {
            id: home_id,
            workspace_id: product_id,
            parent_id: None,
            title: "Home",
            icon: "🏠",
            position: 0,
            content: welcome_blocks(),
            properties: welcome_properties(),
            is_public: false,
            public_edit: false,
        },
        SeedPage {
            id: roadmap_id,
            workspace_id: product_id,
            parent_id: None,
            title: "Roadmap",
            icon: "🗺️",
            position: 1,
            content: roadmap_blocks(),
            properties: serde_json::json!({}),
            is_public: false,
            public_edit: false,
        },
        SeedPage {
            id: plan_id,
            workspace_id: team_id,
            parent_id: None,
            title: "Release Plan",
            icon: "📄",
            position: 0,
            content: rich_blocks(),
            properties: serde_json::json!({}),
            is_public: false,
            public_edit: false,
        },
        SeedPage {
            id: checklist_id,
            workspace_id: team_id,
            parent_id: Some(plan_id),
            title: "Launch Checklist",
            icon: "📄",
            position: 0,
            content: child_blocks(),
            properties: serde_json::json!({}),
            is_public: false,
            public_edit: false,
        },
        SeedPage {
            id: notes_id,
            workspace_id: team_id,
            parent_id: Some(checklist_id),
            title: "Launch Notes",
            icon: "📄",
            position: 0,
            content: notes_blocks(),
            properties: serde_json::json!({}),
            is_public: false,
            public_edit: false,
        },
    ];

    let mut members = vec![
        SeedMember {
            id: seed_id(branch, "member:product:owner"),
            workspace_id: product_id,
            user_id: scope.user_id,
            role: "owner",
        },
        SeedMember {
            id: seed_id(branch, "member:team:owner"),
            workspace_id: team_id,
            user_id: scope.user_id,
            role: "owner",
        },
    ];
    if let Some(user_id) = collaborator {
        members.push(SeedMember {
            id: seed_id(branch, "member:team:collaborator"),
            workspace_id: team_id,
            user_id,
            role: "editor",
        });
    }

    let versions = vec![SeedVersion {
        id: seed_id(branch, "version:team:release-plan:1"),
        page_id: plan_id,
        version_number: 1,
        title: "Release Plan",
        content: rich_blocks(),
        summary: "Initial release plan",
    }];

    let comments = vec![SeedComment {
        id: seed_id(branch, "comment:team:release-plan:1"),
        workspace_id: team_id,
        page_id: plan_id,
        author_id: collaborator.unwrap_or(scope.user_id),
        content: "Please review the launch checklist before we announce the release.",
    }];

    let templates = vec![SeedTemplate {
        id: seed_id(branch, "template:meeting-notes"),
        name: "Meeting Notes",
        description: "Agenda, decisions and action items",
        category: "meeting",
        icon: "📝",
        content: template_blocks(),
    }];

    // Owners already have edit access. A distinct key permits a later quota
    // increase without colliding with the owner-only fixture on rerun.
    let role = if collaborator.is_some() {
        "editor"
    } else {
        "owner"
    };
    let permissions = vec![SeedPermission {
        id: seed_id(branch, &format!("permission:team:release-plan:{role}")),
        page_id: plan_id,
        role,
        permission: "edit",
    }];

    (
        workspaces,
        pages,
        members,
        versions,
        comments,
        templates,
        permissions,
    )
}
