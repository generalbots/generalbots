//! Permission and shape contract tests for the Related model.

use super::*;
use uuid::Uuid;

fn user() -> Uuid {
    Uuid::new_v4()
}

#[test]
fn private_goal_is_only_readable_by_its_owner() {
    let owner = user();
    let other = user();
    let visibility = "private";
    let owner_caller = Caller::for_tenant(Some(owner), Some(user()), false);
    let other_caller = Caller::for_tenant(Some(other), Some(user()), false);
    let admin_caller = Caller::for_tenant(Some(other), Some(user()), true);
    let anonymous = Caller::anonymous();

    assert!(can_read_goal(&owner_caller, owner, visibility));
    assert!(!can_read_goal(&other_caller, owner, visibility));
    assert!(!can_read_goal(&admin_caller, owner, visibility));
    assert!(!can_read_goal(&admin_caller, owner, "Private"));
    assert!(!can_read_goal(&other_caller, owner, "unknown"));
    assert!(!can_read_goal(&anonymous, owner, visibility));
}

#[test]
fn organization_goal_visibility_is_shared_inside_the_tenant() {
    let owner = user();
    let colleague = user();
    let caller = Caller::for_tenant(Some(colleague), Some(user()), false);
    assert!(can_read_goal(&caller, owner, "organization"));
    assert!(can_read_goal(&caller, owner, "public"));
}

#[test]
fn tenant_scope_refuses_another_organization() {
    let org_a = user();
    let org_b = user();
    let caller = Caller::for_tenant(Some(user()), Some(org_a), false);
    assert!(can_read_org(&caller, org_a));
    assert!(!can_read_org(&caller, org_b));
    let anonymous = Caller::anonymous();
    assert!(can_read_org(&anonymous, Uuid::nil()));
    assert!(!can_read_org(&anonymous, org_b));
}

#[test]
fn rows_are_deduplicated_and_never_point_at_the_subject() {
    let subject = EntityRef::new(LinkKind::Contact, "contact-1").expect("valid");
    let mut panel = RelatedPanel::new(&subject, "Ada Lovelace");
    panel.push(LinkRow::new(LinkKind::Goal, "goal-1", "Grow revenue", "owner"));
    panel.push(LinkRow::new(LinkKind::Goal, "goal-1", "Grow revenue", "explicit"));
    panel.push(LinkRow::new(LinkKind::Contact, "contact-1", "Ada", "self"));
    panel.push(LinkRow::new(LinkKind::Task, "task-1", "Follow up", "assignee"));

    let panel = panel.finish();
    assert_eq!(panel.counts.get("goal"), Some(&1));
    assert_eq!(panel.counts.get("task"), Some(&1));
    assert_eq!(panel.rows.len(), 2);
    assert!(panel.rows.iter().all(|row| row.link != panel.subject));
}

#[test]
fn empty_title_falls_back_to_the_kind() {
    let row = LinkRow::new(LinkKind::Ticket, "T-1", "   ", "contact");
    assert_eq!(row.title, "ticket");
    assert_eq!(row.link, "gb://ticket/T-1");
    assert_eq!(row.app, "tickets");
}

#[test]
fn unavailable_subject_reveals_nothing() {
    let reference = EntityRef::new(LinkKind::Goal, "goal-secret").expect("valid");
    let panel = RelatedPanel::unavailable(&reference);
    assert!(!panel.found);
    assert!(panel.title.is_none());
    assert!(panel.rows.is_empty());
    assert_eq!(panel.subject, "gb://goal/goal-secret");
}

#[test]
fn counts_are_per_kind_and_sorted_rows_are_stable() {
    let subject = EntityRef::new(LinkKind::Contact, "c-1").expect("valid");
    let mut panel = RelatedPanel::new(&subject, "Contact");
    for (kind, id, title) in [
        (LinkKind::Task, "t-2", "Beta"),
        (LinkKind::Task, "t-1", "Alpha"),
        (LinkKind::Deal, "d-1", "Deal"),
    ] {
        panel.push(LinkRow::new(kind, id, title, "explicit"));
    }
    let panel = panel.finish();
    assert_eq!(panel.counts.get("task"), Some(&2));
    assert_eq!(panel.counts.get("deal"), Some(&1));
    let ids: Vec<&str> = panel.rows.iter().map(|row| row.id.as_str()).collect();
    assert_eq!(ids, vec!["d-1", "t-1", "t-2"]);
}
