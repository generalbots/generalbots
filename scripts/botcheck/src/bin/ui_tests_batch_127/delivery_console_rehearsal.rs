//! Rust port of botui/ui/suite/tests/webtest-slides-delivery/10_delivery.js
//! (console timer/countdown, captions, rehearsal, handouts and recording
//! assertions) mirrored as pure Rust models plus source-contract checks.

use super::delivery_console_model::{
    allowed_per_page, caption_style, page_count, set_per_page, toggle_captions, ConsoleTimer,
    RecordingModel, RehearsalModel,
};
use super::delivery_core_model::{blank, js_num_or, load_saved, module};
use super::support::{require_all, require_match, require_text};
use serde_json::json;

#[test]
fn console_next_previous_indices_clamp_at_both_deck_bounds() {
    let slide_count = 5usize;
    let next = |current: usize| (current + 1).min(slide_count - 1);
    let previous = |current: usize| current.saturating_sub(1);
    assert_eq!((previous(0), next(0)), (0, 1), "lower bound");
    assert_eq!((previous(2), next(2)), (1, 3), "middle slide");
    assert_eq!((previous(4), next(4)), (3, 4), "upper bound");
    require_all(
        &module("52_delivery_console.js"),
        &[
            "return Math.min(D.slideCount() - 1, current + 1);",
            "return Math.max(0, current - 1);",
        ],
        "console index clamp source",
    );
}

#[test]
fn console_timer_accumulates_only_running_time_across_pause_and_reset() {
    let mut timer = ConsoleTimer::new();
    assert_eq!(timer.elapsed(), 0.0, "initial elapsed");
    timer.clock = 1000.0;
    timer.start();
    timer.clock = 6000.0;
    assert_eq!(timer.elapsed(), 5000.0, "running elapsed");
    timer.pause();
    timer.clock = 9000.0;
    assert_eq!(timer.elapsed(), 5000.0, "paused elapsed");
    timer.reset();
    assert_eq!(timer.elapsed(), 0.0, "reset elapsed");
    timer.start();
    timer.clock = 11000.0;
    assert_eq!(timer.elapsed(), 2000.0, "restarted elapsed");
    timer.pause();
    require_all(
        &module("52_delivery_console.js"),
        &[
            "return running ? elapsedMs + (Date.now() - startedAt) : elapsedMs;",
            "function pause() {",
            "function reset() {",
        ],
        "console timer source",
    );
}

#[test]
fn console_countdown_is_separate_from_elapsed_and_resets_cleanly() {
    let mut timer = ConsoleTimer::new();
    timer.clock = 1000.0;
    timer.set_countdown(&json!(5000));
    assert_eq!(timer.countdown(), 5000.0, "countdown did not start");
    timer.clock += 2000.0;
    assert_eq!(timer.countdown(), 3000.0, "countdown did not tick down");
    timer.reset();
    assert_eq!(timer.countdown(), 0.0, "reset did not clear countdown");
    require_all(
        &module("52_delivery_console.js"),
        &[
            "function countdown() {",
            "if (countdownEndsAt > 0) return Math.max(0, countdownEndsAt - Date.now());",
            "function setCountdown(ms) {",
            "countdownRemaining = 0;",
        ],
        "console countdown source",
    );
}

#[test]
fn caption_style_sanitizes_colours_and_clamps_size() {
    let mut data = blank();
    let style = caption_style(&data);
    assert_eq!(style["color"], json!(""), "default text colour");
    assert_eq!(style["background"], json!(""), "default background");
    assert_eq!(style["size"], json!(20), "default size");
    data["captions"]["style"] = json!({ "color": "javascript:alert(1)", "background": "red", "size": 999 });
    let sanitized = caption_style(&data);
    assert_eq!(sanitized["color"], json!(""), "unsafe colour not sanitized");
    assert_eq!(sanitized["background"], json!(""), "unsafe background not sanitized");
    assert_eq!(sanitized["size"], json!(48), "upper clamp");
    data["captions"]["style"] = json!({ "color": "#abc", "size": 3 });
    let clamped = caption_style(&data);
    assert_eq!(clamped["color"], json!("#abc"), "valid colour rejected");
    assert_eq!(clamped["size"], json!(10), "lower clamp");
    require_all(
        &module("55_delivery_captions.js"),
        &[
            "return /^(#[0-9a-f]{3,8}|rgba?\\([0-9.,\\s%]+\\))$/i.test(String(value || \"\")) ? value : fallback;",
            "size: Math.max(10, Math.min(48, isFinite(size) ? size : 20))",
        ],
        "caption style sanitation source",
    );
}

#[test]
fn toggle_switches_captions_on_off_and_reports_each_state() {
    let mut data = blank();
    let mut statuses: Vec<String> = Vec::new();
    assert_eq!(data["captions"]["on"], json!(false), "initial caption state");
    assert!(toggle_captions(&mut data, &mut statuses), "toggle on failed");
    assert_eq!(data["captions"]["on"], json!(true), "captions not on");
    assert_eq!(statuses.last().map(|s| s.as_str()), Some("slides-delivery-captions-on"), "on status missing");
    assert!(!toggle_captions(&mut data, &mut statuses), "toggle off failed");
    assert_eq!(data["captions"]["on"], json!(false), "captions not off");
    assert_eq!(statuses.last().map(|s| s.as_str()), Some("slides-delivery-captions-off"), "off status missing");
    let reloaded = load_saved(&data);
    assert_eq!(reloaded["captions"]["on"], json!(false), "toggle not persisted");
}

#[test]
fn set_target_stores_floored_non_negative_seconds_per_slide() {
    let mut model = RehearsalModel::new();
    assert_eq!(model.set_target(2, &json!("45.9")), 45.0, "fractional target");
    assert_eq!(model.set_target(0, &json!(-3)), 0.0, "negative target");
    let targets = model.targets();
    assert_eq!(targets.get("2"), Some(&json!(45)), "slide 2 target wrong");
    assert_eq!(targets.get("0"), Some(&json!(0)), "slide 0 target wrong");
    assert!(targets.get("1").is_none(), "unset slide gained a target");
    require_all(
        &module("56_delivery_rehearsal.js"),
        &[
            "var value = Math.max(0, Math.floor(Number(seconds) || 0));",
            "data.rehearsal.targets[numeric] = value;",
        ],
        "setTarget source",
    );
}

#[test]
fn lap_records_per_slide_durations_and_cumulative_totals() {
    let mut model = RehearsalModel::new();
    model.slide_count = 10;
    model.clock = 1000.0;
    model.reset();
    model.clock += 7000.0;
    model.current = 1;
    model.lap();
    model.clock += 3000.0;
    model.current = 2;
    model.lap();
    let actual = model.actual();
    assert_eq!(actual.get("0"), Some(&json!(7)), "slide 0 duration");
    assert_eq!(actual.get("1"), Some(&json!(3)), "slide 1 duration");
    assert!(actual.get("2").is_none(), "current slide recorded too early");
    let total: f64 = actual
        .values()
        .map(|v| js_num_or(Some(v), 0.0))
        .sum();
    assert_eq!(total, 10.0, "total duration mismatch");
    require_text(
        &module("56_delivery_rehearsal.js"),
        "var seconds = Math.max(0, Math.round((now - lastLapAt) / 1000));",
        "lap duration source",
    );
}

#[test]
fn rows_compute_per_slide_delta_and_over_under_missing_status() {
    let mut model = RehearsalModel::new();
    model.set_target(0, &json!(5));
    model.set_target(1, &json!(10));
    model.data["rehearsal"]["actual"] = json!({ "0": 7, "1": 8, "2": 3 });
    let rows = model.rows();
    assert_eq!(rows.len(), 3, "expected three summary rows");
    assert_eq!((rows[0]["index"].clone(), rows[0]["delta"].clone(), rows[0]["status"].clone()), (json!(0), json!(2), json!("over")), "over row");
    assert_eq!((rows[1]["index"].clone(), rows[1]["delta"].clone(), rows[1]["status"].clone()), (json!(1), json!(-2), json!("under")), "under row");
    assert_eq!(rows[2]["index"], json!(2), "missing row index");
    assert_eq!(rows[2]["target"], json!(null), "missing row target");
    assert_eq!(rows[2]["actual"], json!(3), "missing row actual");
    assert_eq!(rows[2]["status"], json!("missing"), "missing row status");
    require_all(
        &module("56_delivery_rehearsal.js"),
        &[
            "var delta = hasTarget && hasActual ? row.actual - row.target : 0;",
            "status: !hasTarget || !hasActual ? \"missing\" : (delta > 0 ? \"over\" : (delta < 0 ? \"under\" : \"on\"))",
        ],
        "rehearsal rows source",
    );
}

#[test]
fn apply_records_local_applied_at_timestamp_and_reports_status() {
    let mut model = RehearsalModel::new();
    model.clock = 12345.0;
    assert!(model.apply(), "apply failed");
    let loaded = load_saved(&model.data);
    assert_eq!(loaded["rehearsal"]["appliedAt"], json!(12345), "appliedAt not persisted");
    assert_eq!(model.statuses.last().map(|s| s.as_str()), Some("slides-delivery-rehearsal-applied"), "apply status missing");
    require_text(
        &module("56_delivery_rehearsal.js"),
        "D.patch(function (data) { data.rehearsal.appliedAt = Date.now(); });",
        "apply timestamp source",
    );
}

#[test]
fn page_count_computes_pages_for_supported_layouts() {
    let allowed = [1, 2, 4, 6];
    assert_eq!(allowed.iter().map(|n| n.to_string()).collect::<Vec<String>>().join(","), "1,2,4,6", "allowed layout set");
    assert_eq!(page_count(&json!(10), &json!(1)), 10, "1-up");
    assert_eq!(page_count(&json!(10), &json!(2)), 5, "2-up");
    assert_eq!(page_count(&json!(10), &json!(4)), 3, "4-up");
    assert_eq!(page_count(&json!(10), &json!(6)), 2, "6-up");
    assert_eq!(page_count(&json!(6), &json!(6)), 1, "exact fill single");
    assert_eq!(page_count(&json!(7), &json!(6)), 2, "exact fill remainder");
    assert_eq!(page_count(&json!(0), &json!(4)), 0, "empty deck zero");
    assert_eq!(page_count(&json!("bad"), &json!(4)), 0, "invalid deck zero");
    require_all(
        &module("57_delivery_handouts.js"),
        &[
            "var ALLOWED = [1, 2, 4, 6];",
            "var count = Math.max(0, Number(slideCount) || 0);",
            "return Math.ceil(count / size);",
        ],
        "handout pageCount source",
    );
}

#[test]
fn set_per_page_persists_allowed_values_and_rejects_unsupported() {
    let mut data = blank();
    assert_eq!(allowed_per_page(&data), 4, "default layout");
    assert_eq!(set_per_page(&mut data, &json!(6)), 6, "6-up not accepted");
    assert_eq!(allowed_per_page(&data), 6, "layout not persisted lookup");
    let reloaded = load_saved(&data);
    assert_eq!(reloaded["handouts"]["perPage"], json!(6), "layout not persisted raw");
    assert_eq!(set_per_page(&mut data, &json!(3)), 6, "unsupported layout accepted");
    assert_eq!(allowed_per_page(&data), 6, "unsupported mutated layout");
    assert_eq!(set_per_page(&mut data, &json!("4")), 4, "numeric string not accepted");
    data["handouts"]["perPage"] = json!(3);
    assert_eq!(allowed_per_page(&data), 4, "corrupt stored layout not fallback");
}

#[test]
fn start_stop_toggle_recording_state_and_account_for_duration() {
    let mut model = RecordingModel::new();
    model.clock = 1000.0;
    assert!(!model.is_active(), "initial recording state");
    assert!(model.start(), "start failed");
    assert!(model.is_active(), "start did not activate");
    assert!(!model.start(), "double start accepted");
    model.clock = 11000.0;
    assert_eq!(model.elapsed(), 10000.0, "running duration");
    assert!(model.stop(), "stop failed");
    assert!(!model.is_active(), "stop did not deactivate");
    let loaded = load_saved(&model.data);
    assert_eq!(loaded["recording"]["duration"], json!(10000), "duration not persisted");
    assert_eq!(model.elapsed(), 10000.0, "stopped duration");
    model.clock = 20000.0;
    assert_eq!(model.elapsed(), 10000.0, "duration kept growing after stop");
    assert!(!model.stop(), "double stop accepted");
    require_all(
        &module("58_delivery_recording.js"),
        &[
            "function elapsed() {",
            "return isActive() ? Date.now() - startedAt : lastDuration;",
            "if (isActive()) return false;",
        ],
        "recording timer source",
    );
}

#[test]
fn resume_restores_active_recording_from_persisted_state() {
    let mut model = RecordingModel::new();
    model.data["recording"]["active"] = json!(true);
    model.data["recording"]["startedAt"] = json!(1000);
    model.data["recording"]["duration"] = json!(2500);
    model.clock = 4000.0;
    assert!(model.is_active(), "persisted active flag ignored");
    assert!(model.resume(), "resume failed");
    assert_eq!(model.elapsed(), 3000.0, "resumed duration");
    let loaded = load_saved(&model.data);
    assert_eq!(loaded["recording"]["duration"], json!(2500), "resume overwrote stored duration");
    model.stop();
    require_all(
        &module("58_delivery_recording.js"),
        &[
            "function resume() {",
            "startedAt = Number(saved.startedAt) || Date.now();",
            "lastDuration = Number(saved.duration) || 0;",
        ],
        "recording resume source",
    );
}

#[test]
fn static_jump_clamps_target_before_navigating() {
    let src = module("51_delivery_state.js");
    require_match(&src, r"D\.jump = function", "jump definition missing");
    require_match(&src, r"Math\.max\(0,\s*Math\.min\(count - 1,", "bounds clamp missing in jump()");
}

#[test]
fn static_handout_render_lays_out_page_size_plus_cell_and_marks_empty_slots() {
    let src = module("57_delivery_handouts.js");
    require_text(&src, "Math.ceil(count / size)", "page count formula missing");
    require_text(&src, "page * size + cell", "slide-to-cell mapping missing");
    require_text(&src, "cell < size", "empty-slot condition missing");
    require_text(&src, "sd-handout-cell-empty", "empty-slot class missing");
}
