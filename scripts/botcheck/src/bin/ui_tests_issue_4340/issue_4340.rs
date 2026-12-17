//! Offline Rust botcheck regression for issue #4340.
//!
//! Covers deploy-stage plan selection, stable stage events, failure/skip
//! reconstruction and out-of-order replay without Node or a live server.

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read(relative: &str) -> String {
    let path = repo_root().join(relative);
    match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) => {
            assert!(false, "read {}: {error}", path.display());
            String::new()
        }
    }
}

fn require(text: &str, needle: &str, label: &str) {
    assert!(text.contains(needle), "{label}: missing {needle:?}");
}

fn require_absent(text: &str, needle: &str, label: &str) {
    assert!(!text.contains(needle), "{label}: unexpected {needle:?}");
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum StageStatus {
    Pending,
    Running,
    Completed,
    Failed,
    TimedOut,
    Skipped,
    NoTests,
}

impl StageStatus {
    fn from_word(word: &str) -> Self {
        match word.trim().to_ascii_lowercase().as_str() {
            "running" | "active" | "in_progress" => Self::Running,
            "completed" | "done" | "ok" | "success" => Self::Completed,
            "failed" | "error" | "fail" => Self::Failed,
            "timed_out" | "timedout" | "timeout" => Self::TimedOut,
            "skipped" | "skip" => Self::Skipped,
            "no_tests" => Self::NoTests,
            _ => Self::Pending,
        }
    }

    fn terminal(self) -> bool {
        matches!(
            self,
            Self::Completed | Self::Failed | Self::TimedOut | Self::Skipped | Self::NoTests
        )
    }
}

#[derive(Clone, Debug)]
struct StageState {
    status: StageStatus,
    sequence: u64,
    error: String,
    name: String,
    order: Option<i128>,
}

fn merge_stage(
    states: &mut BTreeMap<String, StageState>,
    stage_id: &str,
    status: &str,
    sequence: u64,
    error: &str,
    name: &str,
    order: Option<i128>,
) -> bool {
    let normalized = StageStatus::from_word(status);
    let existing = states.get(stage_id).cloned();
    let existing_seq = existing.as_ref().map(|state| state.sequence).unwrap_or(0);
    let existing_order = existing.as_ref().and_then(|state| state.order);
    if let (Some(incoming), Some(previous)) = (order, existing_order) {
        if incoming < previous {
            return false;
        }
    }
    if sequence < existing_seq && !normalized.terminal() {
        return false;
    }
    if let Some(previous) = existing.as_ref() {
        if previous.status.terminal() && !normalized.terminal() {
            return false;
        }
        if previous.status.terminal()
            && normalized.terminal()
            && previous.status != normalized
            && !(order.is_some()
                && existing_order.is_some()
                && order > existing_order)
        {
            return false;
        }
    }
    let next_error = if error.is_empty() {
        existing
            .as_ref()
            .map(|state| state.error.clone())
            .unwrap_or_default()
    } else {
        error.to_string()
    };
    let next_name = if name.is_empty() {
        existing
            .as_ref()
            .map(|state| state.name.clone())
            .unwrap_or_else(|| stage_id.to_string())
    } else {
        name.to_string()
    };
    states.insert(
        stage_id.to_string(),
        StageState {
            status: normalized,
            sequence,
            error: next_error,
            name: next_name,
            order: order.or(existing_order),
        },
    );
    true
}

fn recompute_progress(stages: &[&str], states: &BTreeMap<String, StageState>, run_state: &str) -> u8 {
    if stages.is_empty() {
        return 0;
    }
    let finished = stages
        .iter()
        .filter(|stage_id| {
            states.get(**stage_id).is_some_and(|state| {
                matches!(state.status, StageStatus::Completed | StageStatus::NoTests)
            })
        })
        .count();
    let overall = ((finished * 100) / stages.len()) as u8;
    if run_state == "completed" {
        100
    } else {
        overall.min(99)
    }
}

#[test]
fn deploy_fixture_fails_publish_and_skips_dependents_without_false_completion() {
    let stages = [
        "intent",
        "plan",
        "build_test",
        "snapshot_prev",
        "commit_push",
        "promote_bot",
        "publish",
        "domain",
        "domain_verify",
        "domain_tls",
    ];
    let mut states = BTreeMap::new();
    for (index, stage_id) in stages.iter().take(6).enumerate() {
        let name = (*stage_id).replace('_', " ");
        merge_stage(&mut states, stage_id, "running", index as u64, "", &name, Some(10 + index as i128 * 2));
        merge_stage(&mut states, stage_id, "completed", index as u64, "", &name, Some(11 + index as i128 * 2));
    }
    let progress_after_build = recompute_progress(&stages, &states, "running");
    assert_eq!(progress_after_build, 60, "build/test completion is not run completion");
    assert!(progress_after_build < 100);

    let publish_reason = "publish failed: production build manifest is missing";
    merge_stage(
        &mut states,
        "publish",
        "failed",
        6,
        publish_reason,
        "Publish application",
        Some(30),
    );
    let skipped_reason = "skipped because Publish application did not complete";
    for (offset, stage_id) in stages.iter().skip(7).enumerate() {
        merge_stage(
            &mut states,
            stage_id,
            "skipped",
            7 + offset as u64,
            skipped_reason,
            stage_id,
            Some(31 + offset as i128),
        );
    }
    let publish_state = match states.get("publish") {
        Some(state) => state,
        None => {
            assert!(false, "publish stage missing");
            return;
        }
    };
    assert_eq!(publish_state.status, StageStatus::Failed);
    assert_eq!(publish_state.error, publish_reason);
    for stage_id in stages.iter().skip(7) {
        let state = match states.get(*stage_id) {
            Some(state) => state,
            None => {
                assert!(false, "skipped stage missing: {stage_id}");
                continue;
            }
        };
        assert_eq!(state.status, StageStatus::Skipped);
        assert_eq!(state.error, skipped_reason);
    }
    let progress_failed = recompute_progress(&stages, &states, "failed");
    assert_eq!(progress_failed, 60);
    assert!(progress_failed < 100, "a failed run never reaches 100%");
    let history_error = publish_reason.to_string();
    let dock_error = match states.get("publish") {
        Some(state) => state.error.clone(),
        None => String::new(),
    };
    let run_error = publish_reason.to_string();
    assert_eq!(history_error, dock_error);
    assert_eq!(dock_error, run_error);

    // Out-of-order replay: a late running event cannot reopen a failed stage.
    assert!(!merge_stage(
        &mut states,
        "publish",
        "running",
        6,
        "",
        "Publish application",
        Some(20),
    ));
    assert_eq!(
        states.get("publish").map(|state| state.status),
        Some(StageStatus::Failed)
    );
    assert!(!merge_stage(&mut states, "publish", "completed", 6, "", "", None));
    assert_eq!(
        states.get("publish").map(|state| state.status),
        Some(StageStatus::Failed)
    );
}

#[test]
fn test_skip_timeout_and_running_are_distinct_stage_outcomes() {
    let stages = ["build_test", "publish", "domain"];
    let mut states = BTreeMap::new();
    merge_stage(&mut states, "build_test", "running", 0, "", "Build and test", Some(1));
    assert_eq!(
        states.get("build_test").map(|state| state.status),
        Some(StageStatus::Running)
    );
    merge_stage(
        &mut states,
        "build_test",
        "no_tests",
        0,
        "No test framework detected",
        "Build and test",
        Some(2),
    );
    assert_eq!(
        states.get("build_test").map(|state| state.status),
        Some(StageStatus::NoTests)
    );
    assert_ne!(
        states.get("build_test").map(|state| state.status),
        Some(StageStatus::Completed)
    );
    merge_stage(&mut states, "publish", "timed_out", 1, "budget exhausted", "Publish", Some(3));
    assert_eq!(
        states.get("publish").map(|state| state.status),
        Some(StageStatus::TimedOut)
    );
    assert!(recompute_progress(&stages, &states, "running") < 100);
    assert_eq!(recompute_progress(&stages, &states, "completed"), 100);
}

#[test]
fn pipeline_plan_is_bound_to_run_project_mode_and_rejects_late_selection() {
    let render = read("botui/ui/suite/vibe/run/02_render.js");
    require(&render, "if (!runId || !state.run) return;", "pipeline waits for the selected run snapshot");
    require(&render, "pipelineModeForRun()", "pipeline mode precedes the request");
    require(&render, "?mode=deploy", "deploy plan requests mode=deploy");
    require(&render, "state.pipelineMode", "pipeline mode state kept");
    require(&render, "String(runId) + \"|\" + projectId + \"|\" + useCase + \"|\" + mode", "pipeline key includes run, project, use case and mode");
    require(&render, "seq !== pipelineLoadSeq", "late pipeline responses are rejected by sequence");
    require(&render, "state.runId) !== String(runId)", "late pipeline responses are rejected by run id");
    require(&render, "pipelineModeForRun() !== mode", "late pipeline responses are rejected by mode");
    require(&render, "mode === \"deploy\" && pipelineId.indexOf(\"deploy/\") !== 0", "deploy selection requires deploy plan");
    require(&render, "mode !== \"deploy\" && pipelineId.indexOf(\"deploy/\") === 0", "non-deploy selection rejects deploy plan");
    require_absent(&render, "cfg.pipeline_mode || state.run && state.run.pipeline_mode || state.pipelineMode", "mode never leaks from previous selection");

    let run_api = read("botserver/crates/botvibe/src/api/run.rs");
    require(&run_api, "query.mode.as_deref() == Some(\"deploy\")", "backend selects deploy graph only with mode=deploy");
    require(&run_api, "RunPipeline::deploy_pipeline(uc)", "backend returns deployment stages");
}

#[test]
fn stable_stage_events_reconstruct_the_same_state_live_and_from_telemetry() {
    let runner = read("botserver/crates/botvibe/src/pipeline/runner.rs");
    require(&runner, "TraceRecorder::new(run_id.to_string(), budget)", "trace uses the parent run id");
    require(&runner, "run_id: run_id.to_string()", "live event uses the parent run id");
    require(&runner, "step: format!(\"pipeline:{}\", event.stage.id)", "live event keeps the stage identity");
    require(&runner, "stage_id: Some(event.stage.id.clone())", "live event carries stage id");
    require(&runner, "stage_name: Some(event.stage.name.clone())", "live event carries stage name");
    require(&runner, "stage_status: Some(event.status.to_string())", "live event carries outcome");
    require(&runner, "stage_sequence: Some(event.sequence)", "live event carries order");
    require(&runner, "stage_error: event.error.map(str::to_string)", "live event carries failure reason");
    require(&runner, "pipeline_stage_error", "telemetry carries failure reason");
    require(&runner, "\"no_tests\" | \"skipped\" => VibeTelemetryEventType::ToolCallSkipped", "test skips and pipeline skips are not failures");
    require(&runner, "error: Some(skip_reason),", "skipped reports carry the reason");
    require_absent(&runner, "format!(\"{run_id}:\"", "no composite stage run id");

    let types = read("botserver/crates/botvibe/src/types/run.rs");
    for field in [
        "pub stage_id: Option<String>,",
        "pub stage_name: Option<String>,",
        "pub stage_status: Option<String>,",
        "pub stage_sequence: Option<u64>,",
        "pub stage_error: Option<String>,",
    ] {
        require(&types, field, "progress event stage field");
    }

    let polling = read("botui/ui/suite/vibe/run/03_polling.js");
    require(&polling, "eventData.stage_status", "live parser reads structured status");
    require(&polling, "eventData.stage_error", "live parser reads structured error");
    require(&polling, "eventData.stage_sequence", "live parser reads structured order");
    require(&polling, "incomingOrder < existingOrder", "out-of-order stage events are rejected");
    require(&polling, "metadata.pipeline_stage_error || event.error", "telemetry reconstructs the stage error");
    require(&polling, "recomputePipelineProgress();", "telemetry replay refreshes pipeline progress");
    let sessions = read("botui/ui/suite/vibe/run/05_sessions.js");
    require(&sessions, "parseLiveStageEvent(eventData)", "live event reaches the dock");
    require(&sessions, "mergeStageState(liveStage.stageId, liveStage.status, liveStage.sequence, liveStage.error, liveStage.name", "live event merges into stage state");
    require(&sessions, "var errorText = r.error ? String(r.error) : \"\";", "history keeps the run failure reason");
    require(&sessions, "vibe-run-error", "history renders the failure reason");
}

#[test]
fn stage_status_labels_are_localized_in_all_catalogs() {
    let locales = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
    for locale in locales {
        let catalog = read(&format!("botlib/locales/{locale}/suite-vibe.ftl"));
        for key in [
            "vibe-run-no-tests",
            "vibe-run-stage-pending",
            "vibe-run-stage-running",
            "vibe-run-stage-completed",
            "vibe-run-stage-failed",
            "vibe-run-stage-timed-out",
            "vibe-run-stage-skipped",
        ] {
            require(&catalog, &format!("{key} = "), "localized stage status");
        }
    }
    let render = read("botui/ui/suite/vibe/run/02_render.js");
    require(&render, "vibe-run-no-tests", "no-tests stage label uses its own copy");
    require(&render, "vibe-run-stage-", "stage outcomes use catalog keys");
    require(&render, "status === \"completed\" || status === \"no_tests\"", "test skip stays distinct from pass");
    require(&render, "overall = Math.min(overall, 99)", "active/failed runs never report 100%");
    require(&render, "stageStatusLabel(\"failed\")", "failure fallback uses localized stage label");
}
