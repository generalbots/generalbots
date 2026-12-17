use super::large_model::{
    bump_etag, commit, default_state, enqueue, incremental_bytes, op_bytes_value, plan,
    save_message, set_mode, toggle_mode, CEILING_BYTES,
};
use super::support::{locale_catalog, require_match, require_text, suite};
use serde_json::json;

#[test]
fn docs_large_save_source_contract() {
    let save = suite("docs/modules/87_large_save.js");
    let state = suite("docs/modules/84_large_state.js");
    require_text(&save, "S.OP_OVERHEAD = 48", "save queue overhead constant");
    require_text(&save, "function plan(state)", "save queue plans locally");
    require_text(&save, "function commit(state, result)", "commit applies local outcome");
    require_text(&save, "S.message = function (result)", "message helper exported");
    for needle in [
        "docs-large-save-ok",
        "Saved { $n } bytes",
        "docs-large-save-stale",
        "Stale save rejected — ETag mismatch, no data lost",
        "docs-large-save-413",
        "Document too large for full save — use incremental / split",
        "docs-large-save-inc-413",
        "Change batch too large — split it; nothing lost",
    ] {
        require_text(&save, needle, &format!("save source carries {needle}"));
    }
    require_text(&state, "function bumpEtag(etag)", "ETag bump helper");
    require_match(&state, r"/\^v\(\\d\+\)\$/", "ETag version pattern");
    let catalog = locale_catalog("en", "docs-large.ftl");
    for key in [
        "docs-large-save-ok",
        "docs-large-save-stale",
        "docs-large-save-413",
        "docs-large-save-inc-413",
    ] {
        require_match(
            &catalog,
            &format!("(?m)^{key} = "),
            &format!("en catalog carries {key}"),
        );
    }
}

#[test]
fn save_op_bytes_and_last_write_wins_queue() {
    assert_eq!(op_bytes_value(&json!(0)), 48);
    assert_eq!(op_bytes_value(&json!(100)), 148);
    assert_eq!(op_bytes_value(&json!(-5)), 48);
    assert_eq!(op_bytes_value(&json!("abc")), 48);
    let mut state = default_state();
    let first = enqueue(&mut state, "blk-a", 10);
    assert_eq!(first.bytes, 58);
    let replaced = enqueue(&mut state, "blk-a", 20);
    assert_eq!(replaced.bytes, 68);
    assert_eq!(state.queue.len(), 1);
    enqueue(&mut state, "blk-b", 5);
    assert_eq!(state.queue.len(), 2);
    assert_eq!(incremental_bytes(&state), 121);
}

#[test]
fn save_mode_toggles_between_automatic_and_manual() {
    let mut state = default_state();
    assert_eq!(set_mode(&mut state, "manual"), "manual");
    assert_eq!(toggle_mode(&mut state), "automatic");
    assert_eq!(set_mode(&mut state, "bogus"), "automatic");
}

#[test]
fn save_full_save_is_first_save_fallback() {
    let mut state = default_state();
    state.full_bytes = 1000;
    let result = plan(&state);
    assert_eq!(result.kind, "full");
    assert_eq!(result.bytes, 1000);
    assert!(!result.stale);
    assert!(!result.over_ceiling);
    assert!(result.ok);
    assert_eq!(result.status, 200);
    assert_eq!(result.message_key, "docs-large-save-ok");
    assert_eq!(save_message(&result), "Saved 1000 bytes");
}

#[test]
fn save_stale_etag_is_rejected_without_data_loss() {
    let mut state = default_state();
    state.full_bytes = 1000;
    enqueue(&mut state, "blk-x", 10);
    state.etag_sent = "v9".to_string();
    let result = plan(&state);
    assert!(!result.ok);
    assert_eq!(result.status, 409);
    assert_eq!(result.message_key, "docs-large-save-stale");
    let outcome = commit(&mut state, &result);
    assert!(!outcome.ok);
    assert!(!outcome.lost_data);
    assert_eq!(outcome.queue_depth, 1);
    assert_eq!(outcome.etag, "v1");
}

#[test]
fn save_two_mb_ceiling_yields_413_for_full_and_incremental() {
    let mut full = default_state();
    full.full_bytes = CEILING_BYTES + 1;
    let full_result = plan(&full);
    assert_eq!(full_result.status, 413);
    assert_eq!(full_result.message_key, "docs-large-save-413");

    let mut incremental = default_state();
    enqueue(&mut incremental, "blk-big", 2 * 1024 * 1024);
    let inc_result = plan(&incremental);
    assert_eq!(inc_result.kind, "incremental");
    assert_eq!(inc_result.status, 413);
    assert_eq!(inc_result.message_key, "docs-large-save-inc-413");
    let outcome = commit(&mut incremental, &inc_result);
    assert_eq!(outcome.queue_depth, 1);
}

#[test]
fn save_small_incremental_drains_only_its_own_queue() {
    let mut state = default_state();
    state.full_bytes = 20 * 1024 * 1024;
    enqueue(&mut state, "blk-0", 20);
    enqueue(&mut state, "blk-1", 20);
    let result = plan(&state);
    assert_eq!(result.kind, "incremental");
    assert_eq!(result.bytes, 136);
    assert!(result.bytes < state.full_bytes);
    assert!(result.ok);
    let outcome = commit(&mut state, &result);
    assert!(outcome.ok);
    assert_eq!(outcome.queue_depth, 0);
    assert_eq!(outcome.etag, "v2");
    assert_eq!(state.etag_sent, "v2");
    assert!(!plan(&state).stale);
}

#[test]
fn save_etag_bump_handles_simple_and_malformed_versions() {
    assert_eq!(bump_etag("v1"), "v2");
    assert_eq!(bump_etag("v9"), "v10");
    assert_eq!(bump_etag(""), "v2");
    assert_eq!(bump_etag("abc"), "v2");
}
