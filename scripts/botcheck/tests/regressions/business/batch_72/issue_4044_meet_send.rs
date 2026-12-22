use super::meet_model::MeetModel;
use super::support::{suite, require_text};
use serde_json::json;

const DRAFT_ROOT: (&str, Option<&str>) = ("R1", None);
const DRAFT_THREAD: (&str, Option<&str>) = ("R1", Some("thread-1"));

fn acknowledge(model: &mut MeetModel, index: usize) {
    model.resolve_post(index, true);
    assert!(model.reload_pending, "acknowledgment triggers a message refresh");
    model.resolve_reload();
}

#[test]
fn meet_send_keeps_unaccepted_draft_and_retries_once() {
    let mut model = MeetModel::new();
    model.room_id = Some("R1".to_string());

    // 1. First accepted, second stays in the editor while First is in flight.
    model.type_input(false, "First");
    assert!(model.enter(false, false, false, false));
    assert_eq!(model.posts.len(), 1, "Enter submits the first message");
    assert_eq!(model.posts[0].payload["content"], json!("First"));
    assert_eq!(model.main_input, "", "the accepted snapshot clears");

    model.type_input(false, "Second");
    assert!(model.enter(false, false, false, false));
    assert_eq!(model.posts.len(), 1, "the second Enter must not start a request");
    assert_eq!(model.main_input, "Second", "the unaccepted message stays in the editor");
    assert!(
        model.status.contains("Still sending"),
        "waiting feedback is announced"
    );
    assert_eq!(
        model.draft_value(DRAFT_ROOT.0, DRAFT_ROOT.1),
        Some("Second".to_string()),
        "the newer draft is still saved"
    );

    model.resolve_post(0, true);
    assert_eq!(model.main_input, "Second", "First's acknowledgment keeps Second visible");
    assert_eq!(
        model.draft_value(DRAFT_ROOT.0, DRAFT_ROOT.1),
        Some("Second".to_string()),
        "First's acknowledgment keeps Second saved"
    );
    model.resolve_reload();

    assert!(model.enter(false, false, false, false));
    assert_eq!(model.posts.len(), 2, "Second submits once First is acknowledged");
    assert_eq!(model.posts[1].payload["content"], json!("Second"));
    assert_eq!(model.main_input, "", "Second clears only after being accepted");
    acknowledge(&mut model, 1);
    assert_eq!(
        model.draft_value(DRAFT_ROOT.0, DRAFT_ROOT.1),
        None,
        "the sent revision clears its draft"
    );

    // 2. Repeated Enter on the same text never duplicates a request.
    model.type_input(false, "Third");
    assert!(model.enter(false, false, false, false));
    assert!(model.enter(false, false, false, false));
    assert!(model.enter(false, false, false, true));
    assert_eq!(model.posts.len(), 3, "repeated Enter while pending submits once");
    assert_eq!(model.posts[2].payload["content"], json!("Third"));
    acknowledge(&mut model, 2);
    assert_eq!(model.draft_value(DRAFT_ROOT.0, DRAFT_ROOT.1), None);

    // 3. The Send button shares the same submission path.
    model.type_input(false, "Fourth");
    model.submit(false);
    assert_eq!(model.posts.len(), 4, "Send submits like Enter");
    assert_eq!(model.posts[3].payload["content"], json!("Fourth"));
    assert_eq!(model.main_input, "");
    acknowledge(&mut model, 3);

    // 4. A newer attachment survives the acknowledgment of the earlier send.
    model.pending_attachments = vec!["bucket/first.txt".to_string()];
    model.type_input(false, "With file");
    assert!(model.enter(false, false, false, false));
    assert_eq!(model.posts.len(), 5);
    assert_eq!(
        model.posts[4].payload["attachments"],
        json!(["bucket/first.txt"])
    );
    model.pending_attachments.push("bucket/second.txt".to_string());
    acknowledge(&mut model, 4);
    assert_eq!(
        model.pending_attachments,
        vec!["bucket/second.txt".to_string()],
        "only the sent attachment is consumed"
    );
    model.pending_attachments.clear();

    // 5. Shift+Enter and IME composition do not submit.
    model.type_input(false, "Drafting");
    assert!(!model.enter(false, true, false, false));
    assert!(!model.enter(false, false, true, false));
    assert_eq!(model.posts.len(), 5, "Shift+Enter and IME keep the text");

    // 6. Rejection restores the text; the retry reuses the client id.
    model.type_input(false, "Retry me");
    model.submit(false);
    assert_eq!(model.posts.len(), 6);
    let failed = model.posts[5].payload.clone();
    model.resolve_post(5, false);
    assert_eq!(model.main_input, "Retry me", "a rejected message returns to the editor");
    assert_eq!(
        model.draft_value(DRAFT_ROOT.0, DRAFT_ROOT.1),
        Some("Retry me".to_string()),
        "a rejected message stays recoverable"
    );
    assert!(
        model.status.contains("Something went wrong"),
        "the failure is announced"
    );
    assert!(model.enter(false, false, false, false));
    assert_eq!(model.posts.len(), 7, "pressing Enter retries the failed message");
    assert_eq!(
        model.posts[6].payload, failed,
        "retry keeps the exact client id"
    );
    acknowledge(&mut model, 6);
    assert_eq!(model.main_input, "");
    assert_eq!(model.draft_value(DRAFT_ROOT.0, DRAFT_ROOT.1), None);

    // 7. A delayed message refresh never restores the editor.
    model.type_input(false, "Fresh");
    assert!(model.enter(false, false, false, false));
    assert_eq!(model.posts.len(), 8);
    model.resolve_post(7, true);
    model.type_input(false, "Later draft");
    model.resolve_reload();
    assert_eq!(model.main_input, "Later draft", "a late refresh leaves typing alone");
    assert_eq!(
        model.draft_value(DRAFT_ROOT.0, DRAFT_ROOT.1),
        Some("Later draft".to_string())
    );

    // 8. A rejection keeps newer text typed since submission.
    model.type_input(false, "Older");
    assert!(model.enter(false, false, false, false));
    let older_id = model
        .posts
        .last()
        .and_then(|post| post.payload["client_message_id"].as_str())
        .unwrap_or_default()
        .to_string();
    model.type_input(false, "Newer");
    let older_index = model.posts.len() - 1;
    model.resolve_post(older_index, false);
    assert_eq!(model.main_input, "Newer", "newer text is not overwritten by a failure");
    assert_eq!(
        model.draft_value(DRAFT_ROOT.0, DRAFT_ROOT.1),
        Some("Newer".to_string())
    );
    assert!(model.enter(false, false, false, false));
    let newer = match model.posts.last() {
        Some(post) => post.payload.clone(),
        None => json!({}),
    };
    assert_eq!(newer["content"], json!("Newer"));
    assert_ne!(
        newer["client_message_id"].as_str().unwrap_or_default(),
        older_id.as_str(),
        "a different draft is a new message"
    );
    let last_index = model.posts.len() - 1;
    acknowledge(&mut model, last_index);

    // 9. The thread composer keeps its own unsent reply.
    model.type_input(false, "Room draft");
    model.thread_root = Some("thread-1".to_string());
    model.type_input(true, "Reply one");
    model.submit(true);
    let reply_index = model.posts.len() - 1;
    assert_eq!(model.posts[reply_index].payload["thread_root_id"], json!("thread-1"));
    assert_eq!(model.posts[reply_index].payload["content"], json!("Reply one"));
    assert_eq!(model.thread_input, "");
    model.type_input(true, "Reply two");
    assert!(model.enter(true, false, false, false));
    assert_eq!(
        model.posts.len(),
        reply_index + 1,
        "a pending reply does not submit"
    );
    assert_eq!(model.thread_input, "Reply two");
    assert_eq!(
        model.draft_value(DRAFT_THREAD.0, DRAFT_THREAD.1),
        Some("Reply two".to_string())
    );
    model.resolve_post(reply_index, true);
    model.resolve_reload();
    assert_eq!(model.thread_input, "Reply two", "the acknowledged reply keeps Reply two");
    assert_eq!(
        model.draft_value(DRAFT_THREAD.0, DRAFT_THREAD.1),
        Some("Reply two".to_string())
    );
    assert_eq!(model.main_input, "Room draft", "the room composer is untouched");
}

#[test]
fn meet_send_modules_expose_the_single_submission_path() -> Result<(), String> {
    let send = suite("meet/modules/72a_send.js")?;
    let init = suite("meet/modules/74_init.js")?;
    require_text(&send, "lastFailedSend", "failed send state exists")?;
    require_text(&send, "MM.state.sending", "in-flight send is guarded")?;
    require_text(&send, "MM.state.inFlightSend !== send", "old sends cannot unlock new ones")?;
    require_text(&init, "gb:session:ready", "messaging resumes with the new identity")?;
    require_text(&init, "owner !== currentOwner()", "replace account-bound views")?;
    require_text(&send, "client_message_id", "payload carries a stable client id")?;
    require_text(&send, "pendingAttachments", "attachments are snapshotted")?;
    require_text(&send, "Still sending the previous message", "waiting copy exists")?;
    require_text(&init, "if (event.repeat) return;", "repeated Enter is ignored")?;
    require_text(&init, "event.shiftKey || event.isComposing", "Shift/IME are ignored")?;
    Ok(())
}
