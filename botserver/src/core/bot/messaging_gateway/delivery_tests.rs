use botlib::i18n::Locale;
use uuid::Uuid;

use super::super::capabilities::Capability;
use super::super::degradation::DropReason;
use super::super::guards::{active_typing_count, owns_session, TurnGuards};
use super::super::matrices::MATRIX_RICH;
use super::super::platform::{ConnectionState, PlatformProfile};
use super::super::roster;
use super::super::session::ChatSessionKey;
use super::super::turn::{Attachment, AttachmentKind, ReplyTarget};
use super::{plan_delivery, DeliveryRequest};

fn voice_note(drive_path: &str, byte_len: u64, seconds: u32) -> Attachment {
    Attachment {
        kind: AttachmentKind::VoiceNote,
        drive_path: drive_path.to_string(),
        byte_len,
        mime: "audio/ogg".to_string(),
        duration_seconds: Some(seconds),
    }
}

fn document(drive_path: &str, byte_len: u64, mime: &str) -> Attachment {
    Attachment {
        kind: AttachmentKind::Document,
        drive_path: drive_path.to_string(),
        byte_len,
        mime: mime.to_string(),
        duration_seconds: None,
    }
}

fn reply(thread_id: &str, turn_id: &str) -> ReplyTarget {
    ReplyTarget {
        platform_thread_id: Some(thread_id.to_string()),
        turn_id: Some(turn_id.to_string()),
    }
}

fn channel(id: &str) -> &'static PlatformProfile {
    match roster::platform(id) {
        Some(profile) => profile,
        None => unreachable!("{id} must be in the roster"),
    }
}

fn locale() -> Locale {
    Locale::new("en").unwrap_or_default()
}

fn telegram() -> &'static PlatformProfile {
    match roster::platform("telegram") {
        Some(profile) => profile,
        None => unreachable!("telegram must be in the roster"),
    }
}

#[test]
fn a_ready_platform_sends_everything_the_request_asks_for() {
    let plan = plan_delivery(
        telegram(),
        ConnectionState::Ready,
        &DeliveryRequest::text("telegram", "hello"),
        &locale(),
    );
    assert!(plan.is_deliverable());
    assert!(plan.dropped.is_empty());
    assert!(plan.notes.is_empty());
    assert_eq!(plan.text, "hello");
}

/// An unconnected platform must not deliver anything, and must say why
/// instead of failing the turn.
#[test]
fn a_platform_without_credentials_sends_nothing_and_says_so() {
    let plan = plan_delivery(
        telegram(),
        ConnectionState::MissingCredentials,
        &DeliveryRequest::text("telegram", "hello"),
        &locale(),
    );
    assert!(!plan.is_deliverable());
    assert!(plan.text.is_empty());
    assert_eq!(plan.notes.len(), 1);
    assert!(!plan.notes[0].contains('['));
    assert_eq!(plan.drop_reasons(), vec![DropReason::NoCredentials]);
}

#[test]
fn a_platform_without_an_adapter_in_this_build_says_so() {
    let email = channel("email");
    let plan = plan_delivery(
        email,
        ConnectionState::AdapterUnavailable,
        &DeliveryRequest::text("email", "hello"),
        &locale(),
    );
    assert_eq!(plan.drop_reasons(), vec![DropReason::AdapterUnavailable]);
    assert!(plan.text.is_empty());
}

#[test]
fn an_unknown_channel_is_reported_by_name() {
    let plan = plan_delivery(
        telegram(),
        ConnectionState::Unknown,
        &DeliveryRequest::text("carrier-pigeon", "hello"),
        &locale(),
    );
    assert_eq!(plan.drop_reasons(), vec![DropReason::UnknownPlatform]);
    assert!(plan.notes[0].contains("carrier-pigeon"));
}

/// The voice note the platform cannot take is dropped, the answer is not.
#[test]
fn a_voice_note_a_platform_cannot_take_is_dropped_with_a_note() {
    let sms = channel("sms");
    let request = DeliveryRequest {
        attachments: vec![voice_note("inbox/note.ogg", 2048, 30)],
        ..DeliveryRequest::text("sms", "here is the note")
    };
    let plan = plan_delivery(sms, ConnectionState::Ready, &request, &locale());
    assert!(plan.attachments.is_empty());
    assert_eq!(plan.text, "here is the note", "the answer must survive");
    assert_eq!(
        plan.drop_reasons(),
        vec![DropReason::Capability(Capability::Voice)]
    );
    assert!(!plan.notes[0].contains('['));
}

#[test]
fn a_file_larger_than_the_ceiling_is_dropped_with_the_limit_in_the_note() {
    let request = DeliveryRequest {
        attachments: vec![document(
            "inbox/big.pdf",
            30 * 1024 * 1024,
            "application/pdf",
        )],
        ..DeliveryRequest::text("telegram", "document")
    };
    let plan = plan_delivery(telegram(), ConnectionState::Ready, &request, &locale());
    assert!(plan.attachments.is_empty());
    assert_eq!(plan.drop_reasons(), vec![DropReason::FileTooLarge]);
    assert!(plan.notes[0].contains("20971520"), "{}", plan.notes[0]);
}

#[test]
fn a_voice_note_longer_than_the_ceiling_is_dropped() {
    let request = DeliveryRequest {
        attachments: vec![voice_note("inbox/long.ogg", 1024, 900)],
        ..DeliveryRequest::text("telegram", "note")
    };
    let plan = plan_delivery(telegram(), ConnectionState::Ready, &request, &locale());
    assert!(plan.attachments.is_empty());
    assert_eq!(plan.drop_reasons(), vec![DropReason::VoiceTooLong]);
}

#[test]
fn only_the_ceiling_number_of_files_survives() {
    let attachments = (0..12)
        .map(|index| document(&format!("inbox/{index}.pdf"), 1024, "application/pdf"))
        .collect();
    let request = DeliveryRequest {
        attachments,
        ..DeliveryRequest::text("telegram", "files")
    };
    let plan = plan_delivery(telegram(), ConnectionState::Ready, &request, &locale());
    assert_eq!(plan.attachments.len(), 10);
    assert_eq!(plan.dropped.len(), 2);
    assert!(plan
        .drop_reasons()
        .iter()
        .all(|reason| *reason == DropReason::TooManyFiles));
}

/// AC3 — a reply on a platform without threads must not be dropped with the
/// answer: it becomes a new message and the note says so.
#[test]
fn a_reply_on_a_platform_without_threads_becomes_a_new_message() {
    let sms = channel("sms");
    let request = DeliveryRequest {
        reply: Some(reply("t1", "turn-9")),
        ..DeliveryRequest::text("sms", "answer")
    };
    let plan = plan_delivery(sms, ConnectionState::Ready, &request, &locale());
    assert_eq!(plan.text, "answer");
    assert!(plan.reply.is_none());
    assert_eq!(
        plan.drop_reasons(),
        vec![DropReason::Capability(Capability::Threads)]
    );
}

/// A reply the gateway cannot address any more degrades to a new message
/// rather than attaching to the wrong turn.
#[test]
fn a_reply_without_a_turn_id_degrades_to_a_new_message() {
    let request = DeliveryRequest {
        reply: Some(ReplyTarget::default()),
        ..DeliveryRequest::text("telegram", "answer")
    };
    let plan = plan_delivery(telegram(), ConnectionState::Ready, &request, &locale());
    assert_eq!(plan.text, "answer");
    assert!(plan.reply.is_none());
    assert_eq!(plan.drop_reasons(), vec![DropReason::NoReplyTarget]);
}

#[test]
fn a_reply_a_platform_can_address_stays_put() {
    let request = DeliveryRequest {
        reply: Some(reply("t1", "turn-9")),
        ..DeliveryRequest::text("telegram", "answer")
    };
    let plan = plan_delivery(telegram(), ConnectionState::Ready, &request, &locale());
    assert!(plan.reply.is_some());
    assert!(plan.dropped.is_empty());
}

#[test]
fn a_typing_indicator_is_only_planned_where_the_platform_has_one() {
    let mut request = DeliveryRequest::text("telegram", "answer");
    request.wants_typing = true;
    let plan = plan_delivery(telegram(), ConnectionState::Ready, &request, &locale());
    assert!(plan.typing);
    assert!(plan.dropped.is_empty());

    let sms = channel("sms");
    let plan = plan_delivery(sms, ConnectionState::Ready, &request, &locale());
    assert!(!plan.typing);
    assert_eq!(
        plan.drop_reasons(),
        vec![DropReason::Capability(Capability::Typing)]
    );
}

#[test]
fn streaming_degrades_to_one_complete_message() {
    let mut request = DeliveryRequest::text("telegram", "answer");
    request.wants_streaming = true;
    let plan = plan_delivery(telegram(), ConnectionState::Ready, &request, &locale());
    assert!(plan.streaming, "telegram streams by editing its message");

    let sms = channel("sms");
    let plan = plan_delivery(sms, ConnectionState::Ready, &request, &locale());
    assert!(!plan.streaming);
    assert_eq!(
        plan.drop_reasons(),
        vec![DropReason::Capability(Capability::Streaming)]
    );
}

#[test]
fn an_answer_longer_than_the_ceiling_is_trimmed_on_a_character_boundary() {
    let long = "é".repeat(5000);
    let request = DeliveryRequest::text("whatsapp", &long);
    let plan = plan_delivery(
        channel("whatsapp"),
        ConnectionState::Ready,
        &request,
        &locale(),
    );
    assert_eq!(plan.text.chars().count(), 2000);
    assert_eq!(plan.drop_reasons(), vec![DropReason::TextTruncated]);
}

#[test]
fn the_outbound_turn_carries_the_chats_own_session() {
    let key = ChatSessionKey::new(Uuid::new_v4(), "telegram", "1001");
    let plan = plan_delivery(
        telegram(),
        ConnectionState::Ready,
        &DeliveryRequest::text("telegram", "answer"),
        &locale(),
    );
    let turn = plan.into_turn(key.clone());
    assert_eq!(turn.key, key);
    assert_eq!(turn.session_id, key.session_id());
    assert!(turn.is_final);
}

#[test]
fn a_typing_indicator_is_raised_once_per_turn() {
    let guards = TurnGuards::new();
    let key = ChatSessionKey::new(Uuid::new_v4(), "telegram", "1001");
    assert!(guards.begin_typing(&key, "turn-1"));
    assert!(
        !guards.begin_typing(&key, "turn-1"),
        "no duplicate indicator"
    );
    assert!(guards.begin_typing(&key, "turn-2"));
    assert_eq!(active_typing_count(&guards), 2);
    guards.end_typing(&key, "turn-1");
    assert!(guards.begin_typing(&key, "turn-1"));
}

/// AC3 — one turn produces one answer, however many adapters ask.
#[test]
fn one_turn_produces_one_answer() {
    let guards = TurnGuards::new();
    let key = ChatSessionKey::new(Uuid::new_v4(), "telegram", "1001");
    assert!(guards.claim_answer(&key, "turn-1"));
    assert!(
        !guards.claim_answer(&key, "turn-1"),
        "the duplicate is refused"
    );
    let other_chat = ChatSessionKey::new(key.bot_id, "telegram", "1002");
    assert!(
        guards.claim_answer(&other_chat, "turn-1"),
        "another chat may answer"
    );
    guards.release_answer(&key, "turn-1");
    assert!(guards.claim_answer(&key, "turn-1"));
}

#[test]
fn a_session_id_is_only_owned_by_the_chat_that_derived_it() {
    let key = ChatSessionKey::new(Uuid::new_v4(), "telegram", "1001");
    assert!(owns_session(&key, key.session_id()));
    let other = ChatSessionKey::new(key.bot_id, "telegram", "1002");
    assert!(!owns_session(&other, key.session_id()));
}

#[test]
fn the_rich_matrix_is_the_one_the_roster_publishes_for_team_chat() {
    assert_eq!(telegram().capabilities, MATRIX_RICH);
}
