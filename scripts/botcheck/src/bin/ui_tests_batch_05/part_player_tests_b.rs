use super::*;

#[test]
pub(crate) fn issue_3387_player_close_and_rapid_switch_release_media() {
    let mut c = Checker::new();
    let mut player = PlayerModel::new(MockServer::default());
    {
        let mut video = player.video.borrow_mut();
        video.paused = false;
        video.current_time = 12.0;
        video.duration = 100.0;
        video.volume = 0.5;
    }
    player.player = Some(player.video.clone());
    player.blob_url = Some("blob:old".to_string());
    player.current = Some(PlEntry {
        path: "a.mp3".to_string(),
        name: "A".to_string(),
        kind: "audio".to_string(),
        size: 0,
    });

    player.stop_playback();
    {
        let video = player.video.borrow();
        c.check(video.paused, "closing pauses the media element");
        c.check(
            video.removed_attributes.iter().any(|name| name == "src"),
            "closing removes the media source",
        );
    }
    c.check(
        player
            .calls
            .iter()
            .any(|call| call.method == "revoke" && call.url == "blob:old"),
        "closing revokes the blob URL",
    );
    c.check(player.player.is_none(), "closing clears the player reference");
    c.check(player.blob_url.is_none(), "closing clears the blob reference");

    // Rapid A/B: the next entry stops A synchronously before it becomes current.
    let old = player.video.clone();
    {
        let mut old_guard = old.borrow_mut();
        old_guard.paused = false;
        old_guard.current_time = 55.0;
    }
    player.player = Some(old.clone());
    player.blob_url = Some("blob:A".to_string());
    player.current = Some(PlEntry {
        path: "a.mp3".to_string(),
        name: "A".to_string(),
        kind: "audio".to_string(),
        size: 0,
    });
    let next = PlEntry {
        path: "b.mp3".to_string(),
        name: "B".to_string(),
        kind: "audio".to_string(),
        size: 1,
    };
    player.play_entry_start(&next);
    c.check(
        old.borrow().paused,
        "switching to B stops A first",
    );
    c.check(
        player
            .current
            .as_ref()
            .map(|current| current.path.as_str())
            == Some("b.mp3"),
        "B becomes the current entry",
    );
    c.check(
        player
            .calls
            .iter()
            .any(|call| call.method == "revoke" && call.url == "blob:A"),
        "the previous blob is revoked on the switch",
    );
    c.finish();
}

#[test]
pub(crate) fn issue_3387_player_controls_and_error_states() {
    let mut c = Checker::new();
    let mut player = PlayerModel::new(MockServer::default());
    {
        let mut media = player.video.borrow_mut();
        media.paused = true;
        media.current_time = 12.0;
        media.duration = 100.0;
        media.volume = 0.5;
        media.muted = false;
    }
    player.player = Some(player.video.clone());

    player.toggle_play_pause();
    c.check(
        !player.video.borrow().paused,
        "Play starts the current media",
    );
    player.toggle_play_pause();
    c.check(
        player.video.borrow().paused,
        "Pause stops the current media",
    );
    player.toggle_mute();
    c.check(
        player.video.borrow().muted,
        "Mute toggles the media",
    );
    player.set_volume(0.0);
    c.check(
        player.video.borrow().volume == 0.0,
        "the volume control reaches zero",
    );
    player.set_volume(50.0);
    c.check(
        player.video.borrow().volume == 0.5,
        "the volume control sets the level",
    );
    c.check(
        !player.video.borrow().muted,
        "raising the volume unmutes",
    );

    player.toggle_fullscreen();
    c.check(
        player.fullscreen_requests == 1,
        "Fullscreen requests the player container",
    );
    player.fullscreen_element = Some("player-container".to_string());
    player.toggle_fullscreen();
    c.check(
        player.fullscreen_exits == 1,
        "Fullscreen exits when already active",
    );

    player.queue = vec![
        PlItem {
            id: None,
            media_path: Some("a.mp3".to_string()),
            path: None,
            title: Some("A".to_string()),
            name: None,
            kind: Some("audio".to_string()),
            size: 0,
        },
        PlItem {
            id: None,
            media_path: Some("b.mp3".to_string()),
            path: None,
            title: Some("B".to_string()),
            name: None,
            kind: Some("audio".to_string()),
            size: 0,
        },
    ];
    player.queue_index = 0;
    player.override_play_entry = true;
    player.queue_step(1, false);
    c.check(
        player
            .captured_played
            .as_ref()
            .map(|played| played.path.as_str())
            == Some("b.mp3"),
        "Next advances to the following queue item",
    );
    c.check(
        player.queue_index == 1,
        "Next updates the queue index",
    );

    player.render_library_error(&PlError {
        status: Some(401),
        ..PlError::default()
    });
    c.check(
        regex_matches(r"Sign in to view your Drive media", &player.library_text),
        "a 401 library failure asks the user to sign in",
    );
    player.render_library_error(&PlError {
        status: Some(403),
        ..PlError::default()
    });
    c.check(
        regex_matches(r"do not have permission", &player.library_text),
        "a 403 library failure explains the missing permission",
    );
    player.online = false;
    player.render_library_error(&PlError {
        code: Some("offline".to_string()),
        ..PlError::default()
    });
    c.check(
        regex_matches(r"You are offline", &player.library_text),
        "an offline failure has its own state",
    );
    c.finish();
}

#[test]
pub(crate) fn issue_3387_player_source_contracts() {
    let mut c = Checker::new();
    let responsive = read_repo("botui/ui/suite/player/player-responsive.css");
    c.contains(
        &responsive,
        "@media (max-width: 420px)",
        "the player keeps a 390px-class breakpoint",
    );
    c.contains(
        &responsive,
        ".player-app.library-open .player-sidebar",
        "the library becomes a drawer on narrow screens",
    );
    c.contains(
        &responsive,
        ".player-app.queue-open .playlist-panel",
        "the queue becomes a drawer on narrow screens",
    );
    let html = read_repo("botui/ui/suite/player/player.html");
    for id in [
        "playerSearch",
        "queue-now-playing",
        "queue-banner",
        "playlist-items",
        "player-next",
    ] {
        c.contains(
            &html,
            &format!("id=\"{id}\""),
            &format!("markup exposes {id}"),
        );
    }

    let state_src = read_repo("botui/ui/suite/player/modules/01_state.js");
    let library_src = read_repo("botui/ui/suite/player/modules/02_library.js");
    let transport_src = read_repo("botui/ui/suite/player/modules/03b_transport.js");
    let playback_src = read_repo("botui/ui/suite/player/modules/03_playback.js");
    let queue_src = read_repo("botui/ui/suite/player/modules/04_queue.js");
    let playlists_src = read_repo("botui/ui/suite/player/modules/05_playlists.js");

    for marker in [
        "const PL_INLINE_DOCS = [\"pdf\", \"txt\", \"md\", \"csv\", \"json\"];",
        "function plHttpMessage",
        "player-sign-in-drive-media",
        "player-forbidden",
        "function plFormatTime",
        "function plFormatBytes",
        "function plKindFor",
    ] {
        c.contains(&state_src, marker, &format!("01_state.js keeps {marker}"));
    }
    for marker in [
        "function plLibraryMatches",
        "function plRenderLibrary",
        "function plRenderLibraryError",
        "No media in your Drive yet",
        "player-sign-in-drive-media",
        "player-forbidden",
        "player-offline",
    ] {
        c.contains(&library_src, marker, &format!("02_library.js keeps {marker}"));
    }
    for marker in [
        "function plIsPlayable",
        "PL_INLINE_DOCS.indexOf(plExtension(name)) !== -1",
        "function plNextPlayable",
        "function plItemName",
    ] {
        c.contains(&transport_src, marker, &format!("03b_transport.js keeps {marker}"));
    }
    for marker in [
        "function plRevokeBlob",
        "URL.revokeObjectURL(PL.blobUrl)",
        "function plStopPlayback",
        "media.removeAttribute(\"src\")",
        "PL.player = null",
        "function plPlayEntry",
        "plStopPlayback();",
        "function plTogglePlayPause",
        "function plToggleMute",
        "function plSetVolume",
        "function plToggleFullscreen",
        "container.requestFullscreen()",
        "document.exitFullscreen()",
    ] {
        c.contains(&playback_src, marker, &format!("03_playback.js keeps {marker}"));
    }
    for marker in [
        "function plRenderQueue",
        "\"up-next\"",
        "player-playable\", \"Playable\"",
        "Could not save the new order: {error}",
        "Could not remove the item: {error}",
        "function plQueueMoveTo",
        "function plQueueRemove",
        "function plQueueStep",
        "function plPersistOrder",
        "/reorder",
        "method: \"PUT\"",
    ] {
        c.contains(&queue_src, marker, &format!("04_queue.js keeps {marker}"));
    }
    for marker in [
        "function plLoadPlaylists",
        "/api/player/playlists",
        "function plOpenPlaylist",
    ] {
        c.contains(&playlists_src, marker, &format!("05_playlists.js keeps {marker}"));
    }
    c.finish();
}

