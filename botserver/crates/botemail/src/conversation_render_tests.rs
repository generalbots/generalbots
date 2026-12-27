//! Renderer tests for the conversation list and pane (#3232).

use super::{
    action_buttons, color_for_index, count_span, detail_html, empty_state, reply_targets, styles_from,
};
use crate::conversation::{build_conversations, MessageFacts};
use std::collections::HashMap;
use uuid::Uuid;

fn conversation(unread: bool) -> crate::conversation::Conversation {
    let facts = [MessageFacts {
        id: Uuid::new_v4(),
        account_id: Uuid::new_v4(),
        folder: "INBOX",
        message_id: Some("<a@x.com>"),
        in_reply_to: None,
        references: None,
        subject: "Subject",
        normalized_subject: "Subject",
        from_address: "Ana <ana@example.com>",
        body_text: Some("body"),
        received_at: chrono::Utc::now(),
        is_read: !unread,
        is_flagged: false,
        has_attachments: false,
    }];
    let mut built = build_conversations(&facts);
    assert_eq!(built.len(), 1, "one message is one conversation");
    match built.pop() {
        Some(value) => value,
        None => {
            // Unreachable after the assertion above; returns a struct
            // instead of panicking so the helper never aborts a test run.
            crate::conversation::Conversation {
                id: Uuid::new_v5(&Uuid::NAMESPACE_URL, b"test"),
                account_id: Uuid::nil(),
                subject: "Subject".to_string(),
                senders: Vec::new(),
                preview: String::new(),
                message_ids: Vec::new(),
                message_count: 0,
                unread_count: 0,
                oldest_at: chrono::Utc::now(),
                newest_at: chrono::Utc::now(),
                folders: vec!["INBOX".to_string()],
                is_flagged: false,
                has_attachments: false,
            }
        }
    }
}

#[test]
fn colours_are_stable_and_wrap() {
    assert_eq!(color_for_index(0), color_for_index(8));
    assert_eq!(color_for_index(3), "#f59e0b");
}

#[test]
fn a_style_keeps_the_mailbox_address_for_reply_targets() {
    let account = Uuid::new_v4();
    let rows = [crate::conversation_store::AccountRow {
        id: account,
        email: "ana@example.com".to_string(),
        display_name: Some("Ana".to_string()),
    }];
    let styles = styles_from(&rows);
    assert_eq!(styles.get(&account).map(|v| v.email.as_str()), Some("ana@example.com"));
    assert_eq!(styles.get(&account).map(|v| v.label.as_str()), Some("Ana"));
}

#[test]
fn thread_actions_carry_the_folder_and_the_whole_conversation() {
    let value = conversation(true);
    let html = action_buttons(&value, "inbox");
    assert!(html.contains(&format!("/thread/{}/read?read=true&folder=inbox", value.id)));
    assert!(html.contains(&format!("/thread/{}/flag?flagged=true&folder=inbox", value.id)));
    assert!(html.contains(&format!("/thread/{}/archive?folder=inbox", value.id)));
}

#[test]
fn reply_targets_are_bare_addresses_not_display_names() {
    let message = crate::conversation_store::StoredMessage {
        id: Uuid::new_v4(),
        account_id: Uuid::new_v4(),
        folder: "INBOX".to_string(),
        message_id_header: Some("<a@x.com>".to_string()),
        in_reply_to: None,
        subject: "Subject".to_string(),
        normalized_subject: "Subject".to_string(),
        from_address: "Ana <ana@example.com>".to_string(),
        to_addresses: Some("eric@example.com, zoe@example.com".to_string()),
        body_text: Some("body".to_string()),
        body_html: None,
        uid: 0,
        has_attachments: false,
        is_read: true,
        is_flagged: false,
        received_at: chrono::Utc::now(),
    };
    let (to, cc) = reply_targets(&message, "eric@example.com");
    assert_eq!(to, "ana@example.com");
    assert_eq!(cc, "zoe@example.com");
}

#[test]
fn thread_messages_carry_the_original_attachment_names() {
    let value = conversation(false);
    let id = Uuid::new_v4();
    let message = crate::conversation_store::StoredMessage {
        id,
        account_id: Uuid::new_v4(),
        folder: "INBOX".to_string(),
        message_id_header: Some("<b@x.com>".to_string()),
        in_reply_to: None,
        subject: "Budget".to_string(),
        normalized_subject: "budget".to_string(),
        from_address: "Ana <ana@example.com>".to_string(),
        to_addresses: Some("eric@example.com".to_string()),
        body_text: Some("body".to_string()),
        body_html: None,
        uid: 42,
        has_attachments: true,
        is_read: true,
        is_flagged: false,
        received_at: chrono::Utc::now(),
    };
    let mut attachments = HashMap::new();
    attachments.insert(
        id,
        vec![
            crate::attachments::MailAttachment {
                index: 0,
                filename: "report.pdf".to_string(),
                mime: "application/pdf".to_string(),
                size: 1024,
            },
            crate::attachments::MailAttachment {
                index: 1,
                filename: "budget.xlsx".to_string(),
                mime: "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"
                    .to_string(),
                size: 2048,
            },
        ],
    );
    let html = detail_html(&value, &[message], &Default::default(), "inbox", &[], &attachments);
    assert!(html.contains(r#"data-forward-has-attachments="1""#));
    assert!(html.contains(r#"data-forward-attachments="report.pdf, budget.xlsx""#));
    assert!(html.contains("data-attachment-name=\"report.pdf\""));
    assert!(html.contains("data-attachment-index=\"1\""));
}

#[test]
fn counts_and_empty_states_are_catalogued() {
    let html = count_span("x", "mail-thread-message-count", "3 messages", 3);
    assert!(html.contains(r#"data-i18n="mail-thread-message-count""#));
    assert!(html.contains(r#"data-i18n-params='{"count":3}'"#));
    assert!(empty_state("mail-thread-empty", "No messages").contains("mail-thread-empty"));
}
