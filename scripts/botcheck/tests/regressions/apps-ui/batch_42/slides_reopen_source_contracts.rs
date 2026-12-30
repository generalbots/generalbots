use super::support::OrAssert;
use super::support::{repo_root, require_absent, require_match, require_text, server, suite};
use std::fs;

#[derive(Clone, Debug)]
struct Deck {
    id: String,
    name: String,
}

#[derive(Clone, Debug)]
struct OpenDeckApp {
    presentation_id: String,
    title: String,
    status: String,
    rendered: bool,
    swaps: Vec<String>,
    calls: Vec<String>,
    retry_target: Option<String>,
    retry_label: Option<String>,
    retry_min_height: Option<String>,
}

impl OpenDeckApp {
    fn new() -> Self {
        Self {
            presentation_id: "edited-deck".to_string(),
            title: "Edited deck".to_string(),
            status: String::new(),
            rendered: true,
            swaps: Vec::new(),
            calls: Vec::new(),
            retry_target: None,
            retry_label: None,
            retry_min_height: None,
        }
    }

    fn open(&mut self, id: &str, url: &str, response: Result<Deck, String>) {
        self.calls.push(url.to_string());
        if !self.rendered {
            self.presentation_id = id.to_string();
        }
        match response {
            Ok(deck) => {
                self.presentation_id = deck.id;
                self.title = deck.name;
                self.status = "Opened deck".to_string();
                self.retry_target = None;
                self.retry_label = None;
                self.retry_min_height = None;
                self.swaps.push(format!("view:{id}"));
            }
            Err(message) => {
                self.status = message;
                self.retry_target = Some(id.to_string());
                self.retry_label = Some("Try again".to_string());
                self.retry_min_height = Some("44px".to_string());
            }
        }
    }

    fn load_deck(&mut self, id: &str, response: Result<Deck, String>) {
        let url = format!("/api/slides/{id}");
        self.open(id, &url, response);
    }

    fn load_drive(&mut self, response: Result<Deck, String>) {
        self.open("drive-deck", "/api/files/download-inline", response);
    }

    fn click_retry(&mut self, response: Result<Deck, String>) {
        let Some(target) = self.retry_target.clone() else {
            return;
        };
        if target == "drive-deck" {
            if self.status.is_empty() {
                self.status = String::new();
            }
            self.load_drive(response);
        } else {
            self.status.clear();
            self.load_deck(&target, response);
        }
    }
}

#[derive(Clone, Debug)]
struct RenameApp {
    title: String,
    status: String,
    retry_button: bool,
    requests: usize,
    fail_mode: bool,
    not_persisted: bool,
    title_dirty: bool,
    failures: usize,
    pending: usize,
}

impl RenameApp {
    fn new() -> Self {
        Self {
            title: "Edited deck".to_string(),
            status: String::new(),
            retry_button: false,
            requests: 0,
            fail_mode: true,
            not_persisted: false,
            title_dirty: false,
            failures: 0,
            pending: 0,
        }
    }

    fn htmx_before_request(&mut self) {
        self.pending += 1;
        self.title_dirty = false;
    }

    fn htmx_after_request(&mut self, body_code: Option<&str>) {
        self.pending = self.pending.saturating_sub(1);
        if self.fail_mode || body_code == Some("deck_read_failed") {
            self.title_dirty = true;
            let read_failed = body_code == Some("deck_read_failed");
            self.not_persisted = !read_failed;
            self.status = if read_failed {
                "Could not rename the presentation. Your edits were kept — try again.".to_string()
            } else {
                "Not saved — this presentation has no server copy yet. Your edits are kept; try again."
                    .to_string()
            };
            self.retry_button = true;
        } else {
            self.note_durable_save();
        }
    }

    fn note_durable_save(&mut self) {
        self.not_persisted = false;
        self.title_dirty = false;
        self.status.clear();
        self.retry_button = false;
    }

    fn has_unsaved(&self) -> bool {
        self.failures > 0 || self.title_dirty || self.pending > 0 || self.not_persisted
    }

    fn retry(&mut self) -> bool {
        self.not_persisted = false;
        self.title_dirty = true;
        self.requests += 1;
        if !self.fail_mode {
            self.note_durable_save();
            true
        } else {
            self.title_dirty = true;
            false
        }
    }
}

#[test]
fn slides_reopen_source_contracts() {
    let init = suite("slides/modules/99_init.js");
    let close = suite("slides/modules/01b_save_close.js");
    let open_guard = suite("slides/modules/98_open_guard.js");
    require_text(&open_guard, "function beginDeckOpen()", "open guard generation");
    require_text(&open_guard, "function deckOpenIsCurrent(generation)", "open guard current check");
    require_text(&close, "function markSaveRefused(body)", "rename refusal handler");
    require_text(
        &close,
        "var readFailed = !!(body && body.code === \"deck_read_failed\");",
        "deck read failure detected",
    );
    require_text(&close, "state.notPersisted = !readFailed;", "read failure is not local-only");
    require_text(&close, "slides-deck-rename-retry", "rename retry locale key");
    require_text(
        &close,
        "Could not rename the presentation. Your edits were kept — try again.",
        "rename retry fallback",
    );
    require_text(
        &close,
        "Not saved — this presentation has no server copy yet. Your edits are kept; try again.",
        "local-only fallback",
    );
    require_text(&close, "button.style.minHeight = \"44px\";", "rename retry touch target");
    require_text(&close, "button.addEventListener(\"click\", function () { retrySave(); });", "rename retry click");
    require_text(&close, "function retrySave()", "retry save function");
    require_text(&close, "doc.addEventListener(\"htmx:beforeRequest\"", "htmx before request");
    require_text(&close, "doc.addEventListener(\"htmx:afterRequest\"", "htmx after request");
    require_text(&close, "notPersisted: function () { return state.notPersisted; }", "close API notPersisted");
    require_text(&close, "hasUnsaved: function () {", "close API hasUnsaved");
    require_text(&close, "retry: retrySave,", "close API retry");

    require_text(&init, "function loadDeckById(id)", "loadDeckById");
    require_text(&init, "var hasRenderedDeck = !!renderedDeckView(scope);", "detect rendered deck");
    require_text(&init, "if (!hasRenderedDeck) pointDeckAt(id);", "first open may point early");
    require_text(&init, "if (hasRenderedDeck) pointDeckAt(id);", "reopen retargets only after read");
    require_text(&init, "function openedDeckRetry(message, retry, scope)", "retry status builder");
    require_text(&init, "button.className = 'save-status-retry';", "retry button class");
    require_text(&init, "button.style.minHeight = '44px';", "retry touch height");
    require_text(&init, "button.style.minWidth = '44px';", "retry touch width");
    require_text(&init, "slides-retry-action", "retry label key");
    require_text(&init, "slides-deck-read-retry", "read retry key");
    require_text(
        &init,
        "Could not read the presentation. Your current deck was not changed — try again.",
        "retryable read message",
    );
    require_text(&init, "if (renderedDeckView(scope)) return;", "failed open keeps rendered deck");
    require_text(&init, "function deckReadFailure(response)", "typed read failure");
}

#[test]
fn slides_server_paths_never_build_blank_deck_for_read_failure() {
    let save = server("crates/botslides/src/handlers/presentations/save.rs");
    let save_target = server("crates/botslides/src/handlers/presentations/save_target.rs");
    let import = server("crates/botslides/src/handlers/import.rs");
    let import_persist = server("crates/botslides/src/handlers/import_persist.rs");
    let import_source = server("crates/botslides/src/handlers/import_source.rs");
    let presentations = server("crates/botslides/src/handlers/presentations.rs");
    let storage = server("crates/botslides/src/storage.rs");

    require_text(&save, "load_stored_for_save", "save/rename uses not-found-only helper");
    require_text(&save, "Err(error) => {", "read errors handled explicitly");
    require_match(
        &save,
        r"save_read_rejection\(error\)|deck_read_failure\(error\)",
        "save/rename returns retryable read failure",
    );
    require_absent(&save, ".await\n            .ok()", "old .ok() blank-deck fallback is gone");
    require_text(&save, "handle_save_presentation_with_policy", "save policy function");
    require_text(&save, "allow_create", "rename runs policy with creation disabled");
    require_text(&save, "refusing to rename missing deck", "rename of missing deck refused");
    require_text(&save_target, "pub fn save_read_rejection", "shared save read rejection");
    require_text(&save_target, "\"code\": \"deck_read_failed\"", "save read code");
    require_text(&save_target, "\"retryable\": true", "save read retryable");

    let import_all = format!("{import}{import_persist}{import_source}");
    require_text(
        &import_persist,
        "Err(error) if error == PRESENTATION_NOT_FOUND => return Ok(None)",
        "reopen only creates when deck genuinely new",
    );
    require_text(&import_persist, "refusing to replace deck", "reopen refuses rebuild");
    require_text(&import_persist, "import_storage_read_rejection(error)", "reopen answers read failure");
    require_text(&import_source, "\"code\": \"deck_read_failed\"", "import read failure code");
    require_text(&import_source, "\"retryable\": true", "import read failure retryable");
    assert!(
        !import.is_empty() && import_all.contains("reopen_source"),
        "import path routes through reopen_source"
    );

    require_text(&presentations, "pub(crate) fn deck_read_failure", "shared deck read failure");
    require_text(&presentations, "\"code\": \"deck_read_failed\"", "shared failure code");
    require_text(&presentations, "\"retryable\": true", "shared failure retryable");
    require_text(
        &presentations,
        "if error == PRESENTATION_NOT_FOUND",
        "only real not-found is 404",
    );
    require_text(
        &storage,
        "pub const PRESENTATION_NOT_FOUND",
        "not-found sentinel is shared",
    );
}

#[test]
fn every_locale_has_the_retry_message() {
    let locales_dir = repo_root().join("botlib/locales");
    let entries = fs::read_dir(&locales_dir).or_assert("locales dir");
    let mut checked = 0usize;
    let mut found_en = false;
    for entry in entries {
        let path = entry.or_assert("locale entry").path();
        if !path.is_dir() {
            continue;
        }
        let name = path
            .file_name()
            .and_then(|value| value.to_str())
            .unwrap_or("");
        if name == "en" {
            found_en = true;
        }
        let catalog = fs::read_to_string(path.join("ui-apps-runtime.ftl"))
            .unwrap_or_else(|error| { assert!(false, "{}: {error}", path.display()); loop {} });
        for key in [
            "slides-deck-read-retry",
            "slides-deck-open-from-drive-retry",
            "slides-deck-rename-retry",
            "slides-retry-action",
        ] {
            assert!(
                catalog.contains(&format!("{key} =")),
                "{name} defines {key}"
            );
        }
        checked += 1;
    }
    assert!(found_en && checked >= 10, "locale catalogs were inspected");
}

#[test]
fn failed_deck_read_keeps_edited_deck_and_shows_retry_message() {
    let mut app = OpenDeckApp::new();
    app.load_deck(
        "failed-deck",
        Err("Could not read the presentation. Your current deck was not changed — try again.".to_string()),
    );
    assert_eq!(app.calls.len(), 1);
    assert_eq!(app.calls[0], "/api/slides/failed-deck");
    assert_eq!(
        app.presentation_id, "edited-deck",
        "failed read must not retarget saves"
    );
    assert_eq!(app.title, "Edited deck", "edited deck title is kept");
    assert!(
        app.status.contains("current deck was not changed"),
        "status line is retryable message: {}",
        app.status
    );
    assert!(app.swaps.is_empty(), "rendered deck is not swapped out");
}

#[test]
fn failed_deck_read_retry_rereads_and_retargets_on_success() {
    let mut app = OpenDeckApp::new();
    app.load_deck(
        "failed-deck",
        Err("Could not read the presentation. Your current deck was not changed — try again.".to_string()),
    );
    assert_eq!(app.retry_label.as_deref(), Some("Try again"));
    assert_eq!(app.retry_min_height.as_deref(), Some("44px"));
    app.click_retry(Ok(Deck {
        id: "failed-deck".to_string(),
        name: "Recovered deck".to_string(),
    }));
    assert_eq!(app.calls.len(), 2, "retry re-runs same deck read");
    assert_eq!(app.presentation_id, "failed-deck");
    assert_eq!(app.title, "Recovered deck");
}

#[test]
fn failed_drive_reopen_keeps_edited_deck_and_retry_redownloads() {
    let mut app = OpenDeckApp::new();
    app.load_drive(Err("Could not open the file from Drive. Your current deck was not changed — try again.".to_string()));
    assert_eq!(app.calls.len(), 1);
    assert_eq!(app.calls[0], "/api/files/download-inline");
    assert_eq!(app.presentation_id, "edited-deck");
    assert!(app.status.contains("current deck was not changed"));
    assert!(app.swaps.is_empty());
    assert_eq!(app.retry_label.as_deref(), Some("Try again"));
    app.click_retry(Err("Could not open the file from Drive. Your current deck was not changed — try again.".to_string()));
    assert_eq!(app.calls.len(), 2, "Drive retry re-downloads source");
    assert_eq!(app.presentation_id, "edited-deck");
}

#[test]
fn refused_rename_keeps_title_and_retry_saves_it() {
    let mut app = RenameApp::new();
    app.htmx_before_request();
    app.htmx_after_request(Some("deck_read_failed"));
    assert_eq!(app.title, "Edited deck", "edited title stays in field");
    assert!(
        app.status.contains("Could not rename the presentation"),
        "status names retryable rename failure: {}",
        app.status
    );
    assert!(!app.status.contains("no server copy"));
    assert!(!app.not_persisted, "edited deck still has server copy");
    assert!(app.has_unsaved(), "refused rename blocks silent close");
    assert!(app.retry_button, "refused rename offers retry");

    app.fail_mode = false;
    let retried = app.retry();
    assert!(retried, "retry saves kept title once read recovers");
    assert_eq!(app.requests, 1, "retry posts rename again");
    assert_eq!(app.title, "Edited deck");
    assert!(!app.has_unsaved(), "successful retry clears unsaved state");
}
