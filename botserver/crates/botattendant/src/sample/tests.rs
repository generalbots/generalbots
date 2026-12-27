//! Offline checks for the deterministic Attendant sample fixture (#4727).

use super::data::{
    session_spec, AGENTS, ATTACHMENT, CANNED_RESPONSES, MESSAGES, SESSIONS, SUPPORT_QUEUE, TAGS,
    TRANSFER, WRAP_UP_CODES, WRAP_UP_RECORD,
};
use super::{sample_row_id, SeedOutcome, SAMPLE_BRANCH_ID};

#[test]
fn fixture_ids_are_deterministic_and_branch_scoped() {
    let first = sample_row_id(SAMPLE_BRANCH_ID, "attendant", "queue-support");
    let again = sample_row_id(SAMPLE_BRANCH_ID, "attendant", "queue-support");
    let other_branch = sample_row_id(uuid::Uuid::from_u128(1), "attendant", "queue-support");
    assert_eq!(first, again);
    assert_ne!(first, other_branch);
    assert_ne!(
        sample_row_id(SAMPLE_BRANCH_ID, "attendant", "agent-alice"),
        sample_row_id(SAMPLE_BRANCH_ID, "attendant", "agent-bob")
    );
}

#[test]
fn sample_surface_covers_the_three_mvp_use_cases() {
    assert_eq!(SUPPORT_QUEUE.name, "Support");
    assert_eq!(
        AGENTS.iter().filter(|agent| agent.status == "online").count(),
        2
    );
    assert!(SESSIONS.iter().any(|session| session.status == "waiting"));
    assert!(SESSIONS.iter().any(|session| session.status == "active"));
    assert!(SESSIONS.iter().any(|session| session.status == "ended"));
    assert!(session_spec("active-billing").is_some());
    assert!(MESSAGES.iter().any(|message| message.session_key == "active-billing"));
    assert!(MESSAGES.iter().any(|message| message.is_internal));
    assert!(!ATTACHMENT.name.is_empty() && !ATTACHMENT.data.is_empty());
    assert_eq!(TRANSFER.session_key, "active-billing");
    assert!(TAGS.iter().any(|tag| tag.name == "Billing"));
    assert!(!CANNED_RESPONSES.is_empty());
    assert!(WRAP_UP_CODES.iter().any(|code| code.code == "resolved"));
    assert_eq!(WRAP_UP_RECORD.session_key, "ended-technical");
}

#[test]
fn fixture_values_are_synthetic_and_free_of_secrets() {
    let mut values = vec![
        SUPPORT_QUEUE.description,
        TRANSFER.reason,
        TRANSFER.notes,
        WRAP_UP_RECORD.notes,
    ];
    for agent in AGENTS {
        values.push(agent.key);
        values.push(agent.status_message);
    }
    for session in SESSIONS {
        assert!(session.customer_name.starts_with("Sample"));
        assert!(session.customer_email.ends_with("@sample.com"));
        values.push(session.subject);
        values.push(session.initial_message);
    }
    for message in MESSAGES {
        values.push(message.content);
    }
    for canned in CANNED_RESPONSES {
        values.push(canned.title);
        values.push(canned.content);
    }
    for tag in TAGS {
        values.push(tag.name);
        values.push(tag.description);
    }
    for code in WRAP_UP_CODES {
        values.push(code.name);
        values.push(code.description);
    }
    let joined = values.join(" ").to_ascii_lowercase();
    for forbidden in ["password", "secret", "api_key", "bearer ", "sk-", "sk_live"] {
        assert!(!joined.contains(forbidden), "fixture must not contain {forbidden}");
    }
}

#[test]
fn outcome_counts_are_additive() {
    let outcome = SeedOutcome {
        queues_inserted: 1,
        agents_inserted: 2,
        queue_agents_inserted: 2,
        ..SeedOutcome::default()
    };
    assert_eq!(outcome.total_inserted(), 5);
}
