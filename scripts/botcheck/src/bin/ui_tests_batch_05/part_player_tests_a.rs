use super::*;

pub(crate) fn player_playlist_item(id: &str, path: &str, title: &str, kind: Option<&str>) -> PlItem {
    PlItem {
        id: Some(id.to_string()),
        media_path: Some(path.to_string()),
        path: None,
        title: Some(title.to_string()),
        name: None,
        kind: kind.map(|value| value.to_string()),
        size: 0,
    }
}

pub(crate) fn player_playlist(items: Vec<PlItem>) -> Playlist {
    Playlist {
        id: "pl1".to_string(),
        name: "Mix".to_string(),
        items,
    }
}

#[test]
pub(crate) fn issue_3387_player_library_states() {
    let mut c = Checker::new();
    let mut player = PlayerModel::new(MockServer::default());
    player.media = vec![
        PlMedia { name: "mix.mp3".to_string(), path: "a/mix.mp3".to_string(), kind: "audio".to_string(), size: 1000 },
        PlMedia { name: "clip.mp4".to_string(), path: "a/clip.mp4".to_string(), kind: "video".to_string(), size: 2000 },
        PlMedia { name: "shot.png".to_string(), path: "a/shot.png".to_string(), kind: "image".to_string(), size: 3000 },
        PlMedia { name: "readme.pdf".to_string(), path: "a/readme.pdf".to_string(), kind: "document".to_string(), size: 4000 },
    ];
    player.filter = "all".to_string();
    player.query.clear();

    player.set_query("mix");
    c.check(
        player.library_rows.len() == 1
            && player.library_rows[0].path == "a/mix.mp3",
        "search narrows the library to the matching file",
    );

    player.set_query("");
    player.set_filter("video");
    c.check(
        player.library_rows.len() == 1 && player.library_rows[0].kind == "video",
        "the source filter keeps only video and the row carries the video kind",
    );

    player.set_query("absent");
    c.check(
        regex_matches(r"No .*files match", &player.library_text),
        "a query with no hits says so instead of inventing rows",
    );

    player.media.clear();
    player.filter = "all".to_string();
    player.query.clear();
    player.render_library();
    c.check(
        regex_matches(r"No media in your Drive yet", &player.library_text),
        "an empty library has its own honest empty state",
    );

    let audio = PlItem {
        id: None,
        media_path: None,
        path: Some("a/mix.mp3".to_string()),
        title: None,
        name: None,
        kind: None,
        size: 0,
    };
    c.check(pl_is_playable_item(&audio), "audio is playable");
    let doc = PlItem {
        path: Some("a/readme.pdf".to_string()),
        ..audio.clone()
    };
    c.check(pl_is_playable_item(&doc), "an inline document is playable");
    let zip = PlItem {
        path: Some("a/archive.zip".to_string()),
        ..audio.clone()
    };
    c.check(
        !pl_is_playable_item(&zip),
        "unsupported media is not claimed to be playable",
    );
    c.finish();
}

#[test]
pub(crate) fn issue_3387_player_now_playing_and_up_next() {
    let mut c = Checker::new();
    let mut player = PlayerModel::new(MockServer::default());
    let items = vec![
        player_playlist_item("a", "a/mix.mp3", "Mix", None),
        player_playlist_item("b", "a/clip.mp4", "Clip", Some("video")),
        player_playlist_item("c", "a/notes.zip", "Notes", None),
    ];
    player.playlist = Some(player_playlist(items.clone()));
    player.queue = items;
    player.queue_index = 0;
    player.current = Some(PlEntry {
        path: "a/mix.mp3".to_string(),
        name: "Mix".to_string(),
        kind: String::new(),
        size: 0,
    });
    player.render_queue();

    c.check(player.queue_rows.len() == 3, "every queued item is rendered");
    c.check(
        player.now_playing_text.contains("Mix"),
        "Now playing names the active media",
    );
    c.check(
        player.queue_rows[1].classes.contains("up-next"),
        "the next playable item is highlighted",
    );
    c.check(
        player.queue_rows[1].text.contains("Playable"),
        "the next item says whether it is playable",
    );
    c.check(
        !player.queue_rows[2].classes.contains("up-next"),
        "an unsupported item is not highlighted as the next playable one",
    );
    c.check(
        player
            .next_playable()
            .and_then(|item| item.title)
            .as_deref()
            == Some("Clip"),
        "next skips the unsupported zip and picks the video",
    );
    c.finish();
}

#[test]
pub(crate) fn issue_3387_player_failed_reorder_rolls_back_and_retries() {
    let mut c = Checker::new();
    let mut player = PlayerModel::new(MockServer {
        fail_put: true,
        ..MockServer::default()
    });
    player.playlist = Some(player_playlist(vec![
        player_playlist_item("a", "a.mp3", "A", None),
        player_playlist_item("b", "b.mp3", "B", None),
        player_playlist_item("c", "c.mp3", "C", None),
    ]));
    player.queue_index = -1;
    player.render_queue();

    let pending = player.queue_move_to_optimistic("c", 0);
    c.check(
        player.queue_ids() == vec!["c", "a", "b"],
        "the optimistic reorder is visible immediately",
    );
    let Some(pending) = pending else {
        assert!(false, "reorder produces a pending write");
        return;
    };
    player.persist_order(pending.0, pending.1);

    c.check(
        player.queue_ids() == vec!["a", "b", "c"],
        "a refused reorder restores the previous order",
    );
    c.check(
        !player.banner.hidden,
        "the failure is shown inline",
    );
    c.check(
        player
            .banner
            .message
            .as_deref()
            .map(|message| message.contains("Could not save the new order"))
            .unwrap_or(false),
        "the banner explains the failed write",
    );
    c.check(
        player.banner.retry.is_some(),
        "the failure offers a Retry action",
    );

    player.server.fail_put = false;
    player.click_banner_retry();
    c.check(
        player.queue_ids() == vec!["c", "a", "b"],
        "Retry applies the requested order again",
    );
    c.check(
        player.banner.hidden,
        "a successful retry clears the banner",
    );
    let put = player
        .calls
        .iter()
        .filter(|call| call.method == "PUT")
        .last()
        .cloned();
    c.check(
        put.as_ref().map(|call| call.url.as_str())
            == Some("/api/player/playlists/pl1/reorder"),
        "retry uses the reorder endpoint",
    );
    let body_ok = put
        .and_then(|call| call.body)
        .and_then(|body| serde_json::from_str::<Value>(&body).ok())
        .map(|value| value["item_ids"] == json!(["c", "a", "b"]))
        .unwrap_or(false);
    c.check(body_ok, "retry posts the requested item order");
    c.finish();
}

#[test]
pub(crate) fn issue_3387_player_failed_removal_rolls_back_and_retries() {
    let mut c = Checker::new();
    let mut player = PlayerModel::new(MockServer {
        fail_delete: true,
        playlists_payload: vec![json!({"id": "pl1", "name": "Mix", "item_count": 2})],
        ..MockServer::default()
    });
    player.playlist = Some(player_playlist(vec![
        player_playlist_item("a", "a.mp3", "A", None),
        player_playlist_item("b", "b.mp3", "B", None),
        player_playlist_item("c", "c.mp3", "C", None),
    ]));
    player.queue_index = -1;
    player.playlists = vec![json!({"id": "pl1", "name": "Mix"})];
    player.render_queue();

    player.queue_remove("b");
    c.check(
        player.queue_ids() == vec!["a", "b", "c"],
        "a refused removal restores the removed item",
    );
    c.check(
        player
            .banner
            .message
            .as_deref()
            .map(|message| message.contains("Could not remove the item"))
            .unwrap_or(false),
        "the failed removal is explained",
    );
    c.check(
        player.banner.retry.is_some(),
        "the failed removal offers Retry",
    );

    player.server.fail_delete = false;
    player.click_banner_retry();
    c.check(
        player.queue_ids() == vec!["a", "c"],
        "Retry removes the item and reloads the playlist",
    );
    c.check(
        player.banner.hidden,
        "the banner clears after the retried removal",
    );
    c.finish();
}

