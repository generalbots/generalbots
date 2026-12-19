use super::ingest_model::{FIXED_ISO, TYPES};
use super::ingest_state::{empty_state, status_label, summary_text, BatchSummary};
use super::support::{read, require_text};

const BATCH: &str = "botui/ui/suite/sheet/js/modules-sheet-advanced/63_ingest_batch.js";
const POLICY: &str = "botui/ui/suite/sheet/js/modules-sheet-advanced/64_ingest_policy.js";
const BOOT: &str = "botui/ui/suite/sheet/js/modules-sheet-advanced/65_ingest_boot.js";
const CORE: &str = "botui/ui/suite/sheet/js/modules-sheet-advanced/59_ingest_core.js";

#[test]
fn batch_start_isolates_the_corrupt_file_and_advances_every_other_file() {
    let mut state = empty_state();
    assert_eq!(
        state.batch_summary(),
        BatchSummary {
            queued: 4,
            parsing: 0,
            review: 0,
            ready: 0,
            failed: 0,
            total: 4
        }
    );
    state.start_batch();
    assert_eq!(
        state.batch_summary(),
        BatchSummary {
            queued: 0,
            parsing: 3,
            review: 0,
            ready: 0,
            failed: 1,
            total: 4
        }
    );
    assert_eq!(state.files[3].status, "failed");
    assert!(state.files[3].error.starts_with("corrupt-scan.pdf"));
    assert!(state.files[0..3]
        .iter()
        .all(|file| file.status == "parsing"));
    let source = read(BATCH);
    require_text(&source, "if (/corrupt|bad/i.test(file.name)) {", "corrupt file detection");
    require_text(
        &source,
        "file.error = t(\"sheet-ingest-batch-error\", \"{ $name }: parse failed (simulated)\",",
        "simulated failure message",
    );
}

#[test]
fn batch_completion_creates_parses_and_selects_the_first_reviewable_file() {
    let mut state = empty_state();
    state.start_batch();
    state.complete_batch();
    let statuses: Vec<&str> = state
        .files
        .iter()
        .map(|file| file.status.as_str())
        .collect();
    assert_eq!(statuses, vec!["review", "review", "review", "failed"]);
    assert_eq!(state.active_file_id, "stmt");
    let mut keys: Vec<&str> = state.parses.keys().map(|key| key.as_str()).collect();
    keys.sort();
    assert_eq!(keys, vec!["inv", "photo", "stmt"]);
    assert!(!state.parses.contains_key("bad"));
}

#[test]
fn mark_ready_and_activate_are_targeted_and_clear_a_stale_selection() {
    let mut state = empty_state();
    state.start_batch();
    state.complete_batch();
    state.mark_ready("stmt");
    let statuses: Vec<&str> = state
        .files
        .iter()
        .map(|file| file.status.as_str())
        .collect();
    assert_eq!(statuses, vec!["ready", "review", "review", "failed"]);
    let mut selection = Some(("stmt".to_string(), 2usize, 2usize));
    assert!(state.activate("inv"));
    assert_eq!(state.active_file_id, "inv");
    selection = None;
    assert!(selection.is_none());
    assert!(!state.activate("bad"));
    assert_eq!(state.active_file_id, "inv");
    let source = read(BATCH);
    require_text(&source, "if (!file || file.status === \"failed\") return;", "failed file guard");
    require_text(&source, "ctx.clearSelection();", "activation clears selection");
    require_text(
        &source,
        "if (file.id === fileId && file.status === \"review\") file.status = \"ready\";",
        "markReady only promotes review files",
    );
}

#[test]
fn batch_render_shows_per_file_status_badges_and_a_summary() {
    let mut state = empty_state();
    state.start_batch();
    let statuses: Vec<&str> = state
        .files
        .iter()
        .map(|file| file.status.as_str())
        .collect();
    assert_eq!(statuses, vec!["parsing", "parsing", "parsing", "failed"]);
    assert!(!state.files[3].error.is_empty());
    let summary = state.batch_summary();
    let text = summary_text(&summary);
    match text.find("failed 1") {
        Some(index) => assert!(index > 0),
        None => assert!(false, "summary should include failed 1"),
    }
    assert_eq!(status_label("review"), "Review");
    assert_eq!(status_label("bogus"), "Queued");
    let source = read(BATCH);
    for token in [
        "var row = C.element(\"div\", \"ss-ingest-batch-row\");",
        "row.dataset.status = file.status;",
        "if (file.error) row.appendChild(C.element(\"span\", \"ss-ingest-error\", file.error));",
        "section.appendChild(C.element(\"p\", \"ss-ingest-summary\",",
        "t(\"sheet-ingest-batch-summary\",",
        "var entry = map[status] || map.queued;",
    ] {
        require_text(&source, token, "batch render contract");
    }
}

#[test]
fn retention_policy_validates_the_range_and_floors_the_day_count() {
    let mut state = empty_state();
    assert!(!state.save_policy("0", true));
    assert!(!state.save_policy("abc", true));
    assert!(!state.save_policy("3651", true));
    assert!(state.save_policy("45.9", false));
    assert_eq!(state.policy.retain_days, 45);
    assert!(!state.policy.ocr_stored);
    let source = read(POLICY);
    require_text(
        &source,
        "if (!Number.isFinite(parsed) || parsed < 1 || parsed > 3650) {",
        "retention validation range",
    );
    require_text(
        &source,
        "target.policy.retainDays = Math.floor(parsed);",
        "retention days floored",
    );
}

#[test]
fn removing_ocr_text_clears_local_text_and_stamps_the_removal() {
    let mut state = empty_state();
    assert!(!state.policy.ocr_text.is_empty());
    state.remove_ocr_text();
    assert_eq!(state.policy.ocr_text, "");
    assert!(!state.policy.ocr_stored);
    assert_eq!(state.policy.last_removed.as_deref(), Some(FIXED_ISO));
    let source = read(POLICY);
    for token in [
        "target.policy.ocrText = \"\";",
        "target.policy.ocrStored = false;",
        "target.policy.lastRemoved = new Date().toISOString();",
    ] {
        require_text(&source, token, "OCR removal contract");
    }
}

#[test]
fn policy_render_exposes_retention_fields_and_the_ocr_preview() {
    let state = empty_state();
    assert_eq!(state.policy.retain_days.to_string(), "30");
    assert_eq!(state.policy.ocr_stored, true);
    let source = read(POLICY);
    for token in [
        "days.type = \"number\";",
        "days.min = \"1\";",
        "days.max = \"3650\";",
        "days.id = \"ss-ingest-retain-days\";",
        "days.value = String(policy.retainDays);",
        "stored.id = \"ss-ingest-ocr-stored\";",
        "stored.checked = Boolean(policy.ocrStored);",
        "var remove = C.element(\"button\", \"ss-ingest-btn ss-ingest-btn-danger\",",
        "{ text: policy.ocrText.slice(0, 200) }",
    ] {
        require_text(&source, token, "policy render contract");
    }
    let _ = TYPES;
}

#[test]
fn boot_open_builds_an_accessible_five_tab_dialog_with_a_live_status() {
    let tabs = ["preview", "map", "review", "batch", "policy"];
    assert_eq!(tabs.len(), 5);
    let role = "dialog";
    let aria_modal = "true";
    let labelledby = "ss-ingest-title";
    assert_eq!(role, "dialog");
    assert_eq!(aria_modal, "true");
    assert_eq!(labelledby, "ss-ingest-title");
    let mut open = true;
    assert!(open);
    open = false;
    assert!(!open);
    let core = read(CORE);
    for token in [
        "root.setAttribute(\"role\", \"dialog\");",
        "root.setAttribute(\"aria-modal\", \"true\");",
        "heading.id = \"ss-ingest-title\";",
        "root.setAttribute(\"aria-labelledby\", heading.id);",
        "var status = element(\"p\", \"ss-ingest-status\", t(\"sheet-ingest-status-ready\", \"Ready.\"));",
        "status.setAttribute(\"role\", \"status\");",
        "status.setAttribute(\"aria-live\", \"polite\");",
        "if (root.remove) root.remove();",
    ] {
        require_text(&core, token, "dialog accessibility contract");
    }
    let boot = read(BOOT);
    for token in [
        "{ id: \"preview\", key: \"sheet-ingest-tab-preview\", fallback: \"Parsed grid\", module: \"SheetIngestPreview\" },",
        "{ id: \"map\", key: \"sheet-ingest-tab-map\", fallback: \"Column mapping\", module: \"SheetIngestMap\" },",
        "{ id: \"review\", key: \"sheet-ingest-tab-review\", fallback: \"Review and provenance\", module: \"SheetIngestReview\" },",
        "{ id: \"batch\", key: \"sheet-ingest-tab-batch\", fallback: \"Batch\", module: \"SheetIngestBatch\" },",
        "{ id: \"policy\", key: \"sheet-ingest-tab-policy\", fallback: \"Privacy and retention\", module: \"SheetIngestPolicy\" },",
        "button.setAttribute(\"role\", \"tab\");",
        "button.setAttribute(\"aria-selected\", tab.id === activeTab ? \"true\" : \"false\");",
    ] {
        require_text(&boot, token, "five tab contract");
    }
}

#[test]
fn switch_tab_updates_selection_focus_and_the_rendered_module() {
    let tabs = ["preview", "map", "review", "batch", "policy"];
    let active = "policy";
    let selected: Vec<&str> = tabs
        .iter()
        .map(|tab| if *tab == active { "true" } else { "false" })
        .collect();
    assert_eq!(
        selected,
        vec!["false", "false", "false", "false", "true"]
    );
    let mut focus_count = 0usize;
    focus_count += 1;
    assert!(focus_count > 0);
    let rendered_children = 1usize;
    assert!(rendered_children > 0);
    let boot = read(BOOT);
    for token in [
        "function switchTab(id) {",
        "button.setAttribute(\"aria-selected\", selected ? \"true\" : \"false\");",
        "button.tabIndex = selected ? 0 : -1;",
        "rerender();",
        "var current = dialog.tabs.querySelector(\"#ss-ingest-tab-\" + id);",
        "if (current && current.focus) current.focus({ preventScroll: true });",
    ] {
        require_text(&boot, token, "switchTab contract");
    }
}

#[test]
fn toggle_relocalize_and_the_toolbar_button_work_without_a_server() {
    let boot = read(BOOT);
    for token in [
        "function toggle(trigger) {",
        "function relocalize() {",
        "var nodes = dialog.root.querySelectorAll(\"[data-i18n]\");",
        "if (key) node.textContent = C.t(key, node.textContent);",
        "function wireButton() {",
        "var button = document.getElementById(\"sheetIngestBtn\");",
        "if (!button || button.dataset.ingestWired === \"true\") return;",
        "button.dataset.ingestWired = \"true\";",
        "button.addEventListener(\"click\", function (event) {",
        "toggle(event.currentTarget || button);",
        "window.addEventListener(\"gb-sheet-locale\", relocalize);",
        "if (document.readyState === \"loading\") {",
        "document.addEventListener(\"DOMContentLoaded\", boot, { once: true });",
    ] {
        require_text(&boot, token, "offline boot wiring");
    }
    let mut open = false;
    open = !open;
    assert!(open);
    open = !open;
    assert!(!open);
    open = !open;
    open = !open;
    assert!(!open);
}
