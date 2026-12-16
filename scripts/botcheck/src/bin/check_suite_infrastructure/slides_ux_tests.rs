use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;

fn read(relative: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(relative);
    fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("cannot read {}: {error}", path.display()))
}

#[test]
fn present_command_starts_the_shared_show_and_one_shortcut_one_show() {
    let events = read("botui/ui/suite/slides/modules/04_events.js");
    assert!(events.contains("delivery.presenter.start"), "Present must start the shared presenter/audience surface");
    assert!(events.contains("presenter: options.presenter === true"), "audience Present and Presenter View must be distinct");
    assert!(events.contains("window.GBTouchPresent"), "touch presentation remains the fallback");
    assert!(events.contains("delivery.presenter.exit"), "ending a presentation closes the shared surface");
    let delivery = read("botui/ui/suite/slides/modules/59_delivery_init.js");
    assert!(delivery.contains("options.presenter === true"));
    assert!(delivery.contains("data-presenter-mode"));
    assert!(delivery.contains("presenterMode ? \"flex\" : \"none\""),
        "the presenter dock must stay off plain audience output");
    assert!(delivery.contains("slides-present-from-beginning")
        && delivery.contains("slides-present-from-current")
        && delivery.contains("slides-present-view")
        && delivery.contains("slides-present-exit"));
    let init = read("botui/ui/suite/slides/modules/99_init.js");
    assert!(init.contains("window.GBSlidesPresent = function (options)"));
    assert!(init.contains("window.GBSlidesStartPresent(options)"));
    assert!(init.contains("event.shiftKey ? 'current' : 'beginning'"));
    let console_source = read("botui/ui/suite/slides/modules/52_delivery_console.js");
    assert!(console_source.contains("sd-preview-current"));
    assert!(console_source.contains(".style.aspectRatio"));
    assert!(delivery.contains(".style.aspectRatio"));
    let touch = read("botui/ui/suite/slides/modules/99_present_touch.js");
    assert!(!touch.contains("e.key === \"F5\""), "F5 must not open a second presentation overlay");
    assert!(touch.contains("if (isVisible()) onKeyDown(e)"));
    assert!(touch.contains("renderScene") && touch.contains("waitForSlide"));
}

#[test]
fn slides_shell_keeps_unique_ids_and_present_action() {
    let html = read("botui/ui/suite/slides/slides.html");
    let mut ids = BTreeSet::new();
    let mut duplicates = Vec::new();
    let mut cursor = 0;
    while let Some(found) = html[cursor..].find("id=\"") {
        let start = cursor + found + 4;
        let end = match html[start..].find('"') {
            Some(value) => value,
            None => break,
        };
        let id = &html[start..start + end];
        if !ids.insert(id.to_string()) {
            duplicates.push(id.to_string());
        }
        cursor = start + end + 1;
    }
    assert!(duplicates.is_empty(), "duplicate slides ids: {:?}", duplicates);
    for id in ["slidesPresentBtn", "presenterBtn", "slidesInsertBtn", "presTitle", "slidesDestination", "slidesSaveState", "slidesCollabState"] {
        assert!(ids.contains(id), "missing shell id #{}", id);
    }
    let present = html.split("id=\"slidesPresentBtn\"").nth(1).unwrap_or("");
    assert!(present.contains("hx-post=\"/api/slides/presenter/start\""));
}

#[test]
fn delivery_notes_use_stable_ids_and_report_conflicts() {
    let rehearsal = read("botui/ui/suite/slides/modules/56_delivery_rehearsal.js");
    assert!(rehearsal.contains("slide_id: info.key"), "notes save must carry the stable slide key");
    assert!(rehearsal.contains("Number(error.status) === 409"),
        "a moved slide must be distinguished from a transient save failure");
    assert!(rehearsal.contains("slides-delivery-console-notes-local"));
    assert!(rehearsal.contains("&slide_id="));
    assert!(rehearsal.contains("AbortController"));
    let state = read("botui/ui/suite/slides/modules/51_delivery_state.js");
    assert!(state.contains("D.slideKey = function"));
    assert!(state.contains("D.saveNote = function"));
    assert!(state.contains("D.waitForSlide = function"));
    let shows = read("botui/ui/suite/slides/modules/53_delivery_shows.js");
    assert!(shows.contains("cleanRoot") && shows.contains("aspectRatio")
        && shows.contains("data-page-width") && shows.contains("data-page-height"));
    let catalog = read("botui/ui/suite/slides/modules/10_insert_catalog.js");
    assert_eq!(catalog.matches("return [\"layout-content\"").count(), 1,
        "starter catalog must keep one source of starter items");
}

#[test]
fn notes_update_handler_resolves_stable_slide_identity() {
    let requests = read("botserver/crates/botslides/src/types/requests.rs");
    assert!(requests.contains("pub slide_id: Option<String>"));
    let presenter = read("botserver/crates/botslides/src/handlers/presenter.rs");
    assert!(presenter.contains("pub(crate) fn resolve_notes_index"));
    assert!(presenter.contains("\"code\": \"slide_moved\""));
    let slide_ops = read("botserver/crates/botslides/src/handlers/slides/slide_ops.rs");
    assert!(slide_ops.contains("resolve_notes_index"));
    assert!(slide_ops.contains("req.slide_id.as_deref()"));
    assert!(slide_ops.contains("notes_slide_index(&presentation, &req)"));
}
