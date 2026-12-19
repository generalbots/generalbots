//! Rust port of botui/ui/suite/tests/webtest-slides-delivery/10_delivery.js
//! (shared state, persistence and presenter-summary assertions).
//! Runtime VM assertions are pinned to shipped module contracts and mirrored
//! by pure-Rust models because this binary cannot execute Node or a JS VM.

pub use super::delivery_core_model::{
    blank, escape_html, format_time, load_raw, load_saved, module, presenter_summary, save_json,
    slide_key, store_key,
};
use super::support::{forbid_all, forbid_match, forbid_text, require_all, require_text};
use serde_json::{json, Value};

#[test]
fn all_eight_shipped_modules_bind_one_shared_delivery_namespace() {
    let state = module("51_delivery_state.js");
    let console = module("52_delivery_console.js");
    let shows = module("53_delivery_shows.js");
    let sections = module("54_delivery_sections.js");
    let captions = module("55_delivery_captions.js");
    let rehearsal = module("56_delivery_rehearsal.js");
    let handouts = module("57_delivery_handouts.js");
    let recording = module("58_delivery_recording.js");
    for source in [&state, &console, &shows, &sections, &captions, &rehearsal, &handouts, &recording] {
        require_text(source, "var D = ", "delivery namespace access");
        require_text(source, "window.GBSlidesDelivery", "shared delivery namespace");
    }
    require_all(&state, &["D.tr = function", "D.escapeHtml = function", "D.blank = blank;", "D.load = function", "D.save = function", "D.patch = function"], "state helpers");
    require_all(&console, &["D.console = {", "elapsed: elapsed,"], "console helpers");
    require_text(&sections, "D.formatTime = function", "formatTime helper");
    require_all(&shows, &["D.customShows = {"], "custom shows namespace");
    require_all(&sections, &["D.sections = {"], "sections namespace");
    require_all(&captions, &["D.captions = {"], "captions namespace");
    require_all(&rehearsal, &["D.rehearsal = {"], "rehearsal namespace");
    require_all(&handouts, &["D.handouts = {"], "handouts namespace");
    require_all(&recording, &["D.recording = {"], "recording namespace");
}

#[test]
fn pure_helper_entry_points_are_functions() {
    let shows = module("53_delivery_shows.js");
    require_all(
        &shows,
        &[
            "parseOrder: parseOrder,",
            "create: create,",
            "find: find,",
            "list: list,",
            "remove: remove,",
            "start: start,",
            "advance: advance,",
            "finish: finish,",
            "nextIndex: nextIndex,",
            "prevIndex: prevIndex,",
            "isActive: isActive,",
        ],
        "customShows helper exports",
    );
    let sections = module("54_delivery_sections.js");
    require_all(
        &sections,
        &[
            "ordered: ordered,",
            "owner: owner,",
            "bounds: bounds,",
            "neighbours: neighbours,",
            "create: create,",
            "remove: remove,",
            "jumpNext: jumpNext,",
            "jumpPrev: jumpPrev,",
        ],
        "sections helper exports",
    );
    let captions = module("55_delivery_captions.js");
    require_all(
        &captions,
        &[
            "state: state,",
            "style: style,",
            "isOn: isOn,",
            "toggle: toggle,",
            "setStyle: setStyle,",
        ],
        "captions helper exports",
    );
    let rehearsal = module("56_delivery_rehearsal.js");
    require_all(
        &rehearsal,
        &[
            "targets: targets,",
            "actual: actual,",
            "setTarget: setTarget,",
            "elapsed: elapsed,",
            "lap: lap,",
            "rows: rows,",
            "apply: apply,",
        ],
        "rehearsal helper exports",
    );
    let handouts = module("57_delivery_handouts.js");
    require_all(&handouts, &["perPage: perPage,", "setPerPage: setPerPage,", "pageCount: pageCount,"], "handouts helper exports");
    let recording = module("58_delivery_recording.js");
    require_all(
        &recording,
        &[
            "state: state,",
            "isActive: isActive,",
            "elapsed: elapsed,",
            "start: start,",
            "stop: stop,",
            "resume: resume,",
        ],
        "recording helper exports",
    );
}

#[test]
fn blank_has_documented_empty_shape_and_store_key_is_stable() {
    let fresh = blank();
    let shows = fresh["shows"].as_array().map(|a| a.len()).unwrap_or(1);
    let sections = fresh["sections"].as_array().map(|a| a.len()).unwrap_or(1);
    assert_eq!((shows, sections), (0, 0), "blank collections");
    assert_eq!(fresh["captions"]["on"], json!(false), "blank captions on");
    assert_eq!(fresh["captions"]["style"]["size"], json!(20), "blank captions size");
    assert_eq!(fresh["rehearsal"]["appliedAt"], json!(0), "blank rehearsal");
    assert_eq!(fresh["handouts"]["perPage"], json!(4), "blank handouts");
    assert_eq!(fresh["recording"]["active"], json!(false), "blank recording active");
    assert_eq!(fresh["recording"]["duration"], json!(0), "blank recording duration");
    assert_eq!(store_key("demo-deck"), "slides-delivery:demo-deck", "unexpected deck storage key");
    require_all(
        &module("51_delivery_state.js"),
        &[
            "D.storeKey = function () { return \"slides-delivery:\" + D.deck(); };",
            "D.blank = blank;",
        ],
        "store key/blank source",
    );
}

#[test]
fn escape_html_escapes_five_sensitive_characters() {
    assert_eq!(
        escape_html(Some(&json!("<a href='x'>&\""))),
        "&lt;a href=&#39;x&#39;&gt;&amp;&quot;",
        "escapeHtml output mismatch",
    );
    assert_eq!(escape_html(Some(&json!(null))), "", "escapeHtml null coercion");
    assert_eq!(escape_html(Some(&json!(7))), "7", "escapeHtml number coercion");
    require_text(
        &module("51_delivery_state.js"),
        ".replace(/&/g, \"&amp;\").replace(/</g, \"&lt;\").replace(/>/g, \"&gt;\")",
        "escapeHtml source",
    );
}

#[test]
fn format_time_clamps_negative_invalid_and_formats_minutes() {
    assert_eq!(format_time(Some(&json!(0))), "0:00", "zero time");
    assert_eq!(format_time(Some(&json!(59999))), "0:59", "sub-minute time");
    assert_eq!(format_time(Some(&json!(60000))), "1:00", "minute rollover");
    assert_eq!(format_time(Some(&json!(3661000))), "61:01", "large duration");
    assert_eq!(format_time(Some(&json!(-5))), "0:00", "negative time");
    assert_eq!(format_time(Some(&json!("bad"))), "0:00", "invalid time");
    require_all(
        &module("54_delivery_sections.js"),
        &[
            "D.formatTime = function (ms) {",
            "var total = Math.max(0, Math.floor((Number(ms) || 0) / 1000));",
            "return minutes + \":\" + (seconds < 10 ? \"0\" : \"\") + seconds;",
        ],
        "formatTime source contract",
    );
}

#[test]
fn load_round_trips_saved_document_through_storage() {
    let mut data = blank();
    if let Some(shows) = data.get_mut("shows").and_then(|v| v.as_array_mut()) {
        shows.push(json!({ "id": "s", "name": "n", "order": [2, 0] }));
    }
    data["captions"]["on"] = json!(true);
    let raw = save_json(&data);
    let parsed: Value = serde_json::from_str(&raw).unwrap_or(Value::Null);
    assert_eq!(parsed["shows"][0]["order"][1], json!(0), "persisted JSON mismatch");
    let loaded = load_raw(Some(raw.as_str()));
    assert_eq!(loaded["shows"].as_array().map(|a| a.len()), Some(1), "shows not reloaded");
    assert_eq!(loaded["shows"][0]["order"][0], json!(2), "show order not reloaded");
    assert_eq!(loaded["captions"]["on"], json!(true), "caption flag not reloaded");
    require_all(
        &module("51_delivery_state.js"),
        &[
            "D.save = function (data) {",
            "window.localStorage.setItem(D.storeKey(), JSON.stringify(data || blank()));",
            "D.load = function () {",
        ],
        "load/save source contract",
    );
}

#[test]
fn load_falls_back_on_corrupt_json_and_merges_partial_fields() {
    let fresh = load_raw(Some("{not json"));
    assert_eq!(fresh["shows"].as_array().map(|a| a.len()), Some(0), "corrupt shows fallback");
    assert_eq!(fresh["captions"]["on"], json!(false), "corrupt captions fallback");
    let partial = json!({
        "captions": { "on": true, "style": { "color": "#abc", "size": 999 } },
        "rehearsal": { "targets": { "2": 30 }, "actual": { "2": 31 }, "appliedAt": 77 },
        "handouts": { "perPage": 6 },
        "recording": { "active": false, "startedAt": 0, "duration": 1234 }
    });
    let raw = serde_json::to_string(&partial).unwrap_or_default();
    let merged = load_raw(Some(raw.as_str()));
    assert_eq!(merged["captions"]["on"], json!(true), "caption on merge");
    assert_eq!(merged["captions"]["style"]["color"], json!("#abc"), "caption style merge");
    assert_eq!(merged["rehearsal"]["targets"]["2"], json!(30), "rehearsal targets merge");
    assert_eq!(merged["rehearsal"]["appliedAt"], json!(77), "rehearsal appliedAt merge");
    assert_eq!(merged["handouts"]["perPage"], json!(6), "handout merge");
    assert_eq!(merged["recording"]["duration"], json!(1234), "recording merge");
    assert_eq!(merged["shows"].as_array().map(|a| a.len()), Some(0), "absent arrays stay empty");
}

#[test]
fn stable_slide_keys_drive_notes_storage_and_keep_unknown_timing() {
    assert_eq!(slide_key(2), "s:2", "numeric fallback key is stable per slide");
    let mut data = blank();
    let key = slide_key(2);
    data["notes"][key.as_str()] = json!("speaker-only note");
    if let Some(notes) = data.get_mut("notes").and_then(|v| v.as_object_mut()) {
        notes.remove("2");
    }
    let loaded = load_saved(&data);
    assert_eq!(loaded["notes"]["s:2"], json!("speaker-only note"), "note not stored by stable key");
    assert!(loaded["notes"].get("2").is_none(), "note leaked back to numeric index");
    let note_for = |d: &Value| d["notes"].get("s:2").and_then(|v| v.as_str()).map(|s| s.to_string());
    assert_eq!(note_for(&loaded).as_deref(), Some("speaker-only note"), "note lookup by stable key");
    data["notes"]["s:2"] = json!("moved with the slide");
    let updated = load_saved(&data);
    assert_eq!(updated["notes"]["s:2"], json!("moved with the slide"), "note update kept stable key");
    if let Some(map) = data.as_object_mut() {
        map.insert("timing".to_string(), json!({ "raw": "original" }));
    }
    let with_timing = load_saved(&data);
    assert_eq!(with_timing["timing"]["raw"], json!("original"), "unknown timing payload was dropped by load()");
    let state = module("51_delivery_state.js");
    require_all(
        &state,
        &[
            "return \"s:\" + index;",
            "D.saveNote = function (target, text) {",
            "if (!(key in fresh)) fresh[key] = stored[key];",
        ],
        "stable slide key source contract",
    );
}

#[test]
fn pre_show_summary_reports_builds_transitions_media_and_timing() {
    let model = json!({
        "slides": [{
            "elements": [{ "id": "el1", "animations": [{ "animation_type": "paragraph-build", "trigger": "on_click" }] }],
            "transition": { "transition_type": "morph" },
            "timing": { "original": true },
            "media": [{ "media_type": "video" }]
        }]
    });
    let summary = presenter_summary(&model, false);
    assert_eq!(summary["builds"].as_array().map(|a| a.len()), Some(1), "build summary missing");
    assert_eq!(summary["transitions"].as_array().map(|a| a.len()), Some(1), "transition summary missing");
    assert_eq!(summary["media"].as_array().map(|a| a.len()), Some(1), "media summary missing");
    assert_eq!(summary["timing"].as_array().map(|a| a.len()), Some(1), "timing summary missing");
    assert_eq!(summary["staticFallback"], json!(true), "unsupported timing must request static fallback");
    let rehearsal = module("56_delivery_rehearsal.js");
    require_all(
        &rehearsal,
        &[
            "D.presenterSupport = {",
            "summary: pSummary,",
            "out.staticFallback = out.unsupported || D.reducedMotion();",
        ],
        "presenter summary source contract",
    );
    let sections = module("54_delivery_sections.js");
    require_all(
        &sections,
        &[
            "D.presenterInput = {",
            "keyDown: function (P, event, actions) {",
            "bindAudience: function (P, advance) {",
        ],
        "presenter input source contract",
    );
}

#[test]
fn static_captions_and_touch_helpers_stay_local_and_supported() {
    let captions = module("55_delivery_captions.js");
    require_text(&captions, "stm-transcript-cue sd-caption-cue", "sample cue markup missing");
    require_text(&captions, "\"slides-delivery-captions-sample\"", "sample cue label missing");
    require_text(&captions, "D.captions = {", "captions namespace");
    forbid_match(&captions, r"parseVtt|cueAt|activeCue", "timed cue engine unexpectedly in delivery module");
    let rehearsal = module("56_delivery_rehearsal.js");
    require_text(&rehearsal, "D.presenterSupport = {", "presenter support namespace");
    let console = module("52_delivery_console.js");
    let src = module("53_delivery_shows.js");
    require_text(&console, "D.renderScene", "console previews use shared scene");
    require_text(&console, "D.waitForSlide", "console waits for slide");
    require_text(&console, "D.preloadScene", "console preloads adjacent scene");
    forbid_match(&console, r#"querySelectorAll\(\"\.sl-thumb\"\)"#, "console indexes mounted thumbs");
    require_all(&src, &["function cleanRoot(node) {", "sl-notes", "aspectRatio", "data-page-width", "data-page-height"], "shared scene contract");
    let touch = module("99_present_touch.js");
    forbid_match(&touch, r"setTimeout\(\s*render\s*,\s*260\s*\)", "touch present fixed 260ms wait");
    forbid_text(&touch, "RERENDER_MS", "touch present still waits a fixed rerender time");
    forbid_all(&touch, &["width = \"960px\"", "height = \"540px\""], "touch present fixed canvas clone");
    require_all(&touch, &["waitForSlide", "renderScene"], "touch present waits for scene");
    let notes = module("91c_present_notes_review.js");
    require_all(&notes, &["slide_id=", "AbortController"], "notes review keyed/cancellable");
    let init = module("59_delivery_init.js");
    require_all(
        &init,
        &["Present from beginning", "Present from current slide", "Presenter View", "Exit presentation"],
        "presenter actions discoverable",
    );
    require_all(&module("51_delivery_state.js"), &["D.waitForSlide", "D.saveNote"], "state stable-key helpers");
    require_text(&rehearsal, "slide_id=", "presenter notes use slide_id");
    require_text(&rehearsal, "AbortController", "presenter notes use AbortController");
}
