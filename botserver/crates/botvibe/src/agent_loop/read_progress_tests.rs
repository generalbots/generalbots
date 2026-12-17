//! #4456 — deterministic agent-loop fixtures for repeated file reads,
//! intervening edits, single-file write/read-back and sample statistics.

use super::model_fixture::{run_fixture, tool_call_response};
use super::*;
use crate::harness::{
    ensure_workspace, list_rel, read_rel_file, restore_workspace_root, set_workspace_root,
    write_rel_file, WORKSPACE_ENV_LOCK,
};
use crate::types::VibeTelemetryEventType;
use serde_json::json;
use std::sync::Mutex;
use std::time::Instant;
use uuid::Uuid;

const PAGE_TITLE: &str = "Aurora Fixture Page";
const PAGE_HEADING: &str = "Welcome to Aurora";
const PAGE_HTML: &str = "<!doctype html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n<title>Aurora Fixture Page</title>\n</head>\n<body>\n<h1>Welcome to Aurora</h1>\n</body>\n</html>\n";

fn temp_root(label: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!("vibe-{label}-{}", Uuid::new_v4()))
}

fn db_path() -> std::path::PathBuf {
    crate::harness::workspace_root()
}

#[tokio::test]
async fn repeated_unchanged_listing_stops_bounded_with_actionable_reason() {
    let _guard = WORKSPACE_ENV_LOCK.lock().await;
    let tmp = temp_root("file-progress-repeat");
    let previous = set_workspace_root(&tmp);
    let project = "repeat-listing-4456";
    ensure_workspace(project).expect("create workspace");
    write_rel_file(project, "index.html", b"<h1>Existing</h1>").expect("write page");
    let listing = tool_call_response("file/list", json!({ "path": "" }));
    let outcome = run_fixture(
        project,
        "List the project files",
        vec![listing; 6],
        None,
    )
    .await;
    assert_eq!(
        outcome.counts.main_calls, 4,
        "one baseline turn plus three repeated turns must stop the loop"
    );
    assert_eq!(outcome.counts.planner_calls, 1);
    assert_eq!(outcome.counts.verify_calls, 0);
    assert_eq!(outcome.counts.pending_main_responses, 2);
    assert_eq!(outcome.run.state, VibeRunState::Failed);
    let error = outcome.run.error.clone().unwrap_or_default();
    assert!(
        error.contains("three turns repeating unchanged file reads"),
        "stop reason must explain the repeated reads: {error}"
    );
    assert!(
        error.contains("specific remaining task"),
        "stop reason must be actionable: {error}"
    );
    assert_eq!(outcome.run.tool_calls.len(), 4);
    assert!(outcome.run.tool_calls.iter().all(|call| {
        call.tool_name == "file/list" && call.handler_succeeded()
    }));
    let events = outcome
        .telemetry
        .get_events_for_run(outcome.run.run_id, 100)
        .await;
    let agent_turns = events
        .iter()
        .filter(|event| {
            event.tool_name.as_deref() == Some("llm/chat")
                && event.metadata.get("purpose").map(String::as_str) == Some("agent_step")
        })
        .count();
    assert_eq!(agent_turns, 4, "model turns stay bounded");
    let completion = events
        .iter()
        .find(|event| event.event_type == VibeTelemetryEventType::RunFailed)
        .expect("failed run completion event");
    assert!(!completion.success);
    assert_eq!(completion.error.as_deref(), Some(error.as_str()));
    let _ = std::fs::remove_dir_all(&tmp);
    restore_workspace_root(previous);
}

#[tokio::test]
async fn intervening_file_edit_is_observed_through_a_loop_turn() {
    let _guard = WORKSPACE_ENV_LOCK.lock().await;
    let tmp = temp_root("file-progress-edit");
    let previous = set_workspace_root(&tmp);
    let project = "intervening-edit-4456";
    ensure_workspace(project).expect("create workspace");
    write_rel_file(project, "index.html", b"<h1>Old Heading</h1>").expect("write old page");
    let path = db_path().join(project).join("index.html");
    let read = tool_call_response("file/read", json!({ "path": "index.html" }));
    let hook = Box::new(move |call_index: usize| {
        if call_index == 1 {
            std::fs::write(
                &path,
                b"<!doctype html><title>Edited Externally</title><h1>New Body</h1>",
            )
            .expect("intervening edit");
        }
    });
    let outcome = run_fixture(
        project,
        "Read index.html and report what it contains",
        vec![
            read.clone(),
            read,
            "The page now contains the updated heading.".to_string(),
        ],
        Some(hook),
    )
    .await;
    assert_eq!(outcome.run.state, VibeRunState::Completed);
    assert!(
        outcome.run.error.is_none(),
        "an intervening edit must not be reported as repeated reads: {:?}",
        outcome.run.error
    );
    assert_eq!(outcome.counts.main_calls, 3);
    assert_eq!(outcome.run.tool_calls.len(), 2);
    assert_eq!(outcome.run.tool_calls[0].tool_name, "file/read");
    assert_eq!(outcome.run.tool_calls[1].tool_name, "file/read");
    let first = outcome.run.tool_calls[0]
        .result
        .as_ref()
        .and_then(|result| result.data["content"].as_str())
        .unwrap_or("");
    let second = outcome.run.tool_calls[1]
        .result
        .as_ref()
        .and_then(|result| result.data["content"].as_str())
        .unwrap_or("");
    assert!(first.contains("Old Heading"), "baseline read: {first}");
    assert!(second.contains("Edited Externally"));
    assert!(second.contains("New Body"));
    assert_ne!(first, second, "the real edit must reach the second read");
    let _ = std::fs::remove_dir_all(&tmp);
    restore_workspace_root(previous);
}

#[tokio::test]
async fn write_readback_fixture_preserves_title_heading_single_change_and_review() {
    let _guard = WORKSPACE_ENV_LOCK.lock().await;
    let tmp = temp_root("file-progress-write");
    let previous = set_workspace_root(&tmp);
    let project = "write-readback-4456";
    ensure_workspace(project).expect("create workspace");
    let write_call = tool_call_response(
        "file/write",
        json!({ "path": "index.html", "content": PAGE_HTML }),
    );
    let read_call = tool_call_response("file/read", json!({ "path": "index.html" }));
    let outcome = run_fixture(
        project,
        "Create index.html with heading Welcome to Aurora",
        vec![
            write_call,
            read_call,
            "The page is ready.".to_string(),
        ],
        None,
    )
    .await;
    assert_eq!(outcome.run.state, VibeRunState::Completed);
    assert!(outcome.run.error.is_none(), "{:?}", outcome.run.error);
    assert_eq!(outcome.counts.main_calls, 3);
    assert_eq!(
        outcome.counts.verify_calls, 1,
        "the write must still go through workspace review"
    );
    let mutating: Vec<&VibeToolCall> = outcome
        .run
        .tool_calls
        .iter()
        .filter(|call| crate::permissions::is_mutating_tool(&call.tool_name))
        .collect();
    assert_eq!(mutating.len(), 1, "one intended file change");
    assert_eq!(mutating[0].tool_name, "file/write");
    assert!(
        !outcome
            .run
            .tool_calls
            .iter()
            .any(|call| call.tool_name == "publish/project"
                || call.tool_name == "bot/deploy-prod"),
        "the fixture must not silently publish the site"
    );
    let write_index = outcome
        .run
        .tool_calls
        .iter()
        .position(|call| call.tool_name == "file/write")
        .expect("write call");
    let read_index = outcome
        .run
        .tool_calls
        .iter()
        .position(|call| call.tool_name == "file/read")
        .expect("read-back call");
    assert!(read_index > write_index, "read-back must happen after the write");
    assert_eq!(
        list_rel(project, "", 0).expect("list workspace"),
        vec!["index.html".to_string()]
    );
    let bytes = read_rel_file(project, "index.html", 1024 * 1024).expect("read page");
    let rendered = String::from_utf8_lossy(&bytes);
    assert_eq!(&rendered[..], PAGE_HTML);
    assert_eq!(
        rendered
            .matches(&format!("<title>{PAGE_TITLE}</title>"))
            .count(),
        1,
        "exact document title"
    );
    assert_eq!(
        rendered
            .matches(&format!("<h1>{PAGE_HEADING}</h1>"))
            .count(),
        1,
        "exact visible heading"
    );
    let read_call = &outcome.run.tool_calls[read_index];
    assert!(read_call.handler_succeeded(), "genuine read-back");
    let readback = read_call
        .result
        .as_ref()
        .and_then(|result| result.data["content"].as_str())
        .unwrap_or("");
    assert_eq!(readback, PAGE_HTML, "read-back observes the written document");
    let _ = std::fs::remove_dir_all(&tmp);
    restore_workspace_root(previous);
}

fn median(values: &[u64]) -> u64 {
    let mut sorted = values.to_vec();
    sorted.sort_unstable();
    sorted[sorted.len() / 2]
}

#[tokio::test]
async fn deterministic_comparison_reports_samples_median_slowest_turns_repeats_and_preview() {
    let _guard = WORKSPACE_ENV_LOCK.lock().await;
    let tmp = temp_root("file-progress-compare");
    let previous = set_workspace_root(&tmp);
    let samples = 3usize;
    let listing = tool_call_response("file/list", json!({ "path": "" }));
    let mut repeated_turns = Vec::new();
    let mut repeated_calls = Vec::new();
    let mut repeated_elapsed = Vec::new();
    for sample in 0..samples {
        let project = format!("compare-repeat-{sample}-4456");
        ensure_workspace(&project).expect("create repeat workspace");
        write_rel_file(&project, "index.html", b"<h1>Existing</h1>").expect("seed page");
        let outcome = run_fixture(
            &project,
            "List the project files",
            vec![listing.clone(); 6],
            None,
        )
        .await;
        assert_eq!(outcome.run.state, VibeRunState::Failed);
        assert_eq!(outcome.counts.main_calls, 4);
        let turns = outcome
            .telemetry
            .get_events_for_run(outcome.run.run_id, 100)
            .await
            .iter()
            .filter(|event| {
                event.tool_name.as_deref() == Some("llm/chat")
                    && event.metadata.get("purpose").map(String::as_str) == Some("agent_step")
            })
            .count() as u64;
        let calls = outcome.run.tool_calls.len() as u64;
        assert_eq!(turns, 4);
        repeated_turns.push(turns);
        repeated_calls.push(calls.saturating_sub(1));
        repeated_elapsed.push(outcome.elapsed_ms);
    }
    let mut writeback_turns = Vec::new();
    let mut writeback_calls = Vec::new();
    let mut writeback_elapsed = Vec::new();
    let mut preview_times = Vec::new();
    for sample in 0..samples {
        let project = format!("compare-write-{sample}-4456");
        ensure_workspace(&project).expect("create write workspace");
        let page_path = db_path().join(&project).join("index.html");
        let total_started = Instant::now();
        let preview_started = Instant::now();
        let preview = std::sync::Arc::new(Mutex::new(None::<u64>));
        let preview_slot = std::sync::Arc::clone(&preview);
        let hook = Box::new(move |call_index: usize| {
            if call_index != 1 {
                return;
            }
            let usable = std::fs::read_to_string(&page_path)
                .map(|text| {
                    text.contains(&format!("<title>{PAGE_TITLE}</title>"))
                        && text.contains(&format!("<h1>{PAGE_HEADING}</h1>"))
                })
                .unwrap_or(false);
            if usable {
                if let Ok(mut slot) = preview_slot.lock() {
                    if slot.is_none() {
                        *slot = Some(preview_started.elapsed().as_millis() as u64);
                    }
                }
            }
        });
        let outcome = run_fixture(
            &project,
            "Create index.html with heading Welcome to Aurora",
            vec![
                tool_call_response(
                    "file/write",
                    json!({ "path": "index.html", "content": PAGE_HTML }),
                ),
                tool_call_response("file/read", json!({ "path": "index.html" })),
                "The page is ready.".to_string(),
            ],
            Some(hook),
        )
        .await;
        assert_eq!(outcome.run.state, VibeRunState::Completed);
        let turns = outcome
            .telemetry
            .get_events_for_run(outcome.run.run_id, 100)
            .await
            .iter()
            .filter(|event| {
                event.tool_name.as_deref() == Some("llm/chat")
                    && event.metadata.get("purpose").map(String::as_str) == Some("agent_step")
            })
            .count() as u64;
        let calls = outcome.run.tool_calls.len() as u64;
        let preview_ms = preview
            .lock()
            .ok()
            .and_then(|slot| *slot)
            .expect("usable preview observed");
        assert!(preview_ms <= total_started.elapsed().as_millis() as u64);
        writeback_turns.push(turns);
        writeback_calls.push(calls.saturating_sub(2));
        writeback_elapsed.push(outcome.elapsed_ms);
        preview_times.push(preview_ms);
    }
    assert_eq!(sample_count(&repeated_turns), samples);
    assert_eq!(sample_count(&writeback_turns), samples);
    let repeated_median_turns = median(&repeated_turns);
    let writeback_median_turns = median(&writeback_turns);
    let repeated_repeats = median(&repeated_calls);
    let writeback_repeats = median(&writeback_calls);
    let repeated_median_ms = median(&repeated_elapsed);
    let repeated_slowest_ms = repeated_elapsed.iter().copied().max().unwrap_or(0);
    let writeback_median_ms = median(&writeback_elapsed);
    let writeback_slowest_ms = writeback_elapsed.iter().copied().max().unwrap_or(0);
    let preview_median_ms = median(&preview_times);
    let preview_slowest_ms = preview_times.iter().copied().max().unwrap_or(0);
    assert_eq!(repeated_median_turns, 4);
    assert_eq!(writeback_median_turns, 3);
    assert_eq!(repeated_repeats, 3);
    assert_eq!(writeback_repeats, 0);
    assert!(writeback_median_turns < repeated_median_turns);
    assert!(repeated_median_ms <= repeated_slowest_ms);
    assert!(writeback_median_ms <= writeback_slowest_ms);
    assert!(preview_median_ms <= preview_slowest_ms);
    println!(
        "#4456 deterministic comparison samples={samples} \
         fixture=repeated-read median_turns={repeated_median_turns} \
         median_ms={repeated_median_ms} slowest_ms={repeated_slowest_ms} \
         repeated_calls={repeated_repeats} preview_ms=n/a \
         write-readback median_turns={writeback_median_turns} \
         median_ms={writeback_median_ms} slowest_ms={writeback_slowest_ms} \
         repeated_calls={writeback_repeats} median_preview_ms={preview_median_ms} \
         slowest_preview_ms={preview_slowest_ms}"
    );
    let _ = std::fs::remove_dir_all(&tmp);
    restore_workspace_root(previous);
}

fn sample_count(values: &[u64]) -> usize {
    values.len()
}
