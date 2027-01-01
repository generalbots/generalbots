//! Offline Rust contracts for #4409 (Player global shortcuts and reconnect
//! callback ownership). Reads shipped sources only; no Node, Python, browser
//! or server is started.

use std::env;
use std::fs;
use std::path::PathBuf;

fn repo_file(relative: &str) -> String {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    fs::read_to_string(root.join(relative)).unwrap_or_else(|error| panic!("cannot read {relative}: {error}"))
}

fn assert_contains(source: &str, needle: &str, label: &str) {
    assert!(source.contains(needle), "{label}: missing `{needle}`");
}

fn assert_not_contains(source: &str, needle: &str, label: &str) {
    assert!(!source.contains(needle), "{label}: forbidden `{needle}`");
}

#[test]
fn player_global_handlers_are_owner_scoped_and_removable() {
    let html = repo_file("botui/ui/suite/player/player.html");
    assert_contains(
        &html,
        "/suite/player/modules/01b_lifecycle.js",
        "player fragment loads the lifecycle owner module",
    );

    let lifecycle = repo_file("botui/ui/suite/player/modules/01b_lifecycle.js");
    assert_contains(&lifecycle, "\"use strict\";", "lifecycle module is strict");
    assert_contains(&lifecycle, "function plOwnerInstanceKey", "owner resolves the exact window instance");
    assert_contains(&lifecycle, "GBAppLifecycle.instanceId", "instance identity comes from GBAppLifecycle");
    assert_contains(&lifecycle, "GBAppLifecycle.onDispose", "disposer uses the exact window key");
    assert_contains(
        &lifecycle,
        "if (typeof unsubscribe === \"function\") owner.cleanups.push(unsubscribe);",
        "instance disposer unsubscribe is released on disposal",
    );
    assert_contains(
        &lifecycle,
        "plBindOwnerEvent(owner, owner.root, \"keydown\"",
        "transport shortcuts are scoped to the Player root",
    );
    assert_contains(
        &lifecycle,
        "plBindOwnerEvent(owner, document, \"keydown\", function (event) {",
        "document fallback remains owner-scoped for Escape",
    );
    assert_contains(
        &lifecycle,
        "!plOwnerIsActive(owner) || event.key !== \"Escape\"",
        "document fallback handles Escape only",
    );
    assert_contains(&lifecycle, "target.closest(\"input, textarea, select, [contenteditable]\")", "editable fields keep native keys");
    assert_contains(
        &lifecycle,
        "target.closest(\"button, a[href], [role='button'], [role='tab'], [role='slider'], [role='checkbox'], [role='menuitem'], [role='switch']\")",
        "focused controls keep native activation",
    );
    assert_contains(&lifecycle, "plEventInOwner(owner, event.target)", "keys must belong to the owning root");
    assert_contains(&lifecycle, "function plEventInOwner", "events from another app are rejected");
    assert_contains(&lifecycle, "plOwnerWindowFocused(owner)", "body-focused keys follow the focused window");
    assert_contains(&lifecycle, "plCloseDrawers();", "Escape only acts inside the owning root");
    assert_contains(&lifecycle, "target.removeEventListener(type, handler, options)", "handler cleanup removes the listener");
    assert_contains(&lifecycle, "owner.cleanups.splice(0)", "disposal is idempotent and drains once");
    assert_contains(&lifecycle, "if (!owner || !owner.active) return;", "second dispose is a no-op");
    assert_contains(&lifecycle, "owner.controller.abort()", "outstanding owner reads are aborted");
    assert_contains(
        &lifecycle,
        "if (PL.owner === owner) {\n        if (typeof plStopPlayback === \"function\") plStopPlayback();",
        "an old disposer never stops the new owner's playback",
    );

    assert_contains(&lifecycle, "plBindOwnerEvent(owner, window, \"pagehide\"", "pagehide is owner-bound");
    assert_contains(&lifecycle, "plBindOwnerEvent(owner, window, \"beforeunload\"", "beforeunload is owner-bound");
    assert_contains(&lifecycle, "plBindOwnerEvent(owner, document, \"visibilitychange\"", "visibility is owner-bound");
    assert_contains(&lifecycle, "plBindOwnerEvent(owner, window, \"online\"", "online is owner-bound");
    assert_contains(&lifecycle, "plBindOwnerEvent(owner, window, \"offline\"", "offline is owner-bound");
    assert_contains(&lifecycle, "if (!plOwnerCanRender(owner)) return;", "online refresh requires the live owner");
    assert_contains(&lifecycle, "plLoadLibrary(owner);\n        plLoadRecent(owner);", "one reconnect refreshes both lists once");
    assert_contains(&lifecycle, "new MutationObserver", "observer watches the mounted app");
    assert_contains(&lifecycle, "document.getElementById(\"player-app\") !== owner.app", "observer uses captured owner identity");
    assert_contains(&lifecycle, "owner.observer.disconnect();", "disposal disconnects the observer");
    assert_contains(&lifecycle, "owner.observer = null;", "observer reference is dropped");

    let init = repo_file("botui/ui/suite/player/modules/99_init.js");
    assert_contains(&init, "const owner = plClaimOwner(app);", "init captures one owner");
    assert_contains(&init, "plBindKeyboard(owner);", "init binds owner keyboard");
    assert_contains(&init, "plBindLifecycle(owner);", "init binds owner lifecycle");
    assert_contains(&init, "plBindLifecycleDisposer(owner);", "init registers one owner disposer");
    assert_not_contains(&init, "document.addEventListener(\"keydown\"", "init no longer binds global keyboard");
    assert_contains(
        &init,
        "Promise.allSettled([plLoadLibrary(owner), plLoadRecent(owner), plLoadPlaylists(owner)])",
        "initial reads belong to the owner",
    );
    assert_contains(&init, "if (!plOwnerCanRender(owner)) return;\n    await plStartDeepLink(owner);", "deep link waits for the live owner");
}

#[test]
fn player_late_library_and_deep_link_work_is_guarded() {
    let state = repo_file("botui/ui/suite/player/modules/01_state.js");
    assert_contains(&state, "recentRequest: 0,", "recent loads have a request counter");
    assert_contains(&state, "function plOwnerIsActive(owner)", "owner identity is checked instead of DOM ids");

    let library = repo_file("botui/ui/suite/player/modules/02_library.js");
    assert_contains(&library, "async function plCollectMedia(owner)", "library traversal carries the owner");
    assert_contains(&library, "owner.controller ? owner.controller.signal", "library reads use the owner request controller");
    assert_contains(&library, "if (!plOwnerCanRender(owner)) return [];", "disposed traversal yields nothing");
    assert_contains(&library, "async function plLoadLibrary(owner)", "library load captures the owner");
    assert_contains(&library, "!plOwnerCanRender(owner) || request !== PL.libraryRequest", "late library results cannot render");
    assert_contains(&library, "plRenderLibraryError(error, owner);", "library errors stay with the owner");
    assert_contains(&library, "async function plLoadRecent(owner)", "recent load captures the owner");
    assert_contains(&library, "!plOwnerCanRender(owner) || request !== PL.recentRequest", "late recent results cannot render");
    assert_contains(&library, "if (!plOwnerCanRender(owner || PL.owner)) return;", "row clicks require a live owner");
    assert_contains(&library, "plPlayEntry(entry, owner || PL.owner);", "row playback carries the owner");

    let lifecycle = repo_file("botui/ui/suite/player/modules/01b_lifecycle.js");
    assert_contains(&lifecycle, "async function plStartDeepLink(owner)", "deep link captures the owner");
    assert_contains(&lifecycle, "await plPlayEntry(entry, owner);", "deep-link playback carries the owner");
    assert_contains(
        &lifecycle,
        "if (!plOwnerCanRender(owner)) return;\n    if (entry) {",
        "deep link rechecks the owner before playing or announcing",
    );

    let playback = repo_file("botui/ui/suite/player/modules/03_playback.js");
    assert_contains(&playback, "async function plPlayEntry(entry, owner)", "playback carries the owner");
    assert_contains(&playback, "const activeOwner = owner || PL.owner;", "playback defaults to the current owner");
    assert_contains(&playback, "if (!plOwnerCanRender(activeOwner)) return false;", "disposed playback cannot start");
    assert_contains(&playback, "requestId !== PL.mediaRequest || documentController.signal.aborted || !plOwnerCanRender(activeOwner)", "late responses cannot override playback");
    assert_contains(&playback, "!plOwnerCanRender(activeOwner) || (error && error.name === \"AbortError\")", "late errors cannot post stale messages");

    let playlists = repo_file("botui/ui/suite/player/modules/05_playlists.js");
    assert_contains(&playlists, "async function plLoadPlaylists(owner)", "playlist load captures the owner");
    assert_contains(&playlists, "async function plOpenPlaylist(playlistId, owner)", "playlist open captures the owner");
    assert_contains(&playlists, "if (!plOwnerCanRender(owner)) return;", "stale playlist results cannot render");
}
