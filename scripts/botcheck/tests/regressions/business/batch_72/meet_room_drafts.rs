use super::meet_model::MeetModel;
use super::support::{suite, require_text};
use serde_json::json;

#[test]
fn background_ack_keeps_destination_room_draft() {
    let mut first = MeetModel::new();
    first.select_room("R1");
    first.type_input(false, "First");
    first.submit(false);
    assert_eq!(first.posts.len(), 1, "submitting R1 starts exactly one request");
    assert!(
        first.posts[0].route.ends_with("/R1/messages"),
        "the request keeps the origin room"
    );

    first.select_room("R2");
    first.type_input(false, "Room two");
    assert_eq!(
        first.draft_value("R1", None),
        Some("First".to_string()),
        "the accepted revision awaits its acknowledgment"
    );
    assert_eq!(
        first.draft_value("R2", None),
        Some("Room two".to_string()),
        "R2 saved its own unsent text"
    );
    let reads_before_ack = first.reads;

    first.resolve_post(0, true);
    first.settle();
    assert_eq!(first.posts.len(), 1, "one acknowledgment does not start another request");
    assert_eq!(
        first.reads, reads_before_ack,
        "an off-room ack does not reload the visible room"
    );
    assert_eq!(
        first.draft_value("R2", None),
        Some("Room two".to_string()),
        "the destination draft survives the acknowledgment"
    );
    assert_eq!(
        first.draft_value("R1", None),
        None,
        "only the submitted R1 revision is cleared"
    );
    assert_eq!(
        first.main_input, "Room two",
        "the visible composer still shows R2 text"
    );

    // 2. R2 keeps its draft through a reload; R1 never restores sent text.
    let disk = first.storage.clone();
    let mut reloaded = MeetModel::with_storage(disk);
    reloaded.select_room("R2");
    assert_eq!(
        reloaded.main_input, "Room two",
        "R2 reopens with its unsent text"
    );
    reloaded.select_room("R1");
    assert_eq!(
        reloaded.main_input, "",
        "R1 does not restore an already sent message"
    );

    // 2b. A switch shows the destination room's own text.
    let mut switching = MeetModel::new();
    switching.select_room("R1");
    switching.type_input(false, "Draft in R1");
    switching.select_room("R2");
    assert_eq!(
        switching.main_input, "",
        "R2 opens empty, not with R1's unsent text"
    );
    switching.type_input(false, "Room two");
    switching.select_room("R1");
    assert_eq!(
        switching.main_input, "Draft in R1",
        "R1 gets its own draft back"
    );
    assert_eq!(
        switching.draft_value("R2", None),
        Some("Room two".to_string()),
        "R2 keeps its draft while R1 is shown"
    );
}

#[test]
fn newer_edit_and_thread_retry_survive_room_switch() {
    let mut seed = MeetModel::new();
    seed.select_room("R1");
    seed.type_input(false, "First");
    seed.submit(false);
    seed.select_room("R2");
    seed.type_input(false, "Room two");
    seed.resolve_post(0, true);
    seed.settle();
    let mut reloaded = MeetModel::with_storage(seed.storage.clone());

    // 3. Switching twice while a newer R1 draft exists keeps that newer edit.
    reloaded.select_room("R1");
    reloaded.type_input(false, "Another R1 message");
    reloaded.submit(false);
    reloaded.type_input(false, "New R1 draft");
    reloaded.select_room("R2");
    reloaded.select_room("R1");
    assert_eq!(
        reloaded.main_input, "New R1 draft",
        "the newer R1 edit comes back"
    );
    reloaded.resolve_post(0, true);
    reloaded.settle();
    assert_eq!(
        reloaded.draft_value("R1", None),
        Some("New R1 draft".to_string()),
        "a late ack cannot clear a newer revision"
    );
    assert_eq!(
        reloaded.main_input, "New R1 draft",
        "the newer edit stays visible"
    );

    // 4. Thread reply, then a late rejection while R2 is focused.
    reloaded.open_thread("thread-1");
    reloaded.type_input(true, "Thread reply");
    reloaded.submit(true);
    assert_eq!(reloaded.posts.len(), 2);
    let rejected = reloaded.posts[1].clone();
    assert!(
        rejected.route.ends_with("/R1/messages"),
        "a thread reply keeps the origin room"
    );
    assert_eq!(
        rejected.payload["thread_root_id"],
        json!("thread-1"),
        "the thread root is captured"
    );
    reloaded.select_room("R2");
    reloaded.type_input(false, "Room two");
    reloaded.resolve_post(1, false);
    reloaded.settle();
    assert_eq!(
        reloaded.main_input, "Room two",
        "an off-room failure cannot edit R2"
    );
    assert_eq!(
        reloaded.draft_value("R1", Some("thread-1")),
        Some("Thread reply".to_string()),
        "the rejected reply stays recoverable"
    );

    reloaded.select_room("R1");
    reloaded.open_thread("thread-1");
    assert_eq!(
        reloaded.thread_input, "Thread reply",
        "the thread draft reopens"
    );
    reloaded.submit(true);
    assert_eq!(reloaded.posts.len(), 3);
    let retry = reloaded.posts[2].clone();
    assert!(
        retry.route.ends_with("/R1/messages"),
        "the retry identifies the originating room"
    );
    assert_eq!(
        retry.payload["content"],
        json!("Thread reply"),
        "the retry sends the recovered text"
    );
    assert_ne!(
        retry.payload["content"],
        json!("Room two"),
        "the focused room's text is never sent"
    );
    assert_eq!(
        retry.payload["thread_root_id"],
        json!("thread-1"),
        "the retry keeps the thread root"
    );
    assert_eq!(
        retry.payload["client_message_id"], rejected.payload["client_message_id"],
        "a retry reuses the original client id"
    );
    reloaded.resolve_post(2, true);
    reloaded.settle();
    assert_eq!(
        reloaded.draft_value("R1", Some("thread-1")),
        None,
        "the accepted thread reply is cleared"
    );
    assert_eq!(
        reloaded.draft_value("R2", None),
        Some("Room two".to_string()),
        "R2's draft is still untouched"
    );
}

#[test]
fn unrelated_attachment_survives_off_room_ack() {
    let mut seed = MeetModel::new();
    seed.select_room("R1");
    seed.type_input(false, "First");
    seed.submit(false);
    seed.select_room("R2");
    seed.type_input(false, "Room two");
    seed.resolve_post(0, true);
    seed.settle();

    let mut attachments = MeetModel::with_storage(seed.storage.clone());
    attachments.select_room("R1");
    attachments.type_input(false, "First");
    attachments.submit(false);
    attachments.select_room("R2");
    attachments.upload_files(&["r2.txt"]);
    assert_eq!(
        attachments.pending_attachments.len(),
        1,
        "R2 attached one file"
    );
    attachments.resolve_post(0, true);
    attachments.settle();
    assert_eq!(
        attachments.pending_attachments.len(),
        1,
        "a R1 acknowledgment keeps R2's pending attachment"
    );
    assert_eq!(
        attachments.draft_value("R2", None),
        Some("Room two".to_string()),
        "the R2 draft is untouched by the attachment"
    );
    assert_eq!(
        attachments.main_input, "Room two",
        "the R2 composer keeps its text"
    );
}

#[test]
fn rooms_and_send_modules_bind_drafts_to_origin_room() -> Result<(), String> {
    let send = suite("meet/modules/72a_send.js")?;
    let rooms = suite("meet/modules/71_rooms.js")?;
    let state = suite("meet/modules/70_state.js")?;
    require_text(&state, "if (!user || !scope || !roomId)", "only verified scopes persist drafts")?;
    require_text(&state, "window.GBOfflineDraft?.save(key, text)", "use expiring workspace drafts")?;
    require_text(&state, "gb:session:cleared", "discard loaded conversations on logout")?;
    let threads = suite("meet/modules/73_threads.js")?;
    require_text(&send, "var roomId = MM.state.roomId;", "send captures origin room")?;
    require_text(&send, "active !== MM.composerKey()", "stop uploads after a recipient change")?;
    require_text(&send, "threadRoot ? [] : MM.state.pendingAttachments.slice()", "thread replies exclude main files")?;
    require_text(&rooms, "MM.clearStagedFiles()", "release attachments on room switch")?;
    require_text(&send, "if (roomId !== MM.state.roomId) return null;", "off-room ack skips reload")?;
    require_text(&send, "lastFailedSend.payload.client_message_id", "retry reuses client id")?;
    require_text(&send, "lastFailedSend.payload.channel_id === channel", "retry stays in the original channel")?;
    require_text(&send, "MM.clearDraft(roomId, draftThread, channel)", "ack clears only the submitted draft")?;
    require_text(&state, "roomId, channel || null, threadRoot || null", "keep channel drafts distinct")?;
    require_text(&rooms, "saveComposerDrafts", "room switch saves outgoing composer")?;
    require_text(&rooms, "restoreComposerDraft", "room switch restores destination draft")?;
    require_text(&threads, "MM.loadDraft(MM.state.roomId, MM.state.threadRoot)", "thread restores its own draft")?;
    require_text(&threads, "thread !== MM.state.threadRoot", "late loads stay in the original thread")?;
    require_text(&rooms, "if (room !== MM.state.roomId) return []", "do not import members from a former room")?;
    Ok(())
}
