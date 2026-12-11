//! Unit tests for the conversation grouping contract (#3232).

use chrono::{DateTime, Utc};
use uuid::Uuid;

use super::{
    build_conversations, conversation_id, first_line_preview, is_conversation_id,
    normalize_subject, split_quoted_html, split_quoted_text, sender_label, MessageFacts,
};

const ACCOUNT_A: u128 = 0xaaaa_aaaa_aaaa_aaaa_aaaa_aaaa_aaaa_aaaa;
const ACCOUNT_B: u128 = 0xbbbb_bbbb_bbbb_bbbb_bbbb_bbbb_bbbb_bbbb;

/// One message with owned strings, exposed as borrowed [`MessageFacts`].
#[derive(Clone)]
struct Fixture {
    row: Uuid,
    account: Uuid,
    folder: &'static str,
    message_id: Option<&'static str>,
    in_reply_to: Option<&'static str>,
    references: Option<&'static str>,
    subject: &'static str,
    normalized: String,
    from: &'static str,
    body: Option<&'static str>,
    received_at: DateTime<Utc>,
    read: bool,
    flagged: bool,
    attachments: bool,
}

impl Fixture {
    fn inbox(row: u128, message_id: Option<&'static str>, subject: &'static str, minute: i64) -> Self {
        Self {
            row: Uuid::from_u128(row),
            account: Uuid::from_u128(ACCOUNT_A),
            folder: "INBOX",
            message_id,
            in_reply_to: None,
            references: None,
            subject,
            normalized: normalize_subject(subject),
            from: "Ana <ana@example.com>",
            body: Some("body"),
            received_at: DateTime::from_timestamp(1_700_000_000 + minute * 60, 0)
                .unwrap_or_default(),
            read: false,
            flagged: false,
            attachments: false,
        }
    }

    fn answer(mut self, parent: &'static str) -> Self {
        self.in_reply_to = Some(parent);
        self
    }

    fn in_folder(mut self, folder: &'static str) -> Self {
        self.folder = folder;
        self
    }

    fn in_account(mut self, account: u128) -> Self {
        self.account = Uuid::from_u128(account);
        self
    }

    fn from(mut self, who: &'static str) -> Self {
        self.from = who;
        self
    }

    fn read(mut self) -> Self {
        self.read = true;
        self
    }

    fn facts(&self) -> MessageFacts<'_> {
        MessageFacts {
            id: self.row,
            account_id: self.account,
            folder: self.folder,
            message_id: self.message_id,
            in_reply_to: self.in_reply_to,
            references: self.references,
            subject: self.subject,
            normalized_subject: &self.normalized,
            from_address: self.from,
            body_text: self.body,
            received_at: self.received_at,
            is_read: self.read,
            is_flagged: self.flagged,
            has_attachments: self.attachments,
        }
    }
}

fn facts(fixtures: &[Fixture]) -> Vec<MessageFacts<'_>> {
    fixtures.iter().map(Fixture::facts).collect()
}

#[test]
fn a_reply_chain_is_one_conversation() {
    let chain = [
        Fixture::inbox(1, Some("<a@x.com>"), "UAT thread", 0),
        Fixture::inbox(2, Some("<b@x.com>"), "Re: UAT thread", 10).answer("<a@x.com>"),
        Fixture::inbox(3, Some("<c@x.com>"), "Re: UAT thread", 20).answer("<b@x.com>"),
    ];
    let conversations = build_conversations(&facts(&chain));

    assert_eq!(conversations.len(), 1);
    let conversation = &conversations[0];
    assert_eq!(conversation.message_count, 3);
    assert_eq!(conversation.message_ids, vec![Uuid::from_u128(1), Uuid::from_u128(2), Uuid::from_u128(3)]);
    assert_eq!(conversation.unread_count, 3);
    assert_eq!(conversation.subject, "UAT thread");
    assert_eq!(conversation.senders, vec!["Ana"]);
}

#[test]
fn references_are_used_when_in_reply_to_is_missing() {
    // A client that only writes References: the *last* id is the parent.
    let mut answer = Fixture::inbox(2, Some("<b@x.com>"), "Re: Budget", 10);
    answer.references = Some("<older@x.com> <a@x.com>");
    let messages = [Fixture::inbox(1, Some("<a@x.com>"), "Budget", 0), answer];

    let conversations = build_conversations(&facts(&messages));

    assert_eq!(conversations.len(), 1);
    assert_eq!(conversations[0].message_count, 2);
}

#[test]
fn a_reply_to_an_unsynced_parent_joins_that_parent_when_it_arrives() {
    let mut early = Fixture::inbox(2, Some("<b@x.com>"), "Re: Budget", 10);
    early.in_reply_to = Some("<parent@x.com>");
    let before = build_conversations(&facts(&[early.clone()]));
    assert_eq!(before.len(), 1);
    let id_before = before[0].id;

    let parent = Fixture::inbox(1, Some("<parent@x.com>"), "Budget", 0);
    let after = build_conversations(&facts(&[parent, early]));

    assert_eq!(after.len(), 1);
    assert_eq!(after[0].message_count, 2);
    assert_eq!(after[0].id, id_before, "the id must not depend on sync order");
}

#[test]
fn preferred_subject_fallback_groups_messages_without_headers() {
    let messages = [
        Fixture::inbox(1, None, "Weekly report", 0),
        Fixture::inbox(2, None, "Re: Weekly report", 10),
        Fixture::inbox(3, None, "Fwd: Weekly report", 20),
    ];

    let conversations = build_conversations(&facts(&messages));

    assert_eq!(conversations.len(), 1);
    assert_eq!(conversations[0].message_count, 3);
}

#[test]
fn reply_and_forward_prefixes_are_normalised() {
    for (raw, expected) in [
        ("Re: UAT email", "UAT email"),
        ("RE: UAT email", "UAT email"),
        ("Re:Re: UAT email", "UAT email"),
        ("Re: Re: UAT email", "UAT email"),
        ("Fwd: Meeting", "Meeting"),
        ("FW: Meeting", "Meeting"),
        ("AW: Re: UAT email", "UAT email"),
        ("  Re:  Hello  ", "Hello"),
        ("Re:", "Re:"),
        ("Budget", "Budget"),
    ] {
        assert_eq!(normalize_subject(raw), expected, "subject: {raw}");
    }
}

#[test]
fn a_similar_subject_without_a_header_link_stays_separate() {
    // m1 ⇄ m2 answer each other; m3 merely repeats the subject.
    let messages = [
        Fixture::inbox(1, Some("<a@x.com>"), "UAT thread", 0),
        Fixture::inbox(2, Some("<b@x.com>"), "Re: UAT thread", 10).answer("<a@x.com>"),
        Fixture::inbox(3, Some("<z@x.com>"), "UAT thread", 20),
    ];

    let conversations = build_conversations(&facts(&messages));

    assert_eq!(conversations.len(), 2, "a subject alone must not merge");
    let linked = conversations
        .iter()
        .find(|conversation| conversation.id == conversation_id(Uuid::from_u128(ACCOUNT_A), "h:a@x.com"));
    assert_eq!(linked.map(|conversation| conversation.message_count), Some(2));
    let standalone = conversations
        .iter()
        .find(|conversation| conversation.id != conversation_id(Uuid::from_u128(ACCOUNT_A), "h:a@x.com"));
    assert_eq!(standalone.map(|conversation| conversation.message_count), Some(1));
}

#[test]
fn the_same_thread_in_two_accounts_is_never_merged() {
    let messages = [
        Fixture::inbox(1, Some("<a@x.com>"), "Shared subject", 0),
        Fixture::inbox(2, Some("<b@x.com>"), "Re: Shared subject", 10)
            .answer("<a@x.com>")
            .in_account(ACCOUNT_B),
    ];

    let conversations = build_conversations(&facts(&messages));

    assert_eq!(conversations.len(), 2);
    assert!(conversations
        .iter()
        .all(|conversation| conversation.message_count == 1));
    assert!(conversations
        .iter()
        .all(|conversation| is_conversation_id(conversation.id)));
}

#[test]
fn the_conversation_id_is_stable_across_syncs_and_new_replies() {
    let first = [
        Fixture::inbox(1, Some("<a@x.com>"), "UAT thread", 0),
        Fixture::inbox(2, Some("<b@x.com>"), "Re: UAT thread", 10).answer("<a@x.com>"),
    ];
    let once = build_conversations(&facts(&first));
    let twice = build_conversations(&facts(&first));
    assert_eq!(once.len(), 1);
    assert_eq!(once[0].id, twice[0].id, "same messages, same id");

    let third = Fixture::inbox(3, Some("<c@x.com>"), "Re: UAT thread", 20).answer("<b@x.com>");
    let mut grown = first.to_vec();
    grown.push(third);
    let after = build_conversations(&facts(&grown));

    assert_eq!(after.len(), 1);
    assert_eq!(after[0].id, once[0].id, "a later reply keeps the conversation");
    assert_eq!(after[0].message_count, 3);
}

#[test]
fn folders_are_a_view_filter_not_a_scope() {
    let messages = [
        Fixture::inbox(1, Some("<a@x.com>"), "UAT thread", 0).in_folder("Sent"),
        Fixture::inbox(2, Some("<b@x.com>"), "Re: UAT thread", 10)
            .answer("<a@x.com>")
            .from("Eric <eric@example.com>"),
    ];

    let conversations = build_conversations(&facts(&messages));

    assert_eq!(conversations.len(), 1);
    let conversation = &conversations[0];
    assert_eq!(conversation.message_count, 2);
    assert!(conversation.has_folder("Sent"));
    assert!(conversation.has_folder("INBOX"));
    assert!(!conversation.has_folder("Archive"));
    assert_eq!(conversation.senders, vec!["Ana", "Eric"]);
}

#[test]
fn unread_and_flagged_are_aggregated_over_the_conversation() {
    let mut flagged = Fixture::inbox(2, Some("<b@x.com>"), "Re: UAT thread", 10)
        .answer("<a@x.com>")
        .read();
    flagged.flagged = true;
    let messages = [Fixture::inbox(1, Some("<a@x.com>"), "UAT thread", 0), flagged];

    let conversations = build_conversations(&facts(&messages));

    assert_eq!(conversations[0].unread_count, 1);
    assert!(conversations[0].is_unread());
    assert!(conversations[0].is_flagged);
}

#[test]
fn a_conversation_is_newest_first() {
    let messages = [
        Fixture::inbox(1, Some("<a@x.com>"), "Older", 0),
        Fixture::inbox(2, Some("<b@x.com>"), "Newer", 60),
    ];

    let conversations = build_conversations(&facts(&messages));

    assert_eq!(conversations.len(), 2);
    assert_eq!(conversations[0].subject, "Newer");
    assert_eq!(conversations[1].subject, "Older");
}

#[test]
fn the_quote_marker_splits_a_plain_body() {
    let body = "Thanks, that works.\n\nOn Mon, Eric wrote:\n> can you confirm?\n> yes";
    let (visible, quoted) = split_quoted_text(body);
    assert_eq!(visible, "Thanks, that works.");
    assert_eq!(
        quoted.as_deref(),
        Some("On Mon, Eric wrote:\n> can you confirm?\n> yes")
    );

    let (visible, quoted) = split_quoted_text("no quote here");
    assert_eq!(visible, "no quote here");
    assert!(quoted.is_none());
}

#[test]
fn the_blockquote_splits_an_html_body() {
    let (visible, quoted) =
        split_quoted_html("<p>Thanks</p><blockquote><p>question</p></blockquote>");
    assert_eq!(visible, "<p>Thanks</p>");
    assert_eq!(
        quoted.as_deref(),
        Some("<blockquote><p>question</p></blockquote>")
    );

    let (visible, quoted) = split_quoted_html("<p>plain</p>");
    assert_eq!(visible, "<p>plain</p>");
    assert!(quoted.is_none());
}

#[test]
fn a_sender_header_keeps_its_display_name() {
    assert_eq!(sender_label("Ana <ana@example.com>"), "Ana");
    assert_eq!(sender_label("\"Doe, John\" <j@x.com>"), "Doe, John");
    assert_eq!(sender_label("bare@x.com"), "bare@x.com");
    assert_eq!(sender_label("<only@x.com>"), "only@x.com");
    assert_eq!(sender_label(""), "");
}

#[test]
fn conversation_ids_are_uuid_v5_and_deterministic() {
    let account = Uuid::from_u128(ACCOUNT_A);
    let first = conversation_id(account, "h:a@x.com");
    assert_eq!(first, conversation_id(account, "h:a@x.com"));
    assert!(is_conversation_id(first));
    assert!(!is_conversation_id(Uuid::new_v4()));
    assert_ne!(conversation_id(account, "h:a@x.com"), conversation_id(Uuid::from_u128(ACCOUNT_B), "h:a@x.com"));
}

#[test]
fn preview_never_shows_markup_or_head_blocks() {
    let html = "<html><head><style>body{font-family:serif}</style><title>Mail</title></head>\
<body><p>Hello&nbsp;Eric &amp; team</p><p>Second line</p></body></html>";
    let preview = first_line_preview(Some(html));
    assert!(!preview.contains('<'), "markup leaked: {preview}");
    assert!(!preview.contains("font-family"), "css leaked: {preview}");
    assert!(preview.contains("Hello Eric & team"), "text lost: {preview}");
    assert!(preview.contains("Second line"), "body lost: {preview}");
}

#[test]
fn preview_keeps_plain_text_and_bounds_the_length() {
    assert_eq!(first_line_preview(Some("  plain\n\ntext  ")), "plain text");
    let long = "x".repeat(400);
    assert_eq!(first_line_preview(Some(&long)).len(), 160);
    assert_eq!(first_line_preview(None), "");
}
