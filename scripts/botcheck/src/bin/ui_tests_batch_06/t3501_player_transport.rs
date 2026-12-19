use super::common::{check, regex, suite_file};
use super::player_model::{Current, Media, MediaItem, Playlist, PlaylistItem, Player, QueueItem};

#[test]
fn issue_3501_pointer_keyboard_seek_and_non_seekable_state() {
    let mut app = Player::new();
    app.track_width = 200.0;
    let media = Media::stub(1, 100.0, 40.0);
    app.player = Some(media);
    app.seekable = Some(true);

    app.pointer_down(50.0);
    check((app.time() - 25.0).abs() < 1e-9, "pointerdown seeks to the clicked ratio");
    app.pointer_move(100.0);
    check((app.time() - 50.0).abs() < 1e-9, "pointermove preview/scrub updates the target");
    app.pointer_up();
    app.track_keydown("ArrowRight");
    check((app.time() - 55.0).abs() < 1e-9, "ArrowRight seeks forward five seconds");
    app.track_keydown("ArrowLeft");
    check((app.time() - 50.0).abs() < 1e-9, "ArrowLeft seeks back five seconds");
    app.track_keydown("Home");
    check(app.time() == 0.0, "Home seeks to the start");
    app.track_keydown("End");
    check((app.time() - 100.0).abs() < 1e-9, "End seeks to the duration");

    if let Some(active) = app.player.clone() {
        app.update_seek_availability(&active);
    }
    check(app.track_aria_disabled.as_deref() == Some("false"), "a seekable source enables the track");

    app.seekable = Some(false);
    if let Some(active) = app.player.as_mut() {
        active.current_time = 40.0;
    }
    app.pointer_down(150.0);
    check(app.time() == 40.0, "a non-seekable source ignores pointer seeks");
    app.track_keydown("ArrowRight");
    check(app.time() == 40.0, "a non-seekable source ignores arrow seeks");
    app.doc_keydown("ArrowRight", false);
    check(app.time() == 40.0, "the page keyboard also refuses a non-seekable source");
    check(
        regex("cannot be seeked").is_match(&app.status_text),
        "the non-seekable state is announced",
    );

    let stalled = Media::stub(2, 0.0, 0.0);
    app.update_seek_availability(&stalled);
    check(app.track_aria_disabled.as_deref() == Some("true"), "an unknown duration disables seeking");
    check(app.track_not_seekable, "the track carries the non-seekable style");
    check(app.preview_hidden, "the target-time preview is hidden when seeking is unavailable");

    if let Some(active) = app.player.as_mut() {
        active.current_time = 40.0;
    }
    app.seekable = Some(true);
    app.doc_keydown("ArrowRight", false);
    check((app.time() - 50.0).abs() < 1e-9, "ArrowRight on the page seeks forward ten seconds");
    if let Some(active) = app.player.as_mut() {
        active.current_time = 40.0;
    }
    app.doc_keydown("ArrowLeft", false);
    check((app.time() - 30.0).abs() < 1e-9, "ArrowLeft on the page seeks back ten seconds");
    app.doc_keydown("ArrowUp", false);
    let up_volume = app.player.as_ref().map(|active| active.volume).unwrap_or(0.0);
    check((up_volume - 0.6).abs() < 1e-9, "ArrowUp raises the volume");
    if let Some(active) = app.player.as_mut() {
        active.current_time = 40.0;
    }
    app.doc_keydown("ArrowDown", false);
    let down_volume = app.player.as_ref().map(|active| active.volume).unwrap_or(0.0);
    check((down_volume - 0.5).abs() < 1e-9, "ArrowDown lowers the volume");
    app.doc_keydown("ArrowRight", true);
    check(app.time() == 40.0, "typing in an input never seeks the media");
}

#[test]
fn issue_3501_resume_and_missing_recovery() {
    let mut app = Player::new();
    let mut media = Media::stub(1, 100.0, 0.0);
    app.current = Some(Current { path: "a/mix.mp3".into(), name: "Mix".into() });
    app.storage.insert("gb-player-position:a/mix.mp3".into(), "42".into());
    app.restore_position(&mut media);
    check(media.current_time == 42.0, "a saved position is restored after reopening");
    check(
        regex("Resuming at 0:42").is_match(&app.status_text),
        "the restored position is announced",
    );

    media.current_time = 0.0;
    app.storage.insert("gb-player-position:a/mix.mp3".into(), "98".into());
    app.restore_position(&mut media);
    check(media.current_time == 0.0, "a position at the end is not restored");

    let mut short = Media::stub(2, 5.0, 0.0);
    app.current = Some(Current { path: "short.mp3".into(), name: "Short".into() });
    app.restore_position(&mut short);
    check(short.current_time == 0.0, "a source too short to resume starts clean");

    media.current_time = 50.0;
    app.player = Some(media.clone());
    app.current = Some(Current { path: "a/mix.mp3".into(), name: "Mix".into() });
    app.save_current_position();
    check(
        app.storage.get("gb-player-position:a/mix.mp3").map(String::as_str) == Some("50"),
        "playing saves the current position",
    );
    if let Some(active) = app.player.as_mut() {
        active.current_time = 97.0;
    }
    app.save_current_position();
    check(
        app.storage.get("gb-player-position:a/mix.mp3").is_none(),
        "reaching the end clears the saved position",
    );

    app.queue = vec![
        QueueItem { path: "gone.mp3".into(), name: "Gone".into() },
        QueueItem { path: "next.mp3".into(), name: "Next".into() },
    ];
    app.queue_index = 0;
    app.current = Some(Current { path: "gone.mp3".into(), name: "Gone".into() });
    app.skipped_missing = 0;
    app.override_queue_step = true;
    app.handle_missing_item("gone.mp3");
    let paths: Vec<&str> = app.queue.iter().map(|item| item.path.as_str()).collect();
    check(paths == vec!["next.mp3"], "the missing item is removed from the queue");
    check(app.current.is_none(), "the missing item stops being current");
    check(app.last_step == Some((1, true)), "recovery automatically steps to the next item");
    check(
        regex("Skipping to the next playable item").is_match(&app.status_text),
        "the missing item is explained inline",
    );
}

#[test]
fn issue_3501_reorder_never_restarts_and_chat_handoff_stays_narrow() {
    let mut app = Player::new();
    let media = Media::stub(1, 100.0, 55.0);
    app.player = Some(media);
    app.playlist = Some(Playlist {
        id: "pl1".into(),
        items: vec![
            PlaylistItem { id: "a".into(), media_path: "a.mp3".into() },
            PlaylistItem { id: "b".into(), media_path: "b.mp3".into() },
            PlaylistItem { id: "c".into(), media_path: "c.mp3".into() },
        ],
    });
    app.queue_index = 0;
    app.current = Some(Current { path: "a.mp3".into(), name: "A".into() });
    app.render_queue();
    app.queue_move_to("c", 0);
    check(app.player.as_ref().map(|item| item.id) == Some(1), "reordering keeps the same media element");
    check(app.time() == 55.0, "reordering never seeks or restarts playback");
    check(app.queue_index == 0, "reordering keeps the current queue index");
    check(app.playlist_rows == vec!["c", "a", "b"], "the upcoming items are reordered");
    check(app.put_calls == 1, "the new order is persisted once");
    check(
        app.last_put_ids.as_ref().map(|ids| ids.iter().map(String::as_str).collect::<Vec<_>>())
            == Some(vec!["c", "a", "b"]),
        "the persisted order matches the rendered queue",
    );
    check(
        app.playlist
            .as_ref()
            .map(|playlist| playlist.items.iter().map(|item| item.media_path.as_str()).collect::<Vec<_>>())
            == Some(vec!["c.mp3", "a.mp3", "b.mp3"]),
        "reordering keeps each item's media path",
    );

    let mut handoff = Player::new();
    handoff.player = Some(Media::stub(1, 100.0, 65.0));
    handoff.current = Some(Current { path: "a/mix.mp3".into(), name: "Mix".into() });
    handoff.media_library = vec![MediaItem { path: "a/mix.mp3".into(), name: "Mix".into() }];
    handoff.ask_about_playback();
    let mounted = handoff.mounted.clone();
    check(mounted.is_some(), "the playback point opens the shared Chat handoff");
    let Some(mounted) = mounted else {
        return;
    };
    check(mounted.id == "player-playback", "the handoff has a stable slot");
    check(mounted.entity_type == "app", "the handoff entity is the app, not a URL");
    check(mounted.entity_name == "Mix", "the handoff carries the media name");
    check(mounted.context == "Mix at 1:05", "the handoff carries only the playback timestamp");
    let allowed = handoff.recheck(&mounted);
    check(allowed.0, "access is rechecked for a media still in the library");
    handoff.media_library.clear();
    let denied = handoff.recheck(&mounted);
    check(!denied.0, "a removed media fails the access recheck");
    check(
        denied.1.as_deref().map(|message| message.contains("no longer in your library")).unwrap_or(false),
        "the denied recheck explains why",
    );
    check(handoff.post_calls == 0, "the handoff never posts or sends automatically");

    let init = suite_file("player/modules/99_init.js");
    for token in ["pointerdown", "pointermove", "ArrowRight", "ArrowLeft", "Home", "End"] {
        check(init.contains(token), &format!("the transport binds {token}"));
    }
    let transport = suite_file("player/modules/03b_transport.js");
    check(transport.contains("media.seekable"), "seek availability follows media.seekable");
    let html = suite_file("player/player.html");
    check(html.contains("id=\"seek-preview\""), "markup exposes the target-time preview");
    check(html.contains("id=\"player-next\""), "markup exposes Up next");
}
