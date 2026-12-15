use super::*;
use chrono::{DateTime, TimeZone};

fn now() -> DateTime<ChronoUtc> {
    ChronoUtc
        .with_ymd_and_hms(2026, 12, 15, 12, 0, 0)
        .single()
        .expect("valid timestamp")
}

fn ticket(created_at: DateTime<ChronoUtc>, response_met: bool) -> SupportTicket {
    SupportTicket {
        id: Uuid::new_v4(),
        org_id: Uuid::nil(),
        bot_id: Uuid::nil(),
        ticket_number: "T-1".to_string(),
        subject: "Example".to_string(),
        description: None,
        status: "open".to_string(),
        priority: "medium".to_string(),
        category: None,
        source: "web".to_string(),
        requester_id: None,
        requester_email: None,
        requester_name: None,
        assignee_id: None,
        team_id: None,
        due_date: None,
        first_response_at: response_met.then_some(created_at),
        resolved_at: None,
        closed_at: None,
        satisfaction_rating: None,
        tags: Vec::new(),
        custom_fields: serde_json::Value::Null,
        created_at,
        updated_at: created_at,
        branch_id: None,
        record_type: "ticket".to_string(),
    }
}

#[test]
fn both_targets_use_exact_deadline_and_risk_boundaries() {
    let clock = now();
    for (response_met, hours, kind) in [(false, 8, "response"), (true, 72, "resolution")] {
        for (seconds, expected, label) in [
            (1, SlaState::AtRisk, "tickets-queue-under-minute-left"),
            (45, SlaState::AtRisk, "tickets-queue-under-minute-left"),
            (0, SlaState::AtRisk, "tickets-queue-due-now"),
            (-1, SlaState::Breached, "tickets-queue-under-minute-late"),
            (14_400, SlaState::AtRisk, "4h 00m"),
            (14_401, SlaState::OnTrack, "4h 00m"),
        ] {
            let deadline = clock + Duration::seconds(seconds);
            let ticket = ticket(deadline - Duration::hours(hours), response_met);
            let entry = queue_entry(&ticket, &[], clock);
            assert_eq!(entry.state, expected, "{kind} {seconds}s");
            assert_eq!(entry.kind, kind);
            assert_eq!(entry.deadline, deadline);
            let html = render_entry(&entry, true);
            assert!(html.contains(label));
            assert!(html.contains(&format!("datetime=\"{}\"", deadline.to_rfc3339())));
            assert!(!html.contains("−0m"));
        }
    }
}

#[test]
fn override_sort_order_counts_and_visibility_match_the_active_targets() {
    let clock = now();
    let created = clock - Duration::hours(1);
    let mut later = ticket(created, true);
    later.due_date = Some(clock + Duration::hours(4) + Duration::seconds(1));
    let mut risk = ticket(created, true);
    risk.due_date = Some(clock + Duration::seconds(45));
    let mut late = ticket(created, false);
    late.due_date = Some(clock - Duration::seconds(1));
    let ids = [late.id, risk.id, later.id];

    let entries = ordered_entries(&[later, late, risk], &[], clock);
    assert_eq!(entries[0].kind, "resolution");
    assert!(entries.iter().map(|entry| entry.id).eq(ids));
    let html = render_queue(&entries, "at_risk");
    for state in ["breached", "at_risk", "on_track"] {
        let selected = state == "at_risk";
        assert!(html.contains(&format!(
            "data-scope=\"{state}\" aria-pressed=\"{selected}\"><strong>1</strong>"
        )));
    }
    for (row, id) in html.split("<li ").skip(1).zip(ids) {
        let header = row.split_once('>').expect("row opening tag").0;
        assert!(header.contains(&id.to_string()));
        assert_eq!(header.ends_with(" hidden"), id != ids[1]);
    }
}
