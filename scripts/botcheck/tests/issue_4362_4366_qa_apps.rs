//! Offline Rust contracts for the #4362-#4366 QA review fixes:
//! Plugins command discovery/installation, Terminal tab isolation/Find/reconnect,
//! Virtual Desktop find/disconnect/resume, JukeBox station playback/recovery
//! and Player library playback/playlist/document viewing. Reads shipped source
//! files only; no Node, Python, browser or server is started.

use std::env;
use std::fs;
use std::path::PathBuf;

fn repo_file(relative: &str) -> String {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    fs::read_to_string(root.join(relative))
        .unwrap_or_else(|error| panic!("cannot read {relative}: {error}"))
}

fn assert_contains(source: &str, needle: &str, label: &str) {
    assert!(source.contains(needle), "{label}: missing `{needle}`");
}

#[test]
fn plugins_detail_preview_targets_and_single_install() {
    let page = repo_file("botui/ui/suite/plugins/plugins.html");
    let workflow = repo_file("botui/ui/suite/plugins/plugins-workflow.js");
    let render = repo_file("botserver/crates/botdesigner/src/plugin_manifest/render.rs");
    let handlers = repo_file("botserver/crates/botdesigner/src/plugin_manifest/handlers.rs");

    assert_contains(
        &page,
        r#"class="plugin-detail-body" id="plugin-detail-body""#,
        "detail body id matches el('plugin-detail-body')",
    );
    assert_contains(
        &page,
        r#"class="plugin-preview-body" id="plugin-preview-body""#,
        "preview body id matches el('plugin-preview-body')",
    );
    assert_contains(&workflow, "var body = el('plugin-preview-body');", "preview renders into DOM");
    assert_contains(&workflow, "var body = el('plugin-detail-body');", "details render into DOM");
    assert_contains(&workflow, "var installing = false;", "install has an in-flight guard");
    assert_contains(
        &workflow,
        "if (installing || !pendingFile || !supported()) return;",
        "confirm cannot submit twice",
    );
    assert_contains(&workflow, "installing = true;", "request is marked in flight");
    assert_contains(&workflow, "commitList(parsed);", "confirmed list replaces the page");
    assert_contains(&workflow, "uploadOutcome(parsed.root, name, version)", "success checks card version");
    assert_contains(&render, r#"data-plugin-functions="{funcs_attr}""#, "card carries function names");
    assert_contains(&handlers, "Some(\"installed\")", "server marks only confirmed installs");
}

#[test]
fn terminal_find_escape_and_tab_scoped_status() {
    let toolbar = repo_file("botui/ui/suite/js/terminal-toolbar.js");
    let terminal = repo_file("botui/ui/suite/js/terminal.js");
    let find = repo_file("botui/ui/suite/js/terminal-find.js");
    let session = repo_file("botui/ui/suite/js/terminal-session.js");

    assert_contains(
        &toolbar,
        "if (event.key !== \"Escape\" || !app.findBar || app.findBar.hidden) return;",
        "Escape only closes an open find bar",
    );
    assert_contains(&toolbar, "app.closeFind();", "Escape restores terminal focus");
    assert_contains(&toolbar, "}, true);", "Escape is captured before xterm input");
    assert_contains(
        &terminal,
        "var dims = size || (tab && tab.term && typeof tab.term.cols === \"number\"",
        "status dimensions follow the active tab",
    );
    assert_contains(
        &find,
        "app.findInput.value = tab.search.query || \"\";",
        "find query is per tab",
    );
    assert_contains(&find, "var tab = app.activeTab();", "find reads active tab");
    assert_contains(&session, "if (tab.intentional || tab.failureShown || tab.state === \"error\" || tab.state === \"unavailable\" || tab.state === \"disconnected\") return;", "deliberate disconnect stays closed");
    assert_contains(&terminal, "tab.intentional = false;", "reconnect is explicit");
    assert_contains(&terminal, "Starting a new shell", "reconnect starts a fresh shell");
}

#[test]
fn vdi_find_cleanup_and_transport_event_isolation() {
    let find = repo_file("botui/ui/suite/desktop/vdi-modules/08_session_find.js");
    let sessions = repo_file("botui/ui/suite/desktop/vdi-modules/02_sessions.js");
    let rail = repo_file("botui/ui/suite/desktop/vdi-modules/06_session_rail.js");

    assert_contains(&find, "if (currentList) currentList.innerHTML = \"\";", "inactive find clears current rows");
    assert_contains(&find, "if (savedList) savedList.innerHTML = \"\";", "inactive find clears saved rows");
    assert_contains(&find, "if (currentGroup) currentGroup.hidden = true;", "inactive find hides groups");
    assert_contains(&find, "function stateLabel(state)", "search matches visible state label");
    assert_contains(&find, "VDI.openRowDetail(isSession ? \"session\" : \"connection\",", "keyboard opens detail only");

    assert_contains(&sessions, "var adapter = session.adapter;\n    session.adapter = null;", "old adapter detached before disconnect");
    assert_contains(&sessions, "var ws = session.ws;\n    session.ws = null;", "old ws detached before close");
    assert_contains(&sessions, "if (session.reconnectTimer) return;", "duplicate drop does not stack timers");
    assert_contains(&sessions, "if (session.adapter !== adapter || session.manualClose) return;", "stale adapter events ignored");
    assert_contains(&sessions, "if (session.ws !== ws || session.manualClose) return;", "stale ws messages ignored");
    assert_contains(&sessions, "if (session.ws !== ws) return;", "stale ws close ignored");
    assert_contains(&sessions, "if (session.manualClose) return;\n    var loadingEl", "late connect cannot claim ready");
    assert_contains(&sessions, "session.manualClose = true;", "disconnect prevents auto reconnect");
    assert_contains(&sessions, "VDI.resumeSession = resumeSession;", "explicit resume stays available");
    assert_contains(&rail, "VDI.confirmEnd(candidate, end);", "End requires confirmation");
}

#[test]
fn jukebox_station_recovery_and_stop_generation() {
    let page_js = repo_file("botui/ui/suite/jukebox/jukebox.js");
    let playback = repo_file("botui/ui/suite/jukebox/modules/04_playback.js");

    assert_contains(&page_js, "retrying: false,", "retry tracks an in-flight attempt");
    assert_contains(&page_js, "if (retryButton) retryButton.disabled = !!state.retrying;", "retry disables while checking");
    assert_contains(&playback, "if (state.retrying) return;", "retry starts once");
    assert_contains(&playback, "state.retryGenre = value;", "chosen genre stays recoverable offline");
    assert_contains(&playback, "jukebox-engine-unavailable-title", "offline reason is shown");
    assert_contains(&playback, "state.token += 1;", "stop invalidates in-flight work");
    assert_contains(&playback, "state.pending = null;", "stop drops the pending job");
    assert_contains(&playback, "if (state.pending !== pending || token !== state.token) return;", "late poll result ignored");
    assert_contains(&playback, "audio.pause();", "failure stops audio");
    assert_contains(&playback, "await startStation();", "retry starts the station once");
}

#[test]
fn player_media_switching_documents_and_playlist_reorder() {
    let playback = repo_file("botui/ui/suite/player/modules/03_playback.js");
    let queue = repo_file("botui/ui/suite/player/modules/04_queue.js");
    let transport = repo_file("botui/ui/suite/player/modules/03b_transport.js");

    assert_contains(&playback, "media.onplay = null;", "old play handler cleared on switch");
    assert_contains(&playback, "media.onpause = null;", "old pause handler cleared on switch");
    assert_contains(&playback, "media.onratechange = null;", "old rate handler cleared on switch");
    assert_contains(&playback, "media.onvolumechange = null;", "old volume handler cleared on switch");
    assert_contains(&playback, "if (PL.player !== media) return;", "stale media events cannot update controls");
    assert_contains(&playback, "plShowTextDocument(value, entry.name);", "text document keeps file name");
    assert_contains(&playback, "plShowAudio(PL.blobUrl);", "audio is the only playing media");
    assert_contains(&playback, "plShowVideo(PL.blobUrl);", "video is the only playing media");
    assert_contains(&transport, "PL_INLINE_DOCS.indexOf(plExtension(name))", "supported documents are viewable");
    assert_contains(&queue, "const insertAt = from < to ? to - 1 : to;", "drag before target moves down correctly");
    assert_contains(&queue, "PL.playlist.items = previous;", "refused reorder restores previous order");
    assert_contains(
        &queue,
        "plApplyOrder(desiredIds);\n                plPersistOrder(previous, desiredIds);",
        "retry reapplies the desired order once",
    );
    assert_contains(&queue, "PL.current.kind === \"document\" ? \"player-queue-viewing\"", "documents show as viewed");
    assert_contains(
        &queue,
        "/api/player/playlists/\" + encodeURIComponent(PL.playlist.id) + \"/items/\"",
        "removing an entry only touches the playlist",
    );
}
