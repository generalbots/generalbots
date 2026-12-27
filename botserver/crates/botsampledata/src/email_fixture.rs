//! Deterministic fixture data for the sample Mail mailbox (#4752).

use serde_json::{json, Value};
use uuid::Uuid;

const DEMO_EMAIL: &str = "demo@generalbots.local";
const FIXTURE_NAMESPACE: Uuid = Uuid::from_u128(0x7000_2026_4752_0000_0000_0000_0000_0000);

pub(super) fn fixture_id(user_id: Uuid, key: &str) -> Uuid {
    Uuid::new_v5(
        &FIXTURE_NAMESPACE,
        format!("{user_id}:{key}").as_bytes(),
    )
}

pub(super) struct FixtureMessage {
    pub key: &'static str,
    pub subject: &'static str,
    pub from_address: &'static str,
    pub to_addresses: &'static str,
    pub body: &'static str,
    pub folder: &'static str,
    pub is_read: bool,
    pub is_flagged: bool,
    pub days_ago: i32,
    pub uid: i64,
    pub attachment: Option<(&'static str, &'static str, &'static str)>,
}

pub(super) const MESSAGES: &[FixtureMessage] = &[
    FixtureMessage {
        key: "welcome",
        subject: "Welcome to General Bots",
        from_address: "alice@sample.com",
        to_addresses: DEMO_EMAIL,
        body: "Hello! Glad you joined the platform.",
        folder: "INBOX",
        is_read: false,
        is_flagged: false,
        days_ago: 0,
        uid: -475201,
        attachment: None,
    },
    FixtureMessage {
        key: "invoice",
        subject: "Your invoice INV-2026-0001",
        from_address: "billing@sample1.example.com",
        to_addresses: DEMO_EMAIL,
        body: "Your invoice is ready.",
        folder: "INBOX",
        is_read: false,
        is_flagged: true,
        days_ago: 1,
        uid: -475202,
        attachment: None,
    },
    FixtureMessage {
        key: "sprint",
        subject: "Sprint planning invite",
        from_address: "calendar@generalbots.local",
        to_addresses: DEMO_EMAIL,
        body: "Join us for sprint planning.",
        folder: "INBOX",
        is_read: true,
        is_flagged: false,
        days_ago: 2,
        uid: -475203,
        attachment: None,
    },
    FixtureMessage {
        key: "quarterly",
        subject: "Quarterly report ready",
        from_address: "reports@generalbots.local",
        to_addresses: DEMO_EMAIL,
        body: "Q3 summary is available. The summary file is attached.",
        folder: "INBOX",
        is_read: false,
        is_flagged: false,
        days_ago: 3,
        uid: -475204,
        attachment: Some((
            "Q3-summary.txt",
            "text/plain",
            "Quarterly summary fixture. No external data.\n",
        )),
    },
    FixtureMessage {
        key: "kickoff",
        subject: "Project kickoff notes",
        from_address: "bruno@sample.com",
        to_addresses: DEMO_EMAIL,
        body: "Notes from the project kickoff meeting.",
        folder: "Work",
        is_read: true,
        is_flagged: false,
        days_ago: 4,
        uid: -475205,
        attachment: None,
    },
    FixtureMessage {
        key: "receipt",
        subject: "Receipt for office supplies",
        from_address: "finance@sample1.example.com",
        to_addresses: DEMO_EMAIL,
        body: "The receipt is attached for your records.",
        folder: "Finance",
        is_read: false,
        is_flagged: false,
        days_ago: 5,
        uid: -475206,
        attachment: Some((
            "receipt-2026-01.txt",
            "text/plain",
            "Office supplies receipt fixture.\n",
        )),
    },
    FixtureMessage {
        key: "sent_followup",
        subject: "Re: Q3 planning follow-up",
        from_address: DEMO_EMAIL,
        to_addresses: "alice@sample.com",
        body: "Thanks Alice, I will review the Q3 report and reply with next steps.",
        folder: "Sent",
        is_read: true,
        is_flagged: false,
        days_ago: 1,
        uid: -475207,
        attachment: None,
    },
    FixtureMessage {
        key: "archive_update",
        subject: "Older project update",
        from_address: "project@generalbots.local",
        to_addresses: DEMO_EMAIL,
        body: "An archived project update for reference.",
        folder: "archive",
        is_read: true,
        is_flagged: false,
        days_ago: 9,
        uid: -475208,
        attachment: None,
    },
];

pub(super) struct LabelFixture {
    pub name: &'static str,
    pub color: &'static str,
    pub messages: &'static [&'static str],
}

pub(super) const LABELS: &[LabelFixture] = &[
    LabelFixture {
        name: "Work",
        color: "#3b82f6",
        messages: &["sprint", "kickoff", "sent_followup"],
    },
    LabelFixture {
        name: "Finance",
        color: "#f59e0b",
        messages: &["invoice", "receipt", "quarterly"],
    },
    LabelFixture {
        name: "Personal",
        color: "#22c55e",
        messages: &["welcome"],
    },
];

pub(super) fn message_flags(message: &FixtureMessage) -> Value {
    match message.attachment {
        Some((filename, mime, content)) => json!({
            "imap_flags": [],
            "local_attachments": [{
                "filename": filename,
                "mime": mime,
                "content": content
            }]
        }),
        None => json!([]),
    }
}

#[cfg(test)]
mod tests {
    use super::{fixture_id, MESSAGES, LABELS};
    use crate::sample::SAMPLE_USER_ID;
    use std::collections::HashSet;

    #[test]
    fn fixture_ids_are_deterministic_and_unique() {
        let first = fixture_id(SAMPLE_USER_ID, "message:welcome");
        let again = fixture_id(SAMPLE_USER_ID, "message:welcome");
        assert_eq!(first, again);
        assert_ne!(first, fixture_id(SAMPLE_USER_ID, "message:invoice"));
        let mut seen = HashSet::new();
        assert!(seen.insert(first));
    }

    #[test]
    fn fixture_ids_are_isolated_per_sample_user() {
        let alice_id = fixture_id(
            uuid::Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0011),
            "message:welcome",
        );
        let bob_id = fixture_id(
            uuid::Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0012),
            "message:welcome",
        );
        let owner_id = fixture_id(SAMPLE_USER_ID, "message:welcome");
        assert_ne!(alice_id, bob_id);
        assert_ne!(alice_id, owner_id);
        assert_ne!(bob_id, owner_id);
        assert_eq!(
            alice_id,
            fixture_id(
                uuid::Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0011),
                "message:welcome",
            )
        );
    }

    #[test]
    fn fixture_covers_mailbox_views_and_attachments() {
        let folders: HashSet<&str> = MESSAGES.iter().map(|message| message.folder).collect();
        for folder in ["INBOX", "Sent", "Work", "Finance", "archive"] {
            assert!(folders.contains(folder), "missing folder {folder}");
        }
        assert!(MESSAGES.iter().any(|message| message.is_flagged));
        assert!(MESSAGES.iter().any(|message| message.attachment.is_some()));
        assert!(MESSAGES.iter().any(|message| message.is_read));
        assert!(MESSAGES.iter().any(|message| !message.is_read));
        assert_eq!(LABELS.len(), 3);
    }

    #[test]
    fn fixture_attachments_live_in_flags_for_local_downloads() {
        let with_attachment: Vec<_> = MESSAGES
            .iter()
            .filter(|message| message.attachment.is_some())
            .collect();
        assert!(!with_attachment.is_empty(), "an attachment message");
        for message in with_attachment {
            let flags = super::message_flags(message);
            assert!(
                flags
                    .get("local_attachments")
                    .and_then(|value| value.as_array())
                    .is_some(),
                "attachment bytes live in flags"
            );
        }
        let plain: Vec<_> = MESSAGES
            .iter()
            .filter(|message| message.attachment.is_none())
            .collect();
        assert!(!plain.is_empty(), "a plain message");
        for message in plain {
            assert!(super::message_flags(message).is_array());
        }
    }
}
