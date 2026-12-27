use super::*;
use botchannels::telegram::TelegramProvider;
use crate::providers::telegram::{list_chats, resolve_chat};

#[test]
fn discovery_lists_only_eligible_channels_and_groups() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .expect("tokio runtime");
    let updates = json!({
        "ok": true,
        "result": [
            update_with_chat(chat_json(-1002, "supergroup", "Community", None)),
            update_with_chat(chat_json(1234, "private", "Someone", None)),
            update_with_chat(chat_json(-1001, "channel", "Announcements", None)),
            update_with_chat(chat_json(-1001, "channel", "Announcements", None))
        ]
    });
    let transport = FakeTransport::new(vec![
        auth_me(),
        json_response(200, updates),
        ok_chat(-1002, "supergroup", "Community"),
        json_response(200, member_json("member", None)),
        ok_chat(-1001, "channel", "Announcements"),
        json_response(200, member_json("administrator", Some(true))),
    ]);
    let provider = TelegramProvider::with_transport(transport.clone());
    let chats = runtime
        .block_on(list_chats(&provider, BOT_TOKEN))
        .expect("chats listed");
    let titles: Vec<&str> = chats
        .iter()
        .filter_map(|chat| chat.title.as_deref())
        .collect();
    assert_eq!(titles, vec!["Announcements", "Community"]);
    let requests = transport.requests();
    assert_eq!(requests.len(), 6);
    assert!(requests[1].url.ends_with("/getUpdates"));
    let updates_body = request_body(&requests[1]);
    assert!(updates_body["allowed_updates"]
        .as_array()
        .is_some_and(|items| items.iter().any(|item| item == "channel_post")));
}

#[test]
fn discovery_skips_unwritable_chats_and_reports_webhook_conflict() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .expect("tokio runtime");
    let transport = FakeTransport::new(vec![
        auth_me(),
        json_response(200, json!({
            "ok": true,
            "result": [update_with_chat(chat_json(-1001, "channel", "Read only", None))]
        })),
        ok_chat(-1001, "channel", "Read only"),
        json_response(200, member_json("member", None)),
    ]);
    let provider = TelegramProvider::with_transport(transport);
    let chats = runtime
        .block_on(list_chats(&provider, BOT_TOKEN))
        .expect("empty list");
    assert!(chats.is_empty(), "plain channel member cannot post");

    let conflict = FakeTransport::new(vec![
        auth_me(),
        json_response(
            409,
            json!({
                "ok": false,
                "error_code": 409,
                "description": "Conflict: can't use getUpdates method while webhook is active"
            }),
        ),
    ]);
    let provider = TelegramProvider::with_transport(conflict);
    let error = runtime
        .block_on(list_chats(&provider, BOT_TOKEN))
        .expect_err("webhook conflict");
    assert!(error.contains("webhook is active"));
    assert!(!error.contains(BOT_TOKEN));
}

#[test]
fn resolve_chat_verifies_kind_and_posting_rights() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .expect("tokio runtime");
    let transport = FakeTransport::new(vec![
        auth_me(),
        ok_chat(-1001234567890, "channel", "Updates"),
        json_response(200, member_json("administrator", Some(true))),
    ]);
    let provider = TelegramProvider::with_transport(transport);
    let chat = runtime
        .block_on(resolve_chat(&provider, BOT_TOKEN, CHAT_ID))
        .expect("chat resolved");
    assert_eq!(chat.id, -1001234567890);

    let denied = FakeTransport::new(vec![
        auth_me(),
        ok_chat(-1001234567890, "channel", "Updates"),
        json_response(200, member_json("administrator", Some(false))),
    ]);
    let error = runtime
        .block_on(resolve_chat(
            &TelegramProvider::with_transport(denied),
            BOT_TOKEN,
            CHAT_ID,
        ))
        .expect_err("cannot post");
    assert!(error.contains("cannot post"));

    let private = FakeTransport::new(vec![
        auth_me(),
        ok_chat(1234, "private", "Someone"),
    ]);
    let error = runtime
        .block_on(resolve_chat(
            &TelegramProvider::with_transport(private),
            BOT_TOKEN,
            CHAT_ID,
        ))
        .expect_err("private chat rejected");
    assert!(error.contains("channel, group or supergroup"));
}
