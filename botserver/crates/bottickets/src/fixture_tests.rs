use super::*;

#[test]
fn fixture_ids_are_deterministic_and_branch_scoped() {
    let branch = Uuid::new_v4();
    let other = Uuid::new_v4();
    assert_eq!(stable_id(branch, "ticket-1"), stable_id(branch, "ticket-1"));
    assert_ne!(stable_id(branch, "ticket-1"), stable_id(branch, "ticket-2"));
    assert_ne!(stable_id(branch, "ticket-1"), stable_id(other, "ticket-1"));
    let id = stable_id(branch, "ticket-1");
    let bytes = id.as_bytes();
    assert_eq!(bytes[6] & 0xf0, 0x50, "UUID carries the stable version bits");
    assert_eq!(bytes[8] & 0xc0, 0x80, "UUID carries the RFC 4122 variant bits");
}

#[test]
fn fixture_ticket_numbers_include_the_branch_suffix_and_are_stable() {
    let branch = Uuid::new_v4();
    let other = Uuid::new_v4();
    let first = fixture_ticket_number(branch, 1);
    assert_eq!(first, fixture_ticket_number(branch, 1));
    assert!(first.starts_with("MVP-"));
    assert!(first.ends_with("-001"));
    assert_ne!(first, fixture_ticket_number(other, 1));
    assert_ne!(first, fixture_ticket_number(branch, 2));
    assert_eq!(branch_code(branch).len(), 8);
}

#[test]
fn fixture_data_covers_the_mvp_workflow() {
    let statuses: Vec<&str> = FIXTURE_TICKETS.iter().map(|ticket| ticket.status).collect();
    assert!(statuses.contains(&"open"));
    assert!(statuses.contains(&"pending"));
    assert!(statuses.contains(&"in_progress"));
    let keys: Vec<&str> = FIXTURE_TICKETS.iter().map(|ticket| ticket.key).collect();
    let unique: std::collections::HashSet<_> = keys.iter().collect();
    assert_eq!(keys.len(), unique.len());
    for ticket in &FIXTURE_TICKETS {
        assert!(!ticket.subject.trim().is_empty());
        assert!(!ticket.requester_email.trim().is_empty());
        assert!(PRIORITIES.contains(&ticket.priority));
        assert!(STATUSES.contains(&ticket.status));
    }
}
